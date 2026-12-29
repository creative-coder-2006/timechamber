//! Whether init waits to hear that a caller is still there. Every ten seconds by the machine's clock it pings each one,
//! and hangs up on whoever does not answer within ten more. While the machine's time is skipped those are a few
//! milliseconds here, so that the machine has to wait for this answer as for any other.
//!
//! Knows of HTTP/2 (RFC 9113) no more than where one frame ends and the next begins, and which ones are pings.

use std::time::{Duration, Instant};

/// What a caller says before its first frame.
const PREFACE: usize = 24;
const HEAD: usize = 9;
const PING: u8 = 6;
const ACK: u8 = 1;
/// For how long an answer is waited for: until init has given up on the caller by itself, so that it hangs up on nobody
/// here whom it would not hang up on in ordinary time.
const PATIENCE: Duration = Duration::from_secs(11);

/// How far one side's frames have been followed.
#[derive(Default)]
struct Frames {
    /// How many bytes come before the next frame, and what has come of its head.
    skip: usize,
    head: [u8; HEAD],
    come: usize,
}

impl Frames {
    /// How many pings begin in the next `bytes`, and how many answers to one.
    fn follow(&mut self, mut bytes: &[u8]) -> (usize, usize) {
        let (mut asks, mut answers) = (0, 0);
        while !bytes.is_empty() {
            let skipped = self.skip.min(bytes.len());
            self.skip -= skipped;
            bytes = &bytes[skipped..];
            let more = (HEAD - self.come).min(bytes.len());
            self.head[self.come..self.come + more].copy_from_slice(&bytes[..more]);
            self.come += more;
            bytes = &bytes[more..];
            if self.come == HEAD {
                let [a, b, c, kind, flags, ..] = self.head;
                self.skip = u32::from_be_bytes([0, a, b, c]) as usize;
                self.come = 0;
                match (kind, flags & ACK) {
                    (PING, 0) => asks += 1,
                    (PING, _) => answers += 1,
                    _ => {}
                }
            }
        }
        (asks, answers)
    }
}

/// The pings on one connection from the host to init.
pub struct Pings {
    machine: Frames,
    host: Frames,
    /// How many of the machine's are not answered, and when it asked last.
    open: usize,
    asked: Option<Instant>,
}

impl Default for Pings {
    fn default() -> Self {
        Self {
            machine: Frames::default(),
            host: Frames {
                skip: PREFACE,
                ..Frames::default()
            },
            open: 0,
            asked: None,
        }
    }
}

impl Pings {
    pub fn machine_says(&mut self, bytes: &[u8], now: Instant) {
        let (asks, _) = self.machine.follow(bytes);
        if asks > 0 {
            self.open += asks;
            self.asked = Some(now);
        }
    }

    pub fn host_says(&mut self, bytes: &[u8]) {
        let (_, answers) = self.host.follow(bytes);
        self.open = self.open.saturating_sub(answers);
    }

    /// Whether init waits for an answer.
    pub fn open(&self, now: Instant) -> bool {
        let asked = self.asked.filter(|_| self.open > 0);
        asked.is_some_and(|asked| now.saturating_duration_since(asked) < PATIENCE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SETTINGS: u8 = 4;
    const DATA: u8 = 0;

    fn frame(kind: u8, flags: u8, length: usize) -> Vec<u8> {
        let size = u32::try_from(length).unwrap().to_be_bytes();
        let mut frame = vec![size[1], size[2], size[3], kind, flags, 0, 0, 0, 1];
        // What is in a frame looks like a ping's head all over.
        frame.extend([0, 0, 8, 6, 0, 0, 0, 0, 0].iter().cycle().take(length));
        frame
    }

    fn ping() -> Vec<u8> {
        frame(6, 0, 8)
    }

    fn answer() -> Vec<u8> {
        frame(6, 1, 8)
    }

    /// What init says, with two pings in it, and what the host says, with their answers.
    fn both() -> (Vec<u8>, Vec<u8>) {
        let machine = [
            frame(SETTINGS, 0, 18),
            ping(),
            frame(DATA, 1, 70_000),
            frame(SETTINGS, 1, 0),
            answer(),
            ping(),
        ];
        let host = [
            b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n".to_vec(),
            frame(SETTINGS, 0, 6),
            ping(),
            answer(),
            frame(DATA, 0, 300),
            answer(),
        ];
        (machine.concat(), host.concat())
    }

    #[test]
    fn a_ping_is_open_until_it_is_answered() {
        let (machine, host) = both();
        let now = Instant::now();
        let mut pings = Pings::default();
        assert!(!pings.open(now));
        pings.machine_says(&machine[..27], now);
        assert!(!pings.open(now), "only what comes before it");
        pings.machine_says(&machine[27..], now);
        assert_eq!(pings.open, 2);
        assert!(pings.open(now));
        let first = host.len() - 17 - 309;
        pings.host_says(&host[..first - 9]);
        assert_eq!(pings.open, 2, "the host's own ping answers nothing");
        pings.host_says(&host[first - 9..first]);
        assert_eq!(pings.open, 1);
        pings.host_says(&host[first..]);
        assert!(!pings.open(now));
        pings.host_says(&answer());
        assert!(!pings.open(now), "an answer to nothing");
        pings.machine_says(&ping(), now);
        assert!(pings.open(now), "the next one");
    }

    #[test]
    fn whoever_does_not_answer_is_given_up() {
        let now = Instant::now();
        let last = now + Duration::from_millis(10_999);
        let mut pings = Pings::default();
        pings.machine_says(&ping(), now);
        pings.machine_says(&frame(DATA, 0, 10), last);
        assert!(pings.open(last));
        let later = now + Duration::from_secs(11);
        assert!(!pings.open(later), "nobody is there");
        pings.machine_says(&ping(), later);
        assert!(pings.open(later), "it asks once more");
    }

    #[test]
    fn a_frame_is_one_however_it_is_cut() {
        let (machine, host) = both();
        let now = Instant::now();
        for piece in [1, 2, 5, 8, 9, 10, 16, 17, 18, 24, 1000, 65_536] {
            let mut pings = Pings::default();
            let mut says = |part: &[u8]| pings.machine_says(part, now);
            machine.chunks(piece).for_each(&mut says);
            assert_eq!(pings.open, 2, "{piece}");
            host.chunks(piece).for_each(|part| pings.host_says(part));
            assert_eq!(pings.open, 0, "{piece}");
        }
    }
}
