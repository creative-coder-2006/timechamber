//! Listens on the nets of a machine: for what it waits for from outside (talk.rs), and for what goes between it and the
//! machines that share its time.

use std::collections::HashSet;
use std::fs::File;
use std::os::fd::RawFd;
use std::os::unix::fs::FileExt;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::bus::lock;
use super::talk::{PATIENCE, Said, Talks, weight};

/// The taps of the machine's nets and its addresses there, noted as each is opened.
static TAPS: Mutex<Vec<(String, [u8; 4])>> = Mutex::new(Vec::new());

/// Another patience, in nanoseconds, where one was asked for.
static ASKED_PATIENCE: AtomicU64 = AtomicU64::new(0);
/// Whether a connection counts as one question for as long as it is open, whatever is said over it. For whoever calls a
/// slow service and hangs up after the answer, such as a program that asks a language model: a TLS server says a few
/// words of its own long before it answers.
static WHOLE_CALLS: AtomicBool = AtomicBool::new(false);
/// How long after a frame's arrival it counts as handed to the machine, even if the net's own numbers do not say so.
const HANDED_OVER: Duration = Duration::from_millis(100);
/// How long an answer is waited for from now on, and whether a call lasts until somebody hangs up.
pub fn patience(nanos: u64, whole: bool) {
    ASKED_PATIENCE.store(nanos, Ordering::Relaxed);
    WHOLE_CALLS.store(whole, Ordering::Relaxed);
}

/// How long an answer is waited for, and whether a call lasts until somebody hangs up, as asked for last.
pub fn asked_patience() -> (u64, bool) {
    (
        ASKED_PATIENCE.load(Ordering::Relaxed),
        WHOLE_CALLS.load(Ordering::Relaxed),
    )
}

/// The machine has a net at tap `name`, and there the address that its card's own number ends with.
pub fn tap(name: &str, card: [u8; 6]) {
    let mut taps = lock(&TAPS);
    let address = [card[2], card[3], card[4], card[5]];
    match taps.iter_mut().find(|(tap, _)| tap == name) {
        Some((_, known)) => *known = address,
        None => taps.push((name.to_owned(), address)),
    }
}

/// The machine's addresses.
pub fn addresses() -> Vec<[u8; 4]> {
    lock(&TAPS).iter().map(|(_, address)| *address).collect()
}

/// All that went between the machine and the others of its group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub sent: u64,
    pub got: u64,
}

/// One tap, listened to.
struct Ear {
    socket: RawFd,
    /// How many frames the tap was given for the machine, and how many of them somebody had taken from it or it had
    /// dropped when it was first looked at.
    given: u64,
    before: u64,
    /// The net's own numbers of those that were taken and dropped.
    taken: Vec<File>,
}

impl Ear {
    /// How many frames were taken from the tap or dropped by it, ever.
    fn taken(&self) -> Option<u64> {
        self.taken.iter().try_fold(0, |sum, file| {
            let mut text = [0u8; 24];
            let length = file.read_at(&mut text, 0).ok()?;
            let number: u64 = std::str::from_utf8(text.get(..length)?)
                .ok()?
                .trim()
                .parse()
                .ok()?;
            Some(sum + number)
        })
    }
}

/// Listens on a machine's taps.
pub struct Wire {
    /// How many of the taps noted so far are listened to, or could not be.
    known: usize,
    ears: Vec<Ear>,
    talks: Talks,
    /// When all that was said until then was taken in.
    heard: Instant,
    /// The addresses of the other machines of its group, and what went between it and them.
    group: HashSet<[u8; 4]>,
    pub tally: Tally,
    /// When a frame came of which it is not known yet that the machine was handed it.
    came: Option<Instant>,
    /// The threads that carry frames between the taps and the machine.
    carriers: Vec<File>,
}

impl Wire {
    /// Listens to nothing until it is told to [`Wire::join`].
    pub fn silent() -> Self {
        Self {
            known: 0,
            ears: Vec::new(),
            talks: Talks::default(),
            heard: Instant::now(),
            group: HashSet::new(),
            tally: Tally::default(),
            came: None,
            carriers: Vec::new(),
        }
    }

    /// Listens to the nets the machine was given since.
    pub fn join(&mut self) {
        let taps = lock(&TAPS);
        if taps.len() > self.known {
            let ears = taps[self.known..]
                .iter()
                .filter_map(|(tap, _)| ear(tap).ok());
            self.ears.extend(ears);
            self.known = taps.len();
            self.carriers = carriers();
        }
    }

    /// The machine lives one time with those that have these addresses: what goes between them is counted, and is no
    /// question to anybody outside.
    pub fn with(&mut self, group: impl IntoIterator<Item = [u8; 4]>) {
        self.group = group.into_iter().collect();
        self.tally = Tally::default();
    }

    /// Whether an answer from outside is on its way, as far as what the machine has said and heard tells.
    pub fn waits(&mut self) -> bool {
        self.hear();
        let patience = match ASKED_PATIENCE.load(Ordering::Relaxed) {
            0 => PATIENCE,
            nanos => Duration::from_nanos(nanos),
        };
        let whole = WHOLE_CALLS.load(Ordering::Relaxed);
        self.talks.waits(Instant::now(), patience, whole)
    }

    /// Whether anything came for the machine of which it is not known yet that it was handed over.
    pub fn came(&self) -> bool {
        self.came.is_some()
    }

    /// Where it is heard when something comes.
    pub fn sockets(&self) -> impl Iterator<Item = RawFd> + '_ {
        self.ears.iter().map(|ear| ear.socket)
    }

    /// Whether the machine was handed all that came for it by the time that [`Wire::hear`] was called last. The frames
    /// given to each tap are compared with those taken from it; and whoever took them has put them into the machine's
    /// memory once it sleeps.
    pub fn handed_over(&mut self) -> bool {
        let Some(came) = self.came else {
            return true;
        };
        let taken = self.ears.iter_mut().all(|ear| {
            let Some(taken) = ear.taken().map(|taken| taken.wrapping_sub(ear.before)) else {
                return false;
            };
            // Frames from before anybody listened are taken without having been counted.
            ear.before += taken.saturating_sub(ear.given);
            taken >= ear.given
        });
        let done = taken && self.carriers.iter().all(sleeps);
        if done || came.elapsed() > HANDED_OVER {
            self.came = None;
        }
        done || self.came.is_none()
    }

    /// Takes in all that was said on the taps until now.
    pub fn hear(&mut self) {
        let (now, date) = (Instant::now(), SystemTime::now());
        let since = now - std::mem::replace(&mut self.heard, now);
        for ear in &mut self.ears {
            let mut frame = [0u8; 128];
            while let Some(heard) = receive(ear.socket, &mut frame) {
                let ours = heard.ours;
                if !ours {
                    ear.given += 1;
                    self.came = Some(now);
                }
                let start = &frame[..heard.length.min(frame.len())];
                if let Some((far, weight)) = weight(start, heard.length, ours)
                    && self.group.contains(&far)
                {
                    let sum = if ours {
                        &mut self.tally.sent
                    } else {
                        &mut self.tally.got
                    };
                    *sum = sum.wrapping_add(weight);
                } else if let Some(said) = Said::read(start, heard.length, ours) {
                    // The kernel notes by the date when each came, which may be set in between.
                    let ago = date.duration_since(heard.at).unwrap_or_default().min(since);
                    self.talks.hear(said, now - ago);
                }
            }
        }
    }
}

struct Heard {
    /// How long the frame is, however much of it was taken.
    length: usize,
    /// Whether it came from the machine, and not for it.
    ours: bool,
    at: SystemTime,
}

/// The next frame at a socket, if there is one.
fn receive(socket: RawFd, frame: &mut [u8]) -> Option<Heard> {
    // SAFETY: zeroed ones are valid, every pointer is to a local that outlives the call, with that local's size, and the
    // only thing told besides the frame is its time, which was asked for.
    unsafe {
        let mut from: libc::sockaddr_ll = std::mem::zeroed();
        let mut part = libc::iovec {
            iov_base: frame.as_mut_ptr().cast(),
            iov_len: frame.len(),
        };
        let mut told = [0u64; 8];
        let mut message: libc::msghdr = std::mem::zeroed();
        message.msg_name = (&raw mut from).cast();
        message.msg_namelen = size_of::<libc::sockaddr_ll>() as libc::socklen_t;
        message.msg_iov = &raw mut part;
        message.msg_iovlen = 1;
        message.msg_control = told.as_mut_ptr().cast();
        message.msg_controllen = size_of_val(&told) as _;
        let length = libc::recvmsg(
            socket,
            &raw mut message,
            libc::MSG_DONTWAIT | libc::MSG_TRUNC,
        );
        let length = usize::try_from(length).ok()?;
        let first = libc::CMSG_FIRSTHDR(&raw const message);
        let at = if !first.is_null() && (*first).cmsg_type == libc::SCM_TIMESTAMPNS {
            let at = libc::CMSG_DATA(first)
                .cast::<libc::timespec>()
                .read_unaligned();
            UNIX_EPOCH + Duration::new(at.tv_sec as u64, at.tv_nsec as u32)
        } else {
            SystemTime::now()
        };
        Some(Heard {
            length,
            ours: from.sll_pkttype != libc::PACKET_OUTGOING,
            at,
        })
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        for ear in &self.ears {
            // SAFETY: the socket was opened by `listen` and is closed once.
            unsafe { libc::close(ear.socket) };
        }
    }
}

/// The threads of this process that carry frames between taps and the machine: vhost's, one for each pair of queues.
fn carriers() -> Vec<File> {
    let Ok(threads) = std::fs::read_dir("/proc/self/task") else {
        return Vec::new();
    };
    threads
        .flatten()
        .map(|thread| thread.path())
        .filter(|thread| {
            std::fs::read_to_string(thread.join("comm"))
                .is_ok_and(|name| name.starts_with("vhost-"))
        })
        .filter_map(|thread| File::open(thread.join("stat")).ok())
        .collect()
}

/// Whether a thread sleeps, by its line in /proc: its state stands behind its name, which is in brackets. One that is
/// gone carries nothing.
fn sleeps(thread: &File) -> bool {
    let mut line = [0u8; 64];
    let Ok(length) = thread.read_at(&mut line, 0) else {
        return true;
    };
    let line = &line[..length];
    let name = line.iter().rposition(|byte| *byte == b')').unwrap_or(0);
    line.get(name + 2) == Some(&b'S')
}

fn ear(tap: &str) -> std::io::Result<Ear> {
    let taken = ["tx_packets", "tx_dropped"]
        .iter()
        .map(|what| File::open(format!("/sys/class/net/{tap}/statistics/{what}")))
        .collect::<Result<_, _>>()?;
    let mut ear = Ear {
        socket: listen(tap)?,
        given: 0,
        before: 0,
        taken,
    };
    ear.before = ear.taken().unwrap_or(0);
    Ok(ear)
}

fn listen(tap: &str) -> std::io::Result<RawFd> {
    let index: i32 = std::fs::read_to_string(format!("/sys/class/net/{tap}/ifindex"))?
        .trim()
        .parse()
        .map_err(std::io::Error::other)?;
    let every = (libc::ETH_P_ALL as u16).to_be();
    // SAFETY: every pointer is to a local that outlives its call, with that local's size.
    unsafe {
        let socket = libc::socket(
            libc::AF_PACKET,
            libc::SOCK_RAW | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
            i32::from(every),
        );
        if socket < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let room: libc::c_int = 8 << 20;
        libc::setsockopt(
            socket,
            libc::SOL_SOCKET,
            libc::SO_RCVBUFFORCE,
            (&raw const room).cast(),
            4,
        );
        let times: libc::c_int = 1;
        libc::setsockopt(
            socket,
            libc::SOL_SOCKET,
            libc::SO_TIMESTAMPNS,
            (&raw const times).cast(),
            4,
        );
        let mut at: libc::sockaddr_ll = std::mem::zeroed();
        at.sll_family = libc::AF_PACKET as u16;
        at.sll_protocol = every;
        at.sll_ifindex = index;
        if libc::bind(
            socket,
            (&raw const at).cast(),
            size_of::<libc::sockaddr_ll>() as libc::socklen_t,
        ) < 0
        {
            let error = std::io::Error::last_os_error();
            libc::close(socket);
            return Err(error);
        }
        Ok(socket)
    }
}
