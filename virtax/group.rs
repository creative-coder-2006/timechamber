//! Machines that share one time. Their clocks are only ever moved together, all by the same number of cycles, and only
//! while every one of them rests and all that they sent each other has arrived. The time control of one of them leads; the
//! others do what it says. A machine by itself is a group of one. Knows nothing of KVM or sockets, so that every way it
//! can go is walked through in the tests.
//!
//! A machine that comes to rest is stopped, and its time control says until when it rests. It stays stopped until the
//! leader has it go on: because that time has come, because something came for it and it asks to, or because all are let
//! go. So a leap costs those that have something to do then, and nobody else, however many machines there are.
//!
//! Whether something is under way between them shows in the sums of what they sent and got. The sums may differ for good:
//! because something was lost, or because only one side had begun to count. To find out, all are kept stopped until
//! nothing can be under way any more, and say once more how they are.

/// How a machine was found when it was stopped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct How {
    /// When it was looked at, by the server's counter, which all of them share.
    pub at: u64,
    /// Until when it rests, by the machines' shared time: its next timer, or `u64::MAX` if none is set. Nothing for one that
    /// works or waits for somebody, and was only stopped because it was told to.
    pub until: Option<u64>,
    /// What it ever sent to the others and got from them ([`super::talk::weight`]).
    pub sent: u64,
    pub got: u64,
}

/// What the time controls of a group say to each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Word {
    /// From the leader: stop your machine, whatever it does.
    Stop,
    /// To the leader: the machine is stopped, and stays so until it is told to go on.
    Stopped(How),
    /// From the leader: your machine stays stopped. Say once more how it is.
    Again,
    /// To the leader: something came for the machine since it was stopped. It should go on.
    Wakes,
    /// From the leader: go on, your clocks moved by so many cycles in all since the group came together. With `rests` the
    /// machine is stopped again as soon as it rests; else it runs until it is told to stop.
    Go { moved: i64, rests: bool },
}

impl Word {
    /// How long a word is on the line.
    pub const LENGTH: usize = 40;

    pub fn bytes(&self) -> [u8; Self::LENGTH] {
        let numbers = match *self {
            Self::Stop => [1, 0, 0, 0, 0],
            Self::Stopped(how) => [
                if how.until.is_some() { 2 } else { 3 },
                how.at,
                how.until.unwrap_or(0),
                how.sent,
                how.got,
            ],
            Self::Wakes => [4, 0, 0, 0, 0],
            Self::Go { moved, rests } => [5, moved.cast_unsigned(), u64::from(rests), 0, 0],
            Self::Again => [6, 0, 0, 0, 0],
        };
        let mut bytes = [0; Self::LENGTH];
        for (eight, number) in bytes.as_chunks_mut().0.iter_mut().zip(numbers) {
            *eight = number.to_le_bytes();
        }
        bytes
    }

    pub fn read(bytes: &[u8; Self::LENGTH]) -> Option<Self> {
        let mut numbers = [0; 5];
        for (number, eight) in numbers.iter_mut().zip(bytes.as_chunks().0) {
            *number = u64::from_le_bytes(*eight);
        }
        let [kind, a, b, sent, got] = numbers;
        Some(match kind {
            1 => Self::Stop,
            2 | 3 => Self::Stopped(How {
                at: a,
                until: (kind == 2).then_some(b),
                sent,
                got,
            }),
            4 => Self::Wakes,
            5 => Self::Go {
                moved: a.cast_signed(),
                rests: b != 0,
            },
            6 => Self::Again,
            _ => return None,
        })
    }
}

/// Somebody said what makes no sense now. The group ends then, and each machine goes on by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfTurn(pub Word);

impl std::fmt::Display for OutOfTurn {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(to, "a time control said {:?} out of turn", self.0)
    }
}

impl std::error::Error for OutOfTurn {}

/// A group as its leader knows it. The leader's own machine is the first.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Leader {
    moved: i64,
    /// How each machine is that is stopped. Nothing for one that runs.
    how: Vec<Option<How>>,
    /// By how much the sums of what was sent and what came differ while nothing is under way.
    lost: u64,
}

impl Leader {
    pub fn new(machines: usize) -> Self {
        Self {
            moved: 0,
            how: vec![None; machines],
            lost: 0,
        }
    }

    /// Machine `who` said `word`: whether it is to go on.
    pub fn hears(&mut self, who: usize, word: Word) -> Result<bool, OutOfTurn> {
        match (self.how.get_mut(who), word) {
            (Some(how), Word::Stopped(said)) if how.is_none() => {
                *how = Some(said);
                Ok(false)
            }
            // One that was let go on in the meantime needs nothing more.
            (Some(how), Word::Wakes) => Ok(how.is_some()),
            _ => Err(OutOfTurn(word)),
        }
    }

    pub fn runs(&self, who: usize) -> bool {
        self.how.get(who).is_some_and(Option::is_none)
    }

    pub fn all_stopped(&self) -> bool {
        self.how.iter().all(Option::is_some)
    }

    /// The time that the machines share, `now` by the server's counter.
    pub fn time(&self, now: u64) -> u64 {
        now.wrapping_add_signed(self.moved)
    }

    /// The time that they share when the last of them was stopped. No clock may go back behind it.
    pub fn stood(&self) -> u64 {
        let last = self.how.iter().flatten().map(|how| how.at).max();
        self.time(last.unwrap_or(0))
    }

    /// What all machines ever sent each other, and what they got.
    fn sums(&self) -> (u64, u64) {
        self.how.iter().flatten().fold((0, 0), |(sent, got), how| {
            (sent.wrapping_add(how.sent), got.wrapping_add(how.got))
        })
    }

    /// Whether every machine is stopped and rests as far as it knows, whatever may be under way between them.
    fn quiet(&self) -> bool {
        self.how
            .iter()
            .all(|how| how.is_some_and(|how| how.until.is_some()))
    }

    /// Whether they all rest, and all that keeps them is something that they sent each other and that has not arrived.
    pub fn misses(&self) -> bool {
        let (sent, got) = self.sums();
        self.quiet() && sent.wrapping_sub(got) != self.lost
    }

    /// Machine `who` stays stopped and says once more how it is: what to tell it.
    pub fn again(&mut self, who: usize) -> Word {
        if let Some(how) = self.how.get_mut(who) {
            *how = None;
        }
        Word::Again
    }

    /// All were kept stopped for longer than anything is under way between them, and have said once more how they are.
    /// What differs now does so for good. Whether that is anything new.
    pub fn settles(&mut self) -> bool {
        let (sent, got) = self.sums();
        let before = std::mem::replace(&mut self.lost, sent.wrapping_sub(got));
        before != self.lost
    }

    /// How far all may be moved at once, `now` by the server's counter: to the first timer of any of them, or to `end` if
    /// that comes first, both by their shared time. Nothing unless all are stopped, all rest and nothing is under way, or
    /// if it would be no more than it `costs`.
    pub fn leap(&self, now: u64, end: u64, costs: u64) -> Option<u64> {
        if !self.quiet() || self.misses() {
            return None;
        }
        let timers = self.how.iter().flatten().filter_map(|how| how.until);
        let first = timers.fold(end, u64::min);
        first
            .checked_sub(self.time(now))
            .filter(|step| *step > costs)
    }

    /// The shared time is so many cycles ahead of the server's counter from now on. Each machine's clocks follow when it
    /// goes on.
    pub fn moves(&mut self, moved: i64) {
        self.moved = moved;
    }

    pub fn moved(&self) -> i64 {
        self.moved
    }

    /// Whether machine `who` is stopped and its time to go on has come, or it was never at rest.
    pub fn due(&self, who: usize, now: u64) -> bool {
        let how = self.how.get(who).copied().flatten();
        how.is_some_and(|how| how.until.is_none_or(|until| until <= self.time(now)))
    }

    /// Machine `who` goes on, and is stopped again when it `rests` or runs until it is told to stop: what to tell it.
    pub fn go(&mut self, who: usize, rests: bool) -> Word {
        if let Some(how) = self.how.get_mut(who) {
            *how = None;
        }
        Word::Go {
            moved: self.moved,
            rests,
        }
    }
}

/// One machine's side of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Follower {
    moved: i64,
    rests: bool,
    stopped: bool,
    asked: bool,
}

/// What a machine's time control does at a word of its leader's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Stop the machine, if it is not stopped, and say how it is.
    Stop,
    /// It is stopped already, and has said so.
    Nothing,
    /// Go on, the clocks moved by so many cycles from what they are.
    Go(i64),
}

impl Follower {
    /// How far the machine's clocks have been moved since the group came together.
    pub fn moved(&self) -> i64 {
        self.moved
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped
    }

    /// Whether the machine runs and is to be stopped as soon as it rests.
    pub fn may_rest(&self) -> bool {
        self.rests && !self.stopped
    }

    /// The machine is stopped, by itself or because it was told to: what to say.
    pub fn stops(&mut self, how: How) -> Word {
        self.stopped = true;
        Word::Stopped(how)
    }

    /// Something came for the machine while it is stopped: what to say, once.
    pub fn wakes(&mut self) -> Option<Word> {
        if !self.stopped || self.asked {
            return None;
        }
        self.asked = true;
        Some(Word::Wakes)
    }

    pub fn hears(&mut self, word: Word) -> Result<Act, OutOfTurn> {
        match word {
            Word::Stop if self.stopped => Ok(Act::Nothing),
            Word::Stop => Ok(Act::Stop),
            Word::Again if self.stopped => Ok(Act::Stop),
            Word::Go { moved, rests } if self.stopped => {
                let step = moved.wrapping_sub(self.moved);
                *self = Self {
                    moved,
                    rests,
                    stopped: false,
                    asked: false,
                };
                Ok(Act::Go(step))
            }
            _ => Err(OutOfTurn(word)),
        }
    }
}

#[cfg(test)]
#[path = "group_tests.rs"]
mod tests;
