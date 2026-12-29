//! What of a sealed conversation is a question or an answer, and what is only housekeeping. Nobody outside sees what is
//! said over TLS or QUIC, but how long each piece of it is, and that tells most of it. The tickets for the next time that
//! a server hands out once a connection stands, the settings of HTTP/2 and the confirmations of QUIC come at once, however
//! long the answer takes. Whoever took them for the answer would skip the wait for the real one.
//!
//! The numbers are measured: over TLS at the front pages of 132 websites, and over QUIC at 8 that Chrome loaded.

use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

/// The kinds of TLS records that matter here, and how long a record's head is.
const HANDSHAKE: u8 = 22;
const DATA: u8 = 23;
const HEAD: usize = 5;
/// No hello is as short as this, and everything that the older TLS 1.2 says after it is, at least at the end.
const HELLO: usize = 100;
/// How long tickets are: 74 to 581 bytes there, one or two of them, whose lengths differed by 16 bytes at most.
const TICKET: RangeInclusive<usize> = 64..=1500;
const ALIKE: usize = 16;
/// With what is shorter HTTP/2 is set up: 75 bytes at most there, while the shortest answer began with 112.
const SHORT: usize = 80;
/// The same once the first answer has come: only confirmations are left, and none has more than two of them in it.
const SHORTER: usize = 44;

/// The bits of a QUIC datagram's first byte that say that it is one, and that it belongs to the handshake.
const QUIC: u8 = 0x40;
const LONG: u8 = 0x80;
/// What is shorter only confirms: 3974 of Chrome's 3988 confirmations were, and none of its 545 questions.
const CONFIRMS: usize = 56;
/// How long after the handshake housekeeping comes, and how much of it: within 45 ms there, and 1981 bytes at most.
const HOUSEKEEPING: Duration = Duration::from_millis(50);
const MOST: usize = 2500;

/// What is known of a conversation by what it is sealed with.
#[derive(Clone, Copy, Debug, Default)]
pub enum Sealed {
    /// With nothing, as far as is known: whatever is said in it counts.
    #[default]
    Open,
    Tls(Tls),
    Quic(Quic),
}

/// What one side says at a time.
#[derive(Clone, Copy, Debug)]
pub struct Piece<'a> {
    pub ours: bool,
    /// The bytes as far as they are at hand, and how many there are.
    pub bytes: &'a [u8],
    pub length: usize,
    /// On a connection the numbers of its first byte, and of the byte that is expected from the other side next.
    pub from: u32,
    pub heard: u32,
}

impl Sealed {
    /// Whether a piece is a question, if the machine says it, or belongs to an answer, if the other side does. `web` is
    /// whether the conversation is one with a web server's port, by a connection or by datagrams.
    pub fn counts(&mut self, piece: &Piece, connection: bool, web: bool, now: Instant) -> bool {
        match piece.bytes {
            [HANDSHAKE, 3, _, _, _, 1, ..] if connection && piece.ours => {
                // A second hello, where the server wants another one, begins nothing anew.
                if !matches!(self, Self::Tls(_)) {
                    *self = Self::Tls(Tls::new(piece, web));
                }
            }
            [first, ..] if !connection && web && first & QUIC != 0 => {
                if !matches!(self, Self::Quic(_)) {
                    *self = Self::Quic(Quic::default());
                }
            }
            _ => {}
        }
        match self {
            Self::Open => true,
            Self::Tls(tls) => tls.counts(piece),
            Self::Quic(quic) => quic.counts(piece, now),
        }
    }
}

/// The records of one side of a connection, followed from head to head.
#[derive(Clone, Copy, Debug, Default)]
struct Records {
    /// The number of the next byte of a head, and what has come of that head.
    next: u32,
    head: [u8; HEAD],
    come: usize,
}

impl Records {
    fn from(next: u32) -> Self {
        Self {
            next,
            ..Self::default()
        }
    }

    /// Tells the kind and length of each record whose head is complete with these `bytes`, the first of which has the
    /// number `from`. Whether they begin in the middle of a record; nothing if something before them is missing.
    fn follow(&mut self, from: u32, bytes: &[u8], mut each: impl FnMut(u8, usize)) -> Option<bool> {
        let mut at = usize::try_from(self.next.wrapping_sub(from).cast_signed()).ok()?;
        let middle = at > 0 && self.come == 0;
        while let Some(byte) = bytes.get(at) {
            self.head[self.come] = *byte;
            self.come += 1;
            let mut taken = 1;
            if self.come == HEAD {
                let [kind, _, _, high, low] = self.head;
                let length = usize::from(u16::from_be_bytes([high, low]));
                each(kind, length);
                self.come = 0;
                taken += length;
            }
            at += taken;
            self.next = self.next.wrapping_add(taken as u32);
        }
        Some(middle)
    }
}

/// A connection that is sealed with TLS, from the machine's hello on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tls {
    web: bool,
    we: Records,
    they: Records,
    /// Whether something was missing in between: whatever is said counts then, as if it were open.
    lost: bool,
    /// Whether the server has said anything, and how many sealed records the machine has said since. In TLS 1.3 the first
    /// one only ends the handshake, and in the `older` one before it, none does.
    spoke: bool,
    sealed: usize,
    older: bool,
    /// The first record after the handshake that may be a ticket; whether no more can come; and whether an answer has come.
    ticket: Option<usize>,
    settled: bool,
    answered: bool,
    /// Whether the server's last record belongs to an answer.
    answers: bool,
}

impl Tls {
    fn new(hello: &Piece, web: bool) -> Self {
        Self {
            web,
            we: Records::from(hello.from),
            they: Records::from(hello.heard),
            ..Self::default()
        }
    }

    fn counts(&mut self, piece: &Piece) -> bool {
        if self.lost {
            return true;
        }
        let (mut counts, before) = (piece.ours, self.answers);
        let mut side = if piece.ours { self.we } else { self.they };
        let middle = side.follow(piece.from, piece.bytes, |kind, length| {
            if piece.ours {
                self.we_say(kind, length);
            } else {
                self.they_say(kind, length);
                counts |= self.answers;
            }
        });
        if piece.ours {
            self.we = side;
        } else {
            self.they = side;
        }
        self.lost = middle.is_none();
        // The rest of a record is what its beginning was.
        counts || self.lost || !self.asks() || (middle == Some(true) && before)
    }

    /// Whether the machine has asked anything beyond the handshake.
    fn asks(&self) -> bool {
        self.sealed > usize::from(!self.older)
    }

    fn we_say(&mut self, kind: u8, length: usize) {
        self.older |= kind == HANDSHAKE && length < HELLO;
        // What is sealed before the server has said a word is a question sent early, and no end of the handshake.
        self.sealed += usize::from(kind == DATA && self.spoke);
    }

    fn they_say(&mut self, kind: u8, length: usize) {
        self.spoke = true;
        self.answers = kind != DATA || self.sealed == 0 || self.is_answer(length);
    }

    /// Whether a sealed record of the server's that comes after the handshake belongs to an answer.
    fn is_answer(&mut self, length: usize) -> bool {
        if self.web && length < if self.answered { SHORTER } else { SHORT } {
            // HTTP/2 begins with such ones, and by then all tickets are out.
            self.settled = true;
            return false;
        }
        if !self.settled && !self.older && TICKET.contains(&length) {
            let first = self.ticket.replace(length);
            self.settled = first.is_some();
            if first.is_none_or(|first| first.abs_diff(length) <= ALIKE) {
                return false;
            }
        }
        self.settled = true;
        self.answered = true;
        true
    }
}

/// A conversation that is sealed with QUIC, as HTTP/3 is: here not even the ends of what is said can be seen.
#[derive(Clone, Copy, Debug, Default)]
pub struct Quic {
    /// Whether its beginning was heard, whether the machine has asked anything beyond the handshake, and since when the
    /// server says anything beyond it, and how much.
    begun: bool,
    asks: bool,
    stands: Option<Instant>,
    said: usize,
}

impl Quic {
    fn counts(&mut self, piece: &Piece, now: Instant) -> bool {
        if piece.length < CONFIRMS {
            return false;
        }
        let handshake = piece.bytes.first().is_some_and(|byte| byte & LONG != 0);
        if piece.ours {
            self.asks |= !handshake;
            return true;
        }
        if handshake {
            self.begun = true;
            return !self.asks;
        }
        let stands = *self.stands.get_or_insert(now);
        self.said = self.said.saturating_add(piece.length);
        let housekeeping =
            self.said <= MOST && now.saturating_duration_since(stands) < HOUSEKEEPING;
        !self.asks || !self.begun || !housekeeping
    }
}

#[cfg(test)]
#[path = "sealed_tests.rs"]
mod tests;
