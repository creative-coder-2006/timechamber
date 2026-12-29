//! What a machine waits for on its nets. Somebody outside answers in real time, whatever the machine's clocks say, so
//! while the machine has asked something and no answer has come, its time may not be skipped.
//!
//! Every packet of its taps is looked at, up to its ports and flags and no further. Only what the machine itself asked
//! counts: a connection it opened, or a datagram it sent. Whoever connects to the machine waits for it, not it for them.

use std::collections::HashMap;
use std::os::fd::RawFd;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::bus::lock;

/// The taps of the machine's nets, noted as each is opened.
static TAPS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// How long an answer is waited for before the question counts as one that gets none, such as a connection that is kept
/// open for news.
const PATIENCE: Duration = Duration::from_secs(8);
/// Another patience, in nanoseconds, where one was asked for.
static ASKED_PATIENCE: AtomicU64 = AtomicU64::new(0);
/// Whether a connection counts as one question for as long as it is open, whatever is said over it. For whoever calls a
/// slow service and hangs up after the answer, such as a program that asks a language model: a TLS server says a few
/// words of its own long before it answers.
static WHOLE_CALLS: AtomicBool = AtomicBool::new(false);
/// How long after a part of an answer the next part is expected.
const MORE: Duration = Duration::from_millis(120);
/// How long a conversation in which nothing is said is remembered.
const FORGOTTEN: Duration = Duration::from_secs(120);
/// The first port that Linux gives a connection of its own accord.
const EPHEMERAL: u16 = 32768;

const TCP: u8 = 6;
const UDP: u8 = 17;
const FIN: u8 = 1;
const SYN: u8 = 2;
const RST: u8 = 4;
const ACK: u8 = 16;

/// How long an answer is waited for from now on, and whether a call lasts until somebody hangs up.
pub fn patience(nanos: u64, whole: bool) {
    ASKED_PATIENCE.store(nanos, Ordering::Relaxed);
    WHOLE_CALLS.store(whole, Ordering::Relaxed);
}

pub fn tap(name: &str) {
    let mut taps = lock(&TAPS);
    if !taps.iter().any(|tap| tap == name) {
        taps.push(name.to_owned());
    }
}

/// A conversation, seen from the machine: its own port, and whom it talks with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct With {
    protocol: u8,
    port: u16,
    far: [u8; 16],
    far_port: u16,
}

/// What one packet says of a conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Said {
    with: With,
    /// Whether the machine sent it.
    ours: bool,
    /// TCP's flags; none for a datagram.
    flags: u8,
    /// Whether it carries anything.
    words: bool,
}

impl Said {
    /// Reads a frame of `length` bytes of which `frame` is the beginning; nothing for a packet that asks nobody in
    /// particular, or that is neither TCP nor UDP.
    fn read(frame: &[u8], length: usize, ours: bool) -> Option<Self> {
        let two = |at: usize| Some(u16::from_be_bytes([*frame.get(at)?, *frame.get(at + 1)?]));
        let mut source = [0; 16];
        let mut target = [0; 16];
        let (protocol, at, end) = match two(12)? {
            0x0800 => {
                source[..4].copy_from_slice(frame.get(26..30)?);
                target[..4].copy_from_slice(frame.get(30..34)?);
                let size = usize::from(two(16)?);
                (
                    *frame.get(23)?,
                    14 + usize::from(frame.get(14)? & 15) * 4,
                    if size == 0 { length } else { 14 + size },
                )
            }
            0x86dd => {
                source.copy_from_slice(frame.get(22..38)?);
                target.copy_from_slice(frame.get(38..54)?);
                let size = usize::from(two(18)?);
                (
                    *frame.get(20)?,
                    54,
                    if size == 0 { length } else { 54 + size },
                )
            }
            _ => return None,
        };
        if protocol != TCP && protocol != UDP {
            return None;
        }
        // To a group or to everybody: whoever hears it may answer, and mostly nobody does.
        let four = two(12)? == 0x0800;
        if (four && target[0] >= 224) || (!four && target[0] == 0xff) {
            return None;
        }
        let (from, to) = (two(at)?, two(at + 2)?);
        let (flags, head) = if protocol == TCP {
            (
                *frame.get(at + 13)?,
                usize::from(frame.get(at + 12)? >> 4) * 4,
            )
        } else {
            (0, 8)
        };
        let with = if ours {
            With {
                protocol,
                port: from,
                far: target,
                far_port: to,
            }
        } else {
            With {
                protocol,
                port: to,
                far: source,
                far_port: from,
            }
        };
        Some(Self {
            with,
            ours,
            flags,
            words: end > at + head,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct Talk {
    /// Whether the machine began it.
    own: bool,
    /// Since when a question of the machine's is open.
    asked: Option<Instant>,
    heard: Option<Instant>,
    last: Instant,
}

/// The conversations of a machine.
#[derive(Default)]
struct Talks(HashMap<With, Talk>);

impl Talks {
    fn hear(&mut self, said: Said, now: Instant) {
        let Said {
            with,
            ours,
            flags,
            words,
        } = said;
        if flags & RST != 0 || (ours && flags & FIN != 0) {
            self.0.remove(&with);
            return;
        }
        let opens = flags & (SYN | ACK) == SYN;
        let talk = self.0.entry(with).or_insert_with(|| {
            // One that was already under way: whoever has the port of a service was called.
            let own = if opens {
                ours
            } else {
                with.port >= EPHEMERAL && (ours || flags & SYN == 0)
            };
            Talk {
                own,
                asked: None,
                heard: None,
                last: now,
            }
        });
        if opens {
            talk.own = ours;
        }
        talk.last = now;
        let tells = words || flags & (SYN | FIN) != 0;
        if ours && (words || opens) {
            talk.asked = Some(now);
        } else if !ours && tells {
            talk.asked = None;
            talk.heard = Some(now);
        }
    }

    fn waits(&mut self, now: Instant) -> bool {
        let patience = match ASKED_PATIENCE.load(Ordering::Relaxed) {
            0 => PATIENCE,
            nanos => Duration::from_nanos(nanos),
        };
        self.waits_so(now, patience, WHOLE_CALLS.load(Ordering::Relaxed))
    }

    fn waits_so(&mut self, now: Instant, patience: Duration, whole: bool) -> bool {
        self.0
            .retain(|_, talk| now.duration_since(talk.last) < FORGOTTEN.max(patience));
        self.0.iter().any(|(with, talk)| {
            talk.own
                && ((whole && with.protocol == TCP && now.duration_since(talk.last) < patience)
                    || talk
                        .asked
                        .is_some_and(|asked| now.duration_since(asked) < patience)
                    || talk
                        .heard
                        .is_some_and(|heard| now.duration_since(heard) < MORE))
        })
    }
}

/// Listens on a machine's taps.
pub struct Wire {
    /// How many of the taps noted so far are listened to, or could not be.
    known: usize,
    sockets: Vec<RawFd>,
    talks: Talks,
}

impl Wire {
    pub fn open() -> Self {
        let mut wire = Self {
            known: 0,
            sockets: Vec::new(),
            talks: Talks::default(),
        };
        wire.join();
        wire
    }

    /// Listens to the nets the machine was given since.
    pub fn join(&mut self) {
        let taps = lock(&TAPS);
        self.sockets
            .extend(taps[self.known..].iter().filter_map(|tap| listen(tap).ok()));
        self.known = taps.len();
    }

    /// Whether an answer from outside is on its way, as far as what the machine has said and heard tells.
    pub fn waits(&mut self) -> bool {
        let now = Instant::now();
        for socket in &self.sockets {
            let mut frame = [0u8; 128];
            loop {
                // SAFETY: a zeroed sockaddr_ll is valid, and every pointer is to a local that outlives the call.
                let (length, kind) = unsafe {
                    let mut from: libc::sockaddr_ll = std::mem::zeroed();
                    let mut size = size_of::<libc::sockaddr_ll>() as libc::socklen_t;
                    let length = libc::recvfrom(
                        *socket,
                        frame.as_mut_ptr().cast(),
                        frame.len(),
                        libc::MSG_DONTWAIT | libc::MSG_TRUNC,
                        (&raw mut from).cast(),
                        &raw mut size,
                    );
                    (length, from.sll_pkttype)
                };
                let Ok(length) = usize::try_from(length) else {
                    break;
                };
                if let Some(said) = Said::read(
                    &frame[..length.min(frame.len())],
                    length,
                    kind != libc::PACKET_OUTGOING,
                ) {
                    self.talks.hear(said, now);
                }
            }
        }
        self.talks.waits(now)
    }
}

impl Drop for Wire {
    fn drop(&mut self) {
        for socket in &self.sockets {
            // SAFETY: the socket was opened by `listen` and is closed once.
            unsafe { libc::close(*socket) };
        }
    }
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

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
