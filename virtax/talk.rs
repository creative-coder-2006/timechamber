//! What a machine waits for on its nets. Somebody outside answers in real time, whatever the machine's clocks say, so
//! while the machine has asked something and no answer has come, its time may not be skipped. Knows nothing of sockets,
//! so that it can be tested by itself; wire.rs listens for it.
//!
//! Every packet of its taps is looked at: its ports, flags and numbers, and where it is sealed how long its pieces are
//! (sealed.rs). A machine asks by a connection that it opens, by a datagram, by a ping, and before any of these for the card
//! that an address is at. Whoever connects to the machine waits for it, not it for them; but what it sends them has to be
//! confirmed, or it takes the line for dead.

use std::collections::HashMap;
use std::time::{Duration, Instant};

#[path = "sealed.rs"]
mod sealed;
use sealed::{Counts, Piece, Sealed};

/// How long an answer is waited for before the question counts as one that gets none, such as a connection that is kept
/// open for news.
pub const PATIENCE: Duration = Duration::from_secs(8);
/// The same for a card: whoever has it is on the machine's own net, and says so at once.
const NEAR: Duration = Duration::from_millis(500);
/// How long after a part of an answer the next part is expected, besides twice the way there and back: a server sends no
/// more than a few parts before it hears that they came. And many send the top of a page before they have made the rest: at
/// the front pages of 132 websites, asked from four servers, none of 70650 later parts came more than 880 ms after the one
/// before. Whoever has less patience with answers has less with their parts: such a share of it.
const MORE: Duration = Duration::from_secs(2);
const PARTS: u32 = 4;
/// No way there and back is longer.
const FAR: Duration = Duration::from_secs(1);
/// How long a conversation in which nothing is said is remembered.
const FORGOTTEN: Duration = Duration::from_secs(120);
/// What a packet that carries nothing counts for between two machines of a group: more than any number of bytes that can
/// be under way.
const EMPTY: u64 = 1 << 40;
/// The first port that Linux gives a connection of its own accord.
const EPHEMERAL: u16 = 32768;
/// Where the web's servers listen, over TLS as well as over QUIC.
const WEB: u16 = 443;
/// Where names are asked for. Each is asked for by a datagram of its own, and answered by one.
const NAMES: u16 = 53;

const IPV4: u16 = 0x0800;
const IPV6: u16 = 0x86dd;
const ARP: u16 = 0x0806;
const ICMP: u8 = 1;
const TCP: u8 = 6;
const UDP: u8 = 17;
/// Stands for the question which card has an address, which is no packet of IP's.
const CARD: u8 = 0;

const FIN: u8 = 1;
const SYN: u8 = 2;
const RST: u8 = 4;
const PSH: u8 = 8;
const ACK: u8 = 16;

/// A conversation, seen from the machine: its own port, and whom it talks with. A ping has its number for a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct With {
    protocol: u8,
    port: u16,
    far: [u8; 16],
    far_port: u16,
}

impl With {
    /// Whether the machine began a conversation whose beginning nobody heard, by the first thing that was heard of it:
    /// so it is unless the ports say otherwise, since waiting for nobody costs only time.
    fn began(&self, ours: bool) -> bool {
        match self.protocol {
            TCP => self.port >= EPHEMERAL || self.far_port < EPHEMERAL,
            UDP => ours || self.port >= EPHEMERAL,
            _ => true,
        }
    }

    /// Whether it is asked for names here.
    fn names(&self) -> bool {
        self.protocol == UDP && self.far_port == NAMES
    }
}

/// What one packet says of a conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Said {
    with: With,
    /// Whether the machine sent it.
    ours: bool,
    /// Whether it carries anything: how many bytes, and where they begin in the frame.
    words: bool,
    carries: usize,
    at: usize,
    /// Whether its sender has more to say and only waits to hear that this came.
    more: bool,
    /// The rest is TCP's: its flags; the numbers of the first byte that the packet carries and of the one behind its last,
    /// with one for each end of the line; how far the other side's were heard; and whether its sender takes no more now.
    flags: u8,
    from: u32,
    to: u32,
    heard: u32,
    full: bool,
}

impl Said {
    /// Reads a frame of `length` bytes of which `frame` is the beginning; nothing for one that asks nobody in particular
    /// and answers nothing.
    pub fn read(frame: &[u8], length: usize, ours: bool) -> Option<Self> {
        let two = |at: usize| Some(u16::from_be_bytes([*frame.get(at)?, *frame.get(at + 1)?]));
        let four = |at: usize| Some(u32::from(two(at)?) << 16 | u32::from(two(at + 2)?));
        let mut source = [0; 16];
        let mut target = [0; 16];
        let kind = two(12)?;
        let (protocol, at, end) = match kind {
            IPV4 => {
                source[..4].copy_from_slice(frame.get(26..30)?);
                target[..4].copy_from_slice(frame.get(30..34)?);
                let size = usize::from(two(16)?);
                // Only the first piece of a packet that was cut up says what it is.
                if two(20)? & 0x1fff != 0 {
                    return None;
                }
                (
                    *frame.get(23)?,
                    14 + usize::from(frame.get(14)? & 15) * 4,
                    if size == 0 { length } else { 14 + size },
                )
            }
            IPV6 => {
                source.copy_from_slice(frame.get(22..38)?);
                target.copy_from_slice(frame.get(38..54)?);
                let size = usize::from(two(18)?);
                (
                    *frame.get(20)?,
                    54,
                    if size == 0 { length } else { 54 + size },
                )
            }
            ARP => {
                source[..4].copy_from_slice(frame.get(28..32)?);
                target[..4].copy_from_slice(frame.get(38..42)?);
                (CARD, 20, length)
            }
            _ => return None,
        };
        let far = if ours { target } else { source };
        // To a group or to everybody: whoever hears it may answer, and mostly nobody does.
        if (kind == IPV4 && target[0] >= 224) || (kind == IPV6 && target[0] == 0xff) {
            return None;
        }
        let plain = |port| Self {
            with: With {
                protocol,
                port,
                far,
                far_port: 0,
            },
            ours,
            words: true,
            carries: 0,
            at: 0,
            more: false,
            flags: 0,
            from: 0,
            to: 0,
            heard: 0,
            full: false,
        };
        match protocol {
            // One asks with a 1 and is answered with a 2. Who has no address yet, or says its own, asks nobody.
            CARD => match (two(at)?, ours) {
                (1, true) => source[..4] != [0; 4] && source != target,
                (2, false) => true,
                _ => false,
            }
            .then(|| plain(0)),
            // One asks with an 8 and is answered with a 0, and both have the same number.
            ICMP => (kind == IPV4 && *frame.get(at)? == if ours { 8 } else { 0 })
                .then_some(plain(two(at + 4)?)),
            TCP | UDP => {
                let (from, to) = (two(at)?, two(at + 2)?);
                let (port, far_port) = if ours { (from, to) } else { (to, from) };
                let said = plain(port);
                let said = Self {
                    with: With {
                        far_port,
                        ..said.with
                    },
                    ..said
                };
                if protocol == UDP {
                    return Some(Self {
                        words: end > at + 8,
                        carries: end.saturating_sub(at + 8),
                        at: at + 8,
                        ..said
                    });
                }
                let flags = *frame.get(at + 13)?;
                let words = at + usize::from(frame.get(at + 12)? >> 4) * 4;
                let carries = end.saturating_sub(words);
                let ends = u32::from(flags & SYN != 0) + u32::from(flags & FIN != 0);
                let from = four(at + 4)?;
                Some(Self {
                    words: carries > 0,
                    carries,
                    at: words,
                    // Whoever has nothing more to send marks the last of it.
                    more: carries > 0 && flags & PSH == 0,
                    flags,
                    from,
                    to: from.wrapping_add(carries as u32).wrapping_add(ends),
                    heard: four(at + 8)?,
                    full: two(at + 14)? == 0 && flags & (SYN | FIN | RST) == 0,
                    ..said
                })
            }
            _ => None,
        }
    }

    /// Whether it opens a connection.
    fn opens(&self) -> bool {
        self.flags & (SYN | ACK) == SYN
    }

    /// What it carries, as far as that is in the `frame` that it was read from.
    pub fn carried<'a>(&self, frame: &'a [u8]) -> &'a [u8] {
        let end = frame.len().min(self.at + self.carries);
        frame.get(self.at..end).unwrap_or_default()
    }
}

/// Whether `one` of TCP's numbers comes after `other`. They begin anew once they run out.
fn after(one: u32, other: u32) -> bool {
    one.wrapping_sub(other).cast_signed() > 0
}

/// The later one of a number and one that may be known.
fn later(known: Option<u32>, new: u32) -> Option<u32> {
    known.filter(|known| after(*known, new)).or(Some(new))
}

/// What one side of a connection has said.
#[derive(Clone, Copy, Debug, Default)]
struct Side {
    /// Up to which number, and up to which one it is known to have come to the other side.
    to: Option<u32>,
    came: Option<u32>,
    /// Whether it has more to say, by the last of its words.
    more: bool,
    /// Whether it has hung up, and says nothing more.
    ended: bool,
}

impl Side {
    fn says(&mut self, said: &Said) {
        // What nobody heard is taken to have come. And one that carries nothing and begins before the end of what was said
        // asks whether the other side is still there.
        if self.to.is_none() || (!said.words && self.to == Some(said.from.wrapping_add(1))) {
            self.came = Some(said.from);
        }
        self.to = later(self.to, said.to);
        if said.words && self.to == Some(said.to) {
            self.more = said.more;
        }
        self.ended |= said.flags & FIN != 0;
    }

    /// The other side says up to where all of it has come.
    fn is_heard(&mut self, to: u32) {
        self.to = later(self.to, to);
        self.came = later(self.came, to);
    }

    fn under_way(&self) -> bool {
        self.to != self.came
    }
}

#[derive(Clone, Copy, Debug)]
struct Talk {
    /// Whether the machine began it.
    own: bool,
    /// Whether it has ended: whatever is still said is no part of it.
    over: bool,
    /// Since when a question of the machine's is open, how many names it asked for that are not answered yet, and when the
    /// last part of an answer came that may have more parts.
    asked: Option<Instant>,
    names: u32,
    part: Option<Instant>,
    /// What the machine has said and what the other side has, and whether that one takes no more now.
    we: Side,
    they: Side,
    full: bool,
    /// When the machine said the last thing that is not confirmed or answered yet; and the least time that one took, which
    /// is the way there and back.
    sent: Option<Instant>,
    way: Option<Duration>,
    last: Instant,
    /// What it is sealed with.
    sealed: Sealed,
}

impl Talk {
    fn new(own: bool, now: Instant) -> Self {
        Self {
            own,
            over: false,
            asked: None,
            names: 0,
            part: None,
            we: Side::default(),
            they: Side::default(),
            full: false,
            sent: None,
            way: None,
            last: now,
            sealed: Sealed::Open,
        }
    }

    fn hear(&mut self, said: &Said, carried: &[u8], now: Instant) {
        self.last = now;
        let piece = Piece {
            ours: said.ours,
            bytes: carried,
            length: said.carries,
            from: said.from,
            heard: said.heard,
        };
        let (connection, web) = (said.with.protocol == TCP, said.with.far_port == WEB);
        let mut counts = Counts::Not;
        if said.words {
            counts = self.sealed.counts(&piece, connection, web, now);
        }
        if said.ours {
            self.we_say(said, counts, now);
        } else {
            self.they_say(said, counts == Counts::Fully, now);
        }
        // Whoever hangs up after a question may still wait for the answer, which ends when the other side hangs up too and
        // all of it has come.
        let hangs_up = said.ours && said.flags & FIN != 0;
        self.over = self.we.ended && self.asked.is_none() && (hangs_up || !self.they.under_way());
    }

    /// The machine says something, which `counts` as a question or does not.
    fn we_say(&mut self, said: &Said, counts: Counts, now: Instant) {
        if said.with.protocol == TCP {
            let before = self.we.to;
            self.we.says(said);
            if said.flags & ACK != 0 {
                self.they.is_heard(said.heard);
            }
            if self.we.under_way() && self.we.to != before {
                self.sent = Some(now);
            }
        } else if counts != Counts::Not {
            self.sent = Some(now);
        }
        // One more try to open the connection is the same question once more.
        if self.they.ended || (said.opens() && self.asked.is_some()) {
            return;
        }
        if counts == Counts::Fully || said.opens() {
            self.asked = Some(now);
            self.names += u32::from(said.with.names());
        } else if counts == Counts::Hardly {
            self.part = Some(now);
        }
    }

    /// The other side says something: `words` is whether that belongs to an answer.
    fn they_say(&mut self, said: &Said, words: bool, now: Instant) {
        // What it only says once more is no answer to what was asked since, unless something was missing.
        let new = said.with.protocol != TCP
            || self.they.under_way()
            || self.they.to.is_none_or(|to| after(said.to, to));
        let answers = new && (words || said.flags & SYN != 0);
        let mut confirms = answers;
        if said.with.protocol == TCP {
            // It has come, since it is here: unless something before it is missing. Then the machine says when all has.
            let missing =
                self.they.under_way() || self.they.to.is_some_and(|to| after(said.from, to));
            self.they.says(said);
            if !missing {
                self.they.came = self.they.to;
            }
            if said.flags & ACK != 0 {
                self.we.is_heard(said.heard);
            }
            confirms = !self.we.under_way();
            self.full = said.full;
        }
        if confirms && let Some(sent) = self.sent.take() {
            let way = now.saturating_duration_since(sent).min(FAR);
            self.way = Some(self.way.map_or(way, |known| known.min(way)));
        }
        if self.they.ended {
            (self.asked, self.part) = (None, None);
        } else if answers && (self.we.ended || self.they.more) {
            self.asked = Some(now);
        } else if answers {
            self.names = self.names.saturating_sub(1);
            if self.names == 0 {
                self.asked = None;
            }
            // The answer to a ping has no parts, and neither has a card or a name.
            let parts = matches!(said.with.protocol, TCP | UDP) && !said.with.names();
            self.part = parts.then_some(now);
        }
    }

    /// Whether anything of it is on its way to the machine.
    fn waits(&self, protocol: u8, now: Instant, patience: Duration, whole: bool) -> bool {
        let within = |since: Instant, span| now.saturating_duration_since(since) < span;
        let asks = if protocol == CARD { NEAR } else { patience };
        let part = MORE.min(patience / PARTS) + 2 * self.way.unwrap_or_default();
        let answer = self.asked.is_some_and(|asked| within(asked, asks))
            || self.part.is_some_and(|came| within(came, part));
        let line = protocol == TCP
            && (self.we.under_way() || self.they.under_way() || self.full || (self.own && whole));
        // Who has not said a word may not be there. Whoever is confirms a try to open the connection at once.
        let word = if self.they.to.is_none() {
            FAR
        } else {
            patience
        };
        !self.over && ((self.own && answer) || (line && within(self.last, word)))
    }

    /// Whether this only tries once more to open the connection, since nobody has answered.
    fn tries_again(&self, said: &Said) -> bool {
        said.ours && said.opens() && self.they.to.is_none() && self.we.to == Some(said.to)
    }
}

/// The conversations of a machine.
#[derive(Default)]
pub struct Talks(HashMap<With, Talk>);

impl Talks {
    /// Takes in what was `said`, and what it `carried` as far as that is at hand.
    pub fn hear(&mut self, said: Said, carried: &[u8], now: Instant) {
        let talk = self
            .0
            .entry(said.with)
            .or_insert_with(|| Talk::new(said.with.began(said.ours), now));
        let begins = said.flags & SYN != 0;
        let opens = said.opens() && !talk.tries_again(&said);
        if opens || (talk.over && (begins || (said.ours && said.words))) {
            *talk = Talk::new(said.with.began(said.ours), now);
        }
        if begins {
            // Whoever sends the first packet of a connection began it, and whoever gets the second.
            talk.own = said.ours == said.opens();
        }
        if said.flags & RST != 0 {
            talk.over = true;
        }
        if !talk.over {
            talk.hear(&said, carried, now);
        }
    }

    /// Whether anything is on its way to the machine from outside: the answer to something that it asked less than
    /// `patience` ago, or the next part of one; or, of what was said on a connection, anything that has not been confirmed.
    /// With `whole`, a connection of its own counts as one question until somebody hangs up.
    pub fn waits(&mut self, now: Instant, patience: Duration, whole: bool) -> bool {
        self.0
            .retain(|_, talk| now.saturating_duration_since(talk.last) < FORGOTTEN.max(patience));
        self.0
            .iter()
            .any(|(with, talk)| talk.waits(with.protocol, now, patience, whole))
    }
}

/// What a packet between two machines of one group counts for, and who the other one is, for a frame of `length` bytes of
/// which `frame` is the beginning. What it carries is the same number of bytes at both ends, even if it is cut up or
/// put together with others on its way, and a packet that carries nothing is never cut or put together.
pub fn weight(frame: &[u8], length: usize, ours: bool) -> Option<([u8; 4], u64)> {
    let two = |at: usize| {
        Some(usize::from(u16::from_be_bytes([
            *frame.get(at)?,
            *frame.get(at + 1)?,
        ])))
    };
    if two(12)? != usize::from(IPV4) {
        return None;
    }
    let far = if ours { 30 } else { 26 };
    let far = frame.get(far..far + 4)?.try_into().ok()?;
    let head = usize::from(frame.get(14)? & 15) * 4;
    let size = match two(16)? {
        0 => length.checked_sub(14)?,
        size => size,
    };
    // A piece of a packet has no header of its own beyond the first.
    let whole = two(20)? & 0x3fff == 0;
    let inner = if *frame.get(23)? == TCP && whole {
        usize::from(frame.get(14 + head + 12)? >> 4) * 4
    } else {
        0
    };
    let carries = size.saturating_sub(head + inner) as u64;
    Some((far, if carries == 0 { EMPTY } else { carries }))
}

#[cfg(test)]
#[path = "talk_tests.rs"]
mod tests;
