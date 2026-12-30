//! What of a sealed conversation is a question or an answer, and what is only housekeeping. Nobody outside sees what is
//! said over TLS or QUIC, but how long each piece of it is, and that tells most of it. The tickets for the next time that
//! a server hands out once a connection stands, the settings of HTTP/2 and the confirmations of QUIC come at once, however
//! long the answer takes. Whoever took them for the answer would skip the wait for the real one.
//!
//! The numbers are measured: at the front pages of 132 websites, and in 3300 conversations of Chrome's with 136 websites that
//! were opened with its own keys, so that it is known what each piece really was. prove/truth.py does that anew.

use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

/// The kinds of TLS records, the version that stands in all of them, how long a record's head is, and the most behind it.
const CIPHER: u8 = 20;
const HANDSHAKE: u8 = 22;
const DATA: u8 = 23;
const KINDS: RangeInclusive<u8> = CIPHER..=DATA;
const SINCE: [u8; 2] = [3, 3];
const HEAD: usize = 5;
const RECORD: usize = (16 << 10) + 2048;
/// No hello is as short as this, and everything that the older TLS 1.2 says after it is, at least at the end.
const HELLO: usize = 100;
/// How long tickets are: 74 to 991 bytes there, one or two of them, whose lengths differed by 16 bytes at most. And how soon
/// after the machine's last word of the handshake they come: all but 12 of 2266 did, and for one of these a question was open.
const TICKET: RangeInclusive<usize> = 64..=1500;
const ALIKE: usize = 16;
const TICKETS: Duration = Duration::from_millis(500);
/// With what is shorter HTTP/2 is set up: all but 2 of 2926 records were. What is shorter than any ticket has the settings
/// in it.
const SHORT: usize = 80;
const SETTINGS: usize = 74;
/// The same once the settings or an answer have come: only confirmations are left, and 3 records had more than two of them in
/// it. The shortest answer that came first had 55 bytes, but for 3 without a word. The older TLS 1.2 adds so much more to each.
const SHORTER: usize = 44;
const OLDER: usize = 7;

/// With what is shorter Chrome begins HTTP/2: with 87 bytes there, and older ones with 93, while its first question over the
/// older HTTP had more than 200. And how long its housekeeping in HTTP/2 is: what confirms the settings, what says "go on" or
/// "stop", what says how urgent something is, and a ping. It sent 5502 records that were so long, and 11 of them belonged to a
/// question.
const BEGINS: usize = 150;
const HOUSE: [usize; 4] = [26, 30, 31, 34];

/// The bits of a QUIC datagram's first byte that say that it is one, and that it opens the line or is said before it stands;
/// and those that tell what of that it is: the first words, a question sent early, or the end of the handshake.
const QUIC: u8 = 0x40;
const LONG: u8 = 0x80;
const KIND: u8 = 0x30;
const FIRST: u8 = 0x00;
const EARLY: u8 = 0x10;
const ENDS: u8 = 0x20;
/// What of the machine's is shorter only confirms: 68839 of Chrome's 80160 confirmations were, and 128 of its 12605 questions,
/// none of which was shorter than the second number. And what of a server's is, once its housekeeping is over: 12692 of 13113
/// confirmations were, while 173 of 12743 answers had no longer piece.
const CONFIRMS: usize = 56;
const NO_QUESTION: usize = 47;
const NO_ANSWER: usize = 49;
/// But whoever confirms does so at once: of 23750 confirmations between those numbers 4 came so long after the server had said
/// anything, and 110 of 128 questions did.
const AT_ONCE: Duration = Duration::from_millis(50);
/// How soon a server's housekeeping comes, and how much of it. Its last part answers the machine's end of the handshake: so it
/// has come once the way there and back is over, and this much more. It was 1981 bytes at most.
const HOUSEKEEPING: Duration = Duration::from_millis(10);
const MOST: usize = 2500;
/// How long Chrome's first datagrams are, 858 times out of 858 and as nobody else's: by that and by the version of QUIC its
/// conversations are told from others. As long as it has asked nothing, what is shorter than the last number only sets up the
/// line: 1157 of 1212 pieces were, and 6 of its 632 first questions.
const CHROME_FIRST: usize = 1250;
const VERSION: [u8; 4] = [0, 0, 0, 1];
const ASKS: usize = 230;

/// What a piece of a conversation counts for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Counts {
    /// For nothing: it only keeps house.
    #[default]
    Not,
    /// It is the machine's, and most likely keeps house as well, so that nobody answers it. But a question could happen to
    /// be as long: so it is waited for a while, as another part of an answer is.
    Hardly,
    /// It is a question, or belongs to an answer.
    Fully,
}

impl From<bool> for Counts {
    fn from(fully: bool) -> Self {
        if fully { Self::Fully } else { Self::Not }
    }
}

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
    pub fn counts(&mut self, piece: &Piece, connection: bool, web: bool, now: Instant) -> Counts {
        match piece.bytes {
            [HANDSHAKE, 3, _, _, _, 1, ..] if connection && piece.ours => {
                // A second hello, where the server wants another one, begins nothing anew.
                if !matches!(self, Self::Tls(_)) {
                    *self = Self::Tls(Tls::new(piece, web));
                }
            }
            [first, ..]
                if !connection && web && first & QUIC != 0 && !matches!(self, Self::Quic(_)) =>
            {
                *self = Self::Quic(Quic::default());
            }
            _ => {}
        }
        match self {
            Self::Open => Counts::Fully,
            Self::Tls(tls) => tls.counts(piece, now),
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
    /// number `from`. Whether they begin in the middle of a record; nothing if something before them is missing, until some
    /// begin with a head again.
    fn follow(&mut self, from: u32, bytes: &[u8], mut each: impl FnMut(u8, usize)) -> Option<bool> {
        let missing = self.next.wrapping_sub(from).cast_signed() < 0;
        if missing && is_head(bytes) {
            *self = Self::from(from);
        }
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

/// Whether these bytes look like the head of a record. Sealed ones do so once in sixteen million times by chance.
fn is_head(bytes: &[u8]) -> bool {
    matches!(bytes, [kind, one, two, high, low, ..] if KINDS.contains(kind)
        && [*one, *two] == SINCE
        && usize::from(u16::from_be_bytes([*high, *low])) <= RECORD)
}

/// Whether the first cipher that a hello offers is none. Chrome does that, and so does all that is built from it, so that
/// servers get used to what they do not know (RFC 8701). All of its 3018 hellos there did, and none of seven other programs.
fn is_chrome(hello: &[u8]) -> bool {
    // Before it stand the heads of the record and of the hello, its version, 32 bytes by chance, a name that has its length
    // before it, and how many ciphers there are.
    let name = HEAD + 4 + 2 + 32;
    let first = hello
        .get(name)
        .map(|length| name + 1 + usize::from(*length) + 2);
    let cipher = first.and_then(|first| hello.get(first..first + 2));
    cipher.is_some_and(|cipher| cipher[0] == cipher[1] && cipher[0] & 15 == 10)
}

/// A connection that is sealed with TLS, from the machine's hello on.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tls {
    web: bool,
    we: Records,
    they: Records,
    /// Whether the server has said anything, and how many sealed records the machine has said since. In TLS 1.3 the first
    /// one only ends the handshake, and in the `older` one before it, none does.
    spoke: bool,
    sealed: usize,
    older: bool,
    /// When the machine said its last word of the handshake.
    stands: Option<Instant>,
    /// The first record after the handshake that may be a ticket; whether no more can come; and whether an answer has come.
    ticket: Option<usize>,
    settled: bool,
    answered: bool,
    /// Whether the settings of HTTP/2 have come; whether it is Chrome that asks, and whether that has begun HTTP/2.
    settings: bool,
    chrome: bool,
    two: bool,
    /// What the machine's last record counts for, and the server's.
    asks: Counts,
    answers: Counts,
}

impl Tls {
    fn new(hello: &Piece, web: bool) -> Self {
        Self {
            web,
            we: Records::from(hello.from),
            they: Records::from(hello.heard),
            chrome: is_chrome(hello.bytes),
            ..Self::default()
        }
    }

    fn counts(&mut self, piece: &Piece, now: Instant) -> Counts {
        let mut side = if piece.ours { self.we } else { self.they };
        let before = if piece.ours { self.asks } else { self.answers };
        let mut counts = Counts::Not;
        let middle = side.follow(piece.from, piece.bytes, |kind, length| {
            let one = if piece.ours {
                self.we_say(kind, length, now)
            } else {
                self.they_say(kind, length, now)
            };
            counts = counts.max(one);
        });
        // Of a record whose head is not complete yet, nobody knows how long it is.
        let begun = piece.ours && side.come > 0;
        if piece.ours {
            self.we = side;
        } else {
            self.they = side;
        }
        // Where something is missing, whatever is said counts, as if it were open. And whoever has asked nothing yet has its
        // answer with whatever is said.
        if middle.is_none() || begun || (!piece.ours && !self.has_asked()) {
            return Counts::Fully;
        }
        // The rest of a record is what its beginning was.
        if middle == Some(true) {
            counts = counts.max(before);
        }
        counts
    }

    /// Whether the machine has asked anything beyond the handshake.
    fn has_asked(&self) -> bool {
        self.sealed > self.ends()
    }

    /// How many of the machine's sealed records belong to the handshake.
    fn ends(&self) -> usize {
        usize::from(!self.older)
    }

    fn we_say(&mut self, kind: u8, length: usize, now: Instant) -> Counts {
        self.older |= kind == HANDSHAKE && length < HELLO;
        let more = if self.older { OLDER } else { 0 };
        let keeps_house = self.two && HOUSE.iter().any(|house| house + more == length);
        // What is sealed before the server has said a word is a question sent early, and no end of the handshake.
        if kind == DATA && self.spoke {
            self.sealed += 1;
            self.stands.get_or_insert(now);
            self.two |= self.chrome && self.sealed == self.ends() + 1 && length < BEGINS;
        }
        // The end of the handshake asks nothing, and on the web nobody speaks before he is asked.
        let ends = self.web && !self.older && self.sealed == 1;
        self.asks = match kind {
            DATA if keeps_house || ends => Counts::Hardly,
            CIPHER if self.web && !self.older => Counts::Hardly,
            _ => Counts::Fully,
        };
        self.asks
    }

    fn they_say(&mut self, kind: u8, length: usize, now: Instant) -> Counts {
        self.spoke = true;
        self.answers = match kind {
            // With the older TLS a browser asks before the server has ended the handshake.
            CIPHER | HANDSHAKE => Counts::Not,
            DATA if self.sealed > 0 => self.is_answer(length, now).into(),
            _ => Counts::Fully,
        };
        self.answers
    }

    /// Whether a sealed record of the server's that comes after the handshake belongs to an answer.
    fn is_answer(&mut self, length: usize, now: Instant) -> bool {
        let short = match (self.settings || self.answered, self.older) {
            (false, _) => SHORT,
            (true, false) => SHORTER,
            (true, true) => SHORTER + OLDER,
        };
        if self.web && length < short {
            // HTTP/2 begins with such ones, and by then all tickets are out.
            self.settled = true;
            self.settings |= length < SETTINGS;
            // Whoever has only begun HTTP/2 so far has all it wanted with the settings.
            return self.settings && self.two && self.sealed == self.ends() + 1;
        }
        let since = |stands: Instant| now.saturating_duration_since(stands);
        self.settled |= self.stands.is_some_and(|stands| since(stands) >= TICKETS);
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
    /// Whether it is Chrome that asks, whether the server's handshake was heard, and whether the machine has asked anything
    /// beyond it.
    chrome: bool,
    begun: bool,
    asks: bool,
    /// When the machine said its first word, and when it ended the handshake; and the way there and back.
    opened: Option<Instant>,
    shook: Option<Instant>,
    way: Option<Duration>,
    /// How much the server has said beyond the handshake, and when it last said anything at all.
    said: usize,
    heard: Option<Instant>,
}

impl Quic {
    fn counts(&mut self, piece: &Piece, now: Instant) -> Counts {
        let first = piece.bytes.first().copied().unwrap_or_default();
        let handshake = first & LONG != 0;
        if piece.ours {
            return self.we_say(handshake.then_some(first & KIND), piece, now);
        }
        let since = |then: Instant| now.saturating_duration_since(then);
        self.heard = Some(now);
        self.way = self.way.or(self.opened.map(since));
        if piece.length < NO_ANSWER {
            return Counts::Not;
        }
        if handshake {
            self.begun = true;
            return (!self.asks).into();
        }
        self.said = self.said.saturating_add(piece.length);
        let until = self.way.unwrap_or_default() + HOUSEKEEPING;
        let soon = self.shook.is_none_or(|shook| since(shook) < until);
        let housekeeping = self.said <= MOST && soon;
        (!self.asks || !self.begun || !housekeeping).into()
    }

    /// The machine says something, and `kind` tells what it is as long as the line does not stand.
    fn we_say(&mut self, kind: Option<u8>, piece: &Piece, now: Instant) -> Counts {
        self.opened.get_or_insert(now);
        if kind == Some(ENDS) && piece.length >= CONFIRMS {
            self.shook = Some(now);
        }
        if piece.length < NO_QUESTION {
            return Counts::Not;
        }
        let since = |heard: Instant| now.saturating_duration_since(heard);
        let at_once = self.heard.is_none_or(|heard| since(heard) < AT_ONCE);
        if piece.length < CONFIRMS && at_once {
            return Counts::Hardly;
        }
        let opens = kind == Some(FIRST);
        self.chrome |= opens
            && piece.length == CHROME_FIRST
            && piece
                .bytes
                .get(1..5)
                .is_some_and(|version| version == VERSION);
        let sets_up = kind.is_some_and(|kind| kind != EARLY) || !self.asks;
        if self.chrome && (opens || (sets_up && piece.length < ASKS)) {
            return Counts::Hardly;
        }
        // Whoever else ends the handshake may ask something along with that, but nobody can tell.
        self.asks |= self.chrome || kind.is_none_or(|kind| kind == EARLY);
        Counts::Fully
    }
}

#[cfg(test)]
#[path = "sealed_tests.rs"]
mod tests;
