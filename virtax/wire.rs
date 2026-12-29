//! Listens on the nets of a machine: for what it waits for from outside (talk.rs), and for what goes between it and the
//! machines that share its time.

use std::collections::HashSet;
use std::fs::File;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::bus::lock;
use super::talk::{PATIENCE, Said, Talks, weight};
use super::virtio::tap::Queues;

/// A net of the machine's: the queues of its tap, as long as the machine has it, and its address there.
struct Net {
    tap: String,
    queues: Weak<Queues>,
    address: [u8; 4],
}

/// The machine's nets, and how many it was ever given.
static NETS: Mutex<Vec<Net>> = Mutex::new(Vec::new());
static GIVEN: AtomicU64 = AtomicU64::new(0);

/// Another patience, in nanoseconds, where one was asked for.
static ASKED_PATIENCE: AtomicU64 = AtomicU64::new(0);
/// Whether a connection counts as one question for as long as it is open, whatever is said over it. For whoever calls a
/// slow service and hangs up after the answer, such as a program that asks a language model: a TLS server says a few
/// words of its own long before it answers.
static WHOLE_CALLS: AtomicBool = AtomicBool::new(false);
/// How long after a frame's arrival it counts as handed to the machine even if it still waits: one whose driver is gone
/// takes none.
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

/// The machine is given a net, with these queues of a tap and there the address that its card's own number ends with.
pub fn net(tap: &str, queues: &Arc<Queues>, card: [u8; 6]) {
    let mut nets = lock(&NETS);
    nets.retain(|net| net.tap != tap && net.queues.strong_count() > 0);
    nets.push(Net {
        tap: tap.to_owned(),
        queues: Arc::downgrade(queues),
        address: [card[2], card[3], card[4], card[5]],
    });
    GIVEN.fetch_add(1, Ordering::Release);
}

/// The machine's addresses.
pub fn addresses() -> Vec<[u8; 4]> {
    let nets = lock(&NETS);
    let there = nets.iter().filter(|net| net.queues.strong_count() > 0);
    there.map(|net| net.address).collect()
}

/// All that went between the machine and the others of its group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub sent: u64,
    pub got: u64,
}

/// One tap, listened to.
struct Ear {
    socket: OwnedFd,
    queues: Weak<Queues>,
}

impl Ear {
    /// Whether the tap still holds a frame for the machine.
    fn holds_any(&self) -> bool {
        let Some(queues) = self.queues.upgrade() else {
            return false;
        };
        let one = |queue: &File| libc::pollfd {
            fd: queue.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let mut all: Vec<_> = queues.0.iter().map(one).collect();
        // SAFETY: the array outlives the call, which writes only into it, and returns at once.
        unsafe { libc::poll(all.as_mut_ptr(), all.len() as libc::nfds_t, 0) };
        all.iter().any(|queue| queue.revents & libc::POLLIN != 0)
    }
}

/// As much as a frame can be that was put together from many.
const FRAME: usize = (64 << 10) + 128;

/// Listens on a machine's taps.
pub struct Wire {
    /// How many nets the machine had ever been given when it was looked last; nothing as long as nobody listens.
    given: Option<u64>,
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
    /// Room for one frame.
    frame: Vec<u8>,
}

impl Wire {
    /// Listens to nothing until it is told to [`Wire::join`].
    pub fn silent() -> Self {
        Self {
            given: None,
            ears: Vec::new(),
            talks: Talks::default(),
            heard: Instant::now(),
            group: HashSet::new(),
            tally: Tally::default(),
            came: None,
            carriers: Vec::new(),
            frame: vec![0; FRAME],
        }
    }

    /// Listens to every net that the machine has now, and from now on to those that it will be given.
    pub fn join(&mut self) {
        let given = GIVEN.load(Ordering::Acquire);
        if self.given == Some(given) {
            return;
        }
        self.given = Some(given);
        let nets = lock(&NETS);
        self.ears.retain(|ear| ear.queues.strong_count() > 0);
        for net in nets.iter().filter(|net| net.queues.strong_count() > 0) {
            let known = self.ears.iter().any(|ear| ear.queues.ptr_eq(&net.queues));
            if !known && let Ok(socket) = listen(&net.tap) {
                self.ears.push(Ear {
                    socket,
                    queues: net.queues.clone(),
                });
            }
        }
        self.carriers = carriers();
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
        self.ears.iter().map(|ear| ear.socket.as_raw_fd())
    }

    /// Whether the machine was handed all that came for it by the time that [`Wire::hear`] was called last: its taps hold
    /// nothing any more, and whoever takes the frames from them has put them into the machine's memory once it sleeps.
    pub fn handed_over(&mut self) -> bool {
        let Some(came) = self.came else {
            return true;
        };
        let waits = self.ears.iter().any(Ear::holds_any);
        let done = !waits && self.carriers.iter().all(sleeps);
        if done || came.elapsed() > HANDED_OVER {
            self.came = None;
        }
        self.came.is_none()
    }

    /// Takes in all that was said on the taps until now.
    pub fn hear(&mut self) {
        if self.given.is_some() {
            self.join();
        }
        let (now, date) = (Instant::now(), SystemTime::now());
        let since = now - std::mem::replace(&mut self.heard, now);
        for ear in &self.ears {
            while let Some(heard) = receive(ear.socket.as_raw_fd(), &mut self.frame) {
                let ours = heard.ours;
                if !ours {
                    self.came = Some(now);
                }
                let start = &self.frame[..heard.length.min(FRAME)];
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
                    self.talks.hear(said, said.carried(start), now - ago);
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

/// Everything that passes a tap from now on, in both directions, each frame with its time.
fn listen(tap: &str) -> std::io::Result<OwnedFd> {
    let index: i32 = std::fs::read_to_string(format!("/sys/class/net/{tap}/ifindex"))?
        .trim()
        .parse()
        .map_err(std::io::Error::other)?;
    // SAFETY: every pointer is to a local that outlives its call, with that local's size, and the socket is owned at once.
    unsafe {
        // Of no protocol until it is bound: else it would hear every other tap until then.
        let socket = libc::socket(
            libc::AF_PACKET,
            libc::SOCK_RAW | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
            0,
        );
        if socket < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let socket = OwnedFd::from_raw_fd(socket);
        let (room, times): (libc::c_int, libc::c_int) = (8 << 20, 1);
        for (what, value) in [
            (libc::SO_RCVBUFFORCE, &room),
            (libc::SO_TIMESTAMPNS, &times),
        ] {
            libc::setsockopt(
                socket.as_raw_fd(),
                libc::SOL_SOCKET,
                what,
                std::ptr::from_ref(value).cast(),
                size_of::<libc::c_int>() as libc::socklen_t,
            );
        }
        let mut at: libc::sockaddr_ll = std::mem::zeroed();
        at.sll_family = libc::AF_PACKET as u16;
        at.sll_protocol = (libc::ETH_P_ALL as u16).to_be();
        at.sll_ifindex = index;
        let size = size_of::<libc::sockaddr_ll>() as libc::socklen_t;
        if libc::bind(socket.as_raw_fd(), (&raw const at).cast(), size) < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(socket)
    }
}
