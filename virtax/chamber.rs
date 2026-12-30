//! Time control for a machine, or for several that share one time: lets them live an exact span of their own time, taking
//! them straight to the next timer whenever all of them only wait, and holds them still in between with their clocks
//! stopped. Spoken to over a socket beside the vmm's own. leap.rs says when a machine rests, group.rs when machines that
//! belong together may be moved, wire.rs what a machine waits for from outside, and clocks.rs has its hands on the
//! processors.

use std::io::{BufRead, BufReader, ErrorKind, Read as _, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use kvm_ioctls::VmFd;

use super::bus::lock;
use super::clocks::{Clocks, Read, taken};
use super::group::{Act, Follower, How, Leader, Word};
use super::leap::{Seen, cycles, nanos};
use super::pci;
use super::vcpu::Processors;
use super::wire::{self, Wire};

/// Where this vmm's time control listens: set once, from the path of its orders' socket.
pub static AT: OnceLock<PathBuf> = OnceLock::new();

/// How long the machine is watched without a break after it went on: mostly it sleeps again by then.
const CLOSELY: Duration = Duration::from_micros(200);
/// How long a time control whose machine is stopped looks for its leader's next word before it sleeps until one comes.
const A_MOMENT: Duration = Duration::from_micros(30);
/// The longest break between two looks.
const BREAK: Duration = Duration::from_micros(100);
/// The longest break after a stop that came to nothing.
const LONG_BREAK: Duration = Duration::from_millis(1);
/// A device's answer that the machine took no notice of for so long is one that it does not care for.
const UNCARED: Duration = Duration::from_millis(20);
/// Longer than anything is under way between two machines of a group.
const LOST: Duration = Duration::from_millis(100);
/// The longest that machines go on with something missing between them until it is looked into: those that talk without
/// a break over a slow net always miss something.
const DOUBT: Duration = Duration::from_secs(10);
/// How long another time control may take to answer, and virtax waits for this one to take its hands off the machine.
const WITHIN: Duration = Duration::from_secs(2);

/// How often whoever lets the machines live is told how far they are, if it asked for that.
const TELL: Duration = Duration::from_secs(1);

#[derive(Default)]
struct Lived {
    nanos: u64,
    leaps: u64,
    waited: Duration,
}

impl Lived {
    /// How far they are, `since` it began: for whoever let them live.
    fn told(&self, since: Instant) -> String {
        format!(
            "{} {} {} {}",
            self.nanos,
            since.elapsed().as_nanos(),
            self.leaps,
            self.waited.as_nanos()
        )
    }
}

/// How machines live a span.
#[derive(Clone, Copy)]
struct Life {
    /// Whether they go straight on to the next timer whenever they only wait, and whether not while an answer from outside
    /// is on its way.
    skip: bool,
    listen: bool,
    /// Whether whoever lets them live is told now and then how far they are.
    tell: bool,
}

/// Whether the time control has its hands on the machine.
#[derive(Default)]
struct Hands(Mutex<bool>, Condvar);

impl Hands {
    fn on(&self, on: bool) {
        *lock(&self.0) = on;
        self.1.notify_all();
    }

    fn off_within(&self, patience: Duration) -> bool {
        let (on, _) = self
            .1
            .wait_timeout_while(lock(&self.0), patience, |on| *on)
            .unwrap_or_else(PoisonError::into_inner);
        !*on
    }
}

/// The line to another machine's time control.
struct Line {
    stream: UnixStream,
    /// What has come of the next word.
    room: [u8; Word::LENGTH],
    come: usize,
}

impl Line {
    fn new(stream: UnixStream) -> std::io::Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            room: [0; Word::LENGTH],
            come: 0,
        })
    }

    fn say(&mut self, word: Word) -> std::io::Result<()> {
        self.stream.write_all(&word.bytes()).map_err(left)
    }

    /// The next word, if it is there. An error once the other one is gone.
    fn hears(&mut self) -> std::io::Result<Option<Word>> {
        while self.come < Word::LENGTH {
            match self.stream.read(&mut self.room[self.come..]) {
                Ok(0) => return Err(left(ErrorKind::ConnectionReset.into())),
                Ok(more) => self.come += more,
                Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(None),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(left(error)),
            }
        }
        self.come = 0;
        Word::read(&self.room)
            .map(Some)
            .ok_or_else(|| std::io::Error::other("a time control said something that is no word"))
    }
}

/// The other end of a line may be gone in more than one way, and all of them mean the same.
fn left(error: std::io::Error) -> std::io::Error {
    match error.kind() {
        ErrorKind::ConnectionReset | ErrorKind::BrokenPipe => {
            std::io::Error::other("a machine left the group")
        }
        _ => error,
    }
}

struct Control {
    clocks: Clocks,
    root: Arc<Mutex<pci::Root>>,
    /// The machines that share this one's time, this one as the first; and the lines to the others.
    leader: Leader,
    lines: Vec<Line>,
    /// Whether they were a group that is no more: whoever has their time in hand has to hear of it.
    parted: bool,
    /// This machine's own side of it, and how it was read when it was stopped, as long as it is.
    side: Follower,
    read: Option<Read>,
    /// The time that all of them stand still at.
    still: Option<u64>,
    /// Since when, at every look, something was missing of what the machines sent each other, and for how long it may be
    /// until that is looked into.
    missing: Option<Instant>,
    doubt: Duration,
    wire: Wire,
    /// The devices' answers that the machine has not taken notice of, and since when they are the same.
    unseen: (Vec<u16>, Instant),
    /// When this machine may be stopped again after a stop that came to nothing, and how long that was put off.
    again: (Instant, Duration),
    /// When it was seen last that only somebody outside keeps this machine, if it was so at the last look.
    kept: Option<Instant>,
    /// When it was last looked whether the caller is still there, and whether anything came for the stopped machine. Kept
    /// from one leap to the next: each takes much less time than there is between two looks.
    asked: Instant,
    looked: Instant,
    hands: Arc<Hands>,
    over: Arc<AtomicBool>,
}

/// Whether there is anything to read, or nobody to say it any more.
fn called(from: &UnixStream) -> bool {
    listens(&[from.as_raw_fd()], Duration::ZERO)
}

/// Waits until something comes at one of `these`, `at_most` so long: whether it did.
fn listens(these: &[RawFd], at_most: Duration) -> bool {
    let mut all: Vec<_> = these
        .iter()
        .map(|fd| libc::pollfd {
            fd: *fd,
            events: libc::POLLIN | libc::POLLRDHUP,
            revents: 0,
        })
        .collect();
    let time = libc::timespec {
        tv_sec: at_most.as_secs() as libc::time_t,
        tv_nsec: at_most.subsec_nanos().into(),
    };
    // SAFETY: the array and the time outlive the call, which writes only into the array.
    unsafe {
        libc::ppoll(
            all.as_mut_ptr(),
            all.len() as libc::nfds_t,
            &raw const time,
            std::ptr::null(),
        ) > 0
    }
}

/// Looks for something again and again: without a break at first, then with longer and longer ones. On a server that has no
/// processor to spare there is a short one from the beginning.
struct Patience(Instant);

impl Patience {
    fn new() -> Self {
        Self(Instant::now())
    }

    /// How long the next break is.
    fn pause(&self, crowded: bool) -> Duration {
        match self.0.elapsed() {
            elapsed if crowded => (elapsed / 8).clamp(BREAK / 10, BREAK),
            elapsed if elapsed < CLOSELY => Duration::ZERO,
            elapsed => (elapsed / 8).min(BREAK),
        }
    }
}

fn pause(span: Duration) {
    if span.is_zero() {
        std::hint::spin_loop();
    } else {
        std::thread::sleep(span);
    }
}

impl Control {
    /// Whether a device still has something to do for the machine, or has just done it.
    fn device_owes(&mut self) -> bool {
        let mut unseen = Vec::with_capacity(16);
        let owes = lock(&self.root).under_way(&mut unseen);
        if unseen != self.unseen.0 {
            self.unseen = (unseen, Instant::now());
        }
        owes || (!self.unseen.0.is_empty() && self.unseen.1.elapsed() < UNCARED)
    }

    /// Stops this machine, and says how it is if it rests or if it was `told` to stop: it stays stopped then. One that does
    /// not rest after all goes on at once.
    ///
    /// The order matters, since everything else goes on meanwhile. First whether its card has sent all that it was given;
    /// then what was sent and what came; then whether all that came was handed over; and last whether that has woken
    /// a processor. Asked the other way round, something could slip through between two questions. group_tests.rs walks
    /// through that too.
    fn stop(&mut self, told: bool, listen: bool) -> std::io::Result<Option<Word>> {
        self.hands.on(true);
        if !self.clocks.may_run() {
            return Err(taken());
        }
        self.clocks.hold()?;
        let mut device_owes = self.device_owes();
        self.wire.hear();
        let handed_over = self.wire.handed_over();
        device_owes |= !handed_over || self.device_owes();
        let read = self.clocks.read()?;
        let until = Seen {
            now: read.now,
            armed: &read.armed,
            asleep: read.asleep,
            hidden_timer: read.hidden_timer,
            device_owes,
            outside_owes: listen && self.wire.waits(),
        }
        .rests_until();
        // A timer that goes off sooner than a leap takes is waited for.
        let rests = until.is_some_and(|until| until > read.now + self.clocks.cost());
        if !rests && !told {
            self.clocks.release(Some(&read));
            // One that seems to rest and does not is not stopped again at once.
            let longer = (self.again.1 * 2).clamp(BREAK / 4, LONG_BREAK);
            self.again = (Instant::now() + longer, longer);
            return Ok(None);
        }
        self.again.1 = Duration::ZERO;
        self.looked = Instant::now();
        let how = How {
            at: read.server(read.now),
            until: until.map(|until| match until {
                u64::MAX => until,
                until => read.server(until).wrapping_add_signed(self.side.moved()),
            }),
            sent: self.wire.tally.sent,
            got: self.wire.tally.got,
        };
        self.read = Some(read);
        Ok(Some(self.side.stops(how)))
    }

    /// This machine does what its leader says, which may be this very control.
    fn obey(&mut self, word: Word, listen: bool) -> std::io::Result<Option<Word>> {
        match self.side.hears(word).map_err(std::io::Error::other)? {
            Act::Nothing => Ok(None),
            Act::Stop => self.stop(true, listen),
            Act::Go(step) => {
                if let Some(mut read) = self.read.take() {
                    if step != 0 {
                        self.clocks.shift(&mut read, step)?;
                    }
                    self.clocks.release(Some(&read));
                }
                Ok(None)
            }
        }
    }

    /// Whether this machine, which runs, seems to rest: seen from beside it.
    fn seems_to_rest(&mut self, listen: bool, waited: &mut Duration) -> bool {
        let kept = self.kept.take();
        if !self.clocks.rests() || self.device_owes() || Instant::now() < self.again.0 {
            return false;
        }
        if listen && self.wire.waits() {
            // Nothing keeps the machine but somebody outside, since it was so at the last look as well.
            let since = kept.unwrap_or_else(Instant::now);
            std::thread::sleep(BREAK / 2);
            let now = Instant::now();
            *waited += now - since;
            self.kept = Some(now);
            return false;
        }
        true
    }

    /// Whether something came for this machine since it was stopped. Frames are heard at once; what else there may be, such
    /// as a call from the server itself, is looked for now and then.
    fn woken(&mut self) -> std::io::Result<bool> {
        self.wire.hear();
        if self.wire.came() {
            return Ok(true);
        }
        if self.looked.elapsed() < LONG_BREAK {
            return Ok(false);
        }
        self.looked = Instant::now();
        Ok(self.device_owes() || !self.clocks.read()?.asleep)
    }

    /// Has machine `who` go on. With `rests` it is stopped again as soon as it rests.
    fn let_go(&mut self, who: usize, rests: bool) -> std::io::Result<()> {
        let word = self.leader.go(who, rests);
        match who.checked_sub(1) {
            Some(other) => self.lines[other].say(word),
            None => self.obey(word, false).map(|_| ()),
        }
    }

    fn all_go(&mut self, rests: bool) -> std::io::Result<()> {
        (0..=self.lines.len()).try_for_each(|who| self.let_go(who, rests))
    }

    /// Lets those go on whose time has come.
    fn due_ones_go(&mut self, rests: bool) -> std::io::Result<()> {
        for who in 0..=self.lines.len() {
            if self.leader.due(who, self.clocks.about_now()) {
                self.let_go(who, rests)?;
            }
        }
        Ok(())
    }

    /// Hears what the other machines' time controls have to say. Those that ask to go on may, unless `stopping`.
    fn hear_others(&mut self, stopping: bool) -> std::io::Result<()> {
        for at in 0..self.lines.len() {
            while let Some(word) = self.lines[at].hears()? {
                let go = self
                    .leader
                    .hears(at + 1, word)
                    .map_err(std::io::Error::other)?;
                if go && !stopping {
                    self.let_go(at + 1, true)?;
                }
            }
        }
        Ok(())
    }

    /// Stops all machines, and comes back once each has said how it is.
    fn stop_all(&mut self) -> std::io::Result<()> {
        for at in 0..self.lines.len() {
            if self.leader.runs(at + 1) {
                self.lines[at].say(Word::Stop)?;
            }
        }
        if self.leader.runs(0)
            && let Some(word) = self.obey(Word::Stop, false)?
        {
            self.leader.hears(0, word).map_err(std::io::Error::other)?;
        }
        self.all_answer()
    }

    /// Keeps all machines, which are stopped, for so long that nothing is under way between them any more, and finds out
    /// by how much what they sent and got differs then. Whether that is anything new. Their time has to stand still.
    fn settle(&mut self) -> std::io::Result<bool> {
        let since = Instant::now();
        while since.elapsed() < LOST {
            if !self.clocks.may_run() {
                return Err(taken());
            }
            std::thread::sleep(LONG_BREAK);
        }
        for at in 0..self.lines.len() {
            let word = self.leader.again(at + 1);
            self.lines[at].say(word)?;
        }
        let word = self.leader.again(0);
        if let Some(word) = self.obey(word, false)? {
            self.leader.hears(0, word).map_err(std::io::Error::other)?;
        }
        self.all_answer()?;
        let new = self.leader.settles();
        tracing::debug!(
            new,
            "what the machines sent each other and what came was compared"
        );
        Ok(new)
    }

    /// Waits until every machine has said how it is.
    fn all_answer(&mut self) -> std::io::Result<()> {
        let patience = Patience::new();
        loop {
            self.hear_others(true)?;
            if self.leader.all_stopped() {
                return Ok(());
            }
            if !self.clocks.may_run() {
                return Err(taken());
            }
            if patience.0.elapsed() > WITHIN {
                return Err(std::io::Error::other(
                    "a machine of the group does not answer",
                ));
            }
            pause(patience.pause(self.clocks.crowded()));
        }
    }

    /// Stops the machines' time.
    fn hold(&mut self) -> std::io::Result<()> {
        if self.parted {
            return Err(std::io::Error::other(
                "the machines do not share one time any more: one of them was paused, saved, moved or stopped",
            ));
        }
        if self.still.is_none() {
            self.stop_all().inspect_err(|_| self.part())?;
            self.still = Some(self.leader.stood());
        }
        Ok(())
    }

    /// Lets the machines go on from the time that they were stopped at.
    fn go_on(&mut self, rests: bool) -> std::io::Result<()> {
        let Some(time) = self.still.take() else {
            return Ok(());
        };
        let went = match &mut self.read {
            Some(read) => self.clocks.exactly_now(read),
            None => Err(taken()),
        };
        let went = went.and_then(|now| {
            self.leader.moves(time.wrapping_sub(now).cast_signed());
            self.all_go(rests)
        });
        went.inspect_err(|_| self.part())
    }

    /// Each machine goes on by itself from now on, whatever went wrong: none is left standing.
    fn part(&mut self) {
        self.parted |= !self.lines.is_empty();
        self.lines.clear();
        self.leader = Leader::new(1);
        self.side = Follower::default();
        self.read = None;
        self.still = None;
        self.missing = None;
        self.clocks.leave();
        self.hands.on(false);
    }

    /// Lets the machines go on in ordinary time. Those that share one time still do.
    fn set_free(&mut self) -> std::io::Result<()> {
        self.go_on(false)?;
        if self.lines.is_empty() {
            self.part();
        }
        Ok(())
    }

    /// Takes the hands off the machine: it lives by itself again, in ordinary time.
    fn leave(&mut self) -> std::io::Result<()> {
        let went = self.go_on(false);
        self.part();
        self.parted = false;
        went
    }

    /// Lets the machines live `span` nanoseconds of their time and stops them again. Ends sooner if whoever is at `from`
    /// says something else or leaves.
    fn live(&mut self, span: u64, life: Life, from: &UnixStream) -> std::io::Result<Lived> {
        self.hold()?;
        self.wire.join();
        self.clocks.linger(life.skip);
        let lived = self.live_together(span, life, from);
        self.clocks.linger(false);
        lived.inspect_err(|_| self.part())
    }

    fn live_together(
        &mut self,
        span: u64,
        life: Life,
        mut from: &UnixStream,
    ) -> std::io::Result<Lived> {
        let Life { skip, listen, tell } = life;
        let (since, mut told) = (Instant::now(), Instant::now());
        let khz = self.clocks.khz;
        let began = self.still.unwrap_or(0);
        let end = began.saturating_add(cycles(span, khz));
        let mut lived = Lived::default();
        self.go_on(skip)?;
        let mut patience = Patience::new();
        loop {
            if !self.clocks.may_run() {
                return Err(taken());
            }
            if self.asked.elapsed() > LONG_BREAK {
                self.asked = Instant::now();
                self.clocks.look_around();
                if called(from) {
                    break;
                }
            }
            self.hear_others(false)?;
            let time = self.leader.time(self.clocks.about_now());
            let left = end.saturating_sub(time);
            if left == 0 {
                break;
            }
            if tell && told.elapsed() > TELL {
                told = Instant::now();
                lived.nanos = nanos(time.saturating_sub(began), khz);
                // Whoever does not hear it any more is noticed as gone.
                let _ = writeln!(from, "so {}", lived.told(since));
            }
            if skip {
                if self.side.is_stopped() {
                    if self.woken()? {
                        self.let_go(0, true)?;
                    }
                } else if self.seems_to_rest(listen, &mut lived.waited)
                    && let Some(word) = self.stop(false, listen)?
                {
                    self.leader.hears(0, word).map_err(std::io::Error::other)?;
                }
                if self.leader.all_stopped()
                    && let Some(step) = self.leap(end)?
                {
                    self.leader.moves(self.leader.moved() + step.cast_signed());
                    lived.leaps += 1;
                    patience = Patience::new();
                }
            }
            self.due_ones_go(skip)?;
            let left = Duration::from_nanos(nanos(left, khz));
            pause(patience.pause(self.clocks.crowded()).min(left));
        }
        self.stop_all()?;
        // To the cycle if they rest then; those that work are stopped a few microseconds later.
        let time = match self.leader.time(self.clocks.about_now()) >= end {
            true => self.leader.stood().max(end),
            false => self.leader.stood(),
        };
        lived.nanos = nanos(time.saturating_sub(began), khz);
        self.still = Some(time);
        Ok(lived)
    }

    /// How far all machines, which are stopped, may be moved now, by the leader's rules. If something that they sent each
    /// other is missing at every look for longer than anything can be under way, that is looked into.
    fn leap(&mut self, end: u64) -> std::io::Result<Option<u64>> {
        let now = self.clocks.about_now();
        if !self.leader.misses() {
            (self.missing, self.doubt) = (None, LOST);
        } else if self.missing.get_or_insert_with(Instant::now).elapsed() > self.doubt {
            self.still = Some(self.leader.time(now).max(self.leader.stood()));
            self.doubt = match self.settle()? {
                true => LOST,
                false => (self.doubt * 2).min(DOUBT),
            };
            self.missing = None;
            self.go_on(true)?;
            return Ok(None);
        }
        Ok(self.leader.leap(now, end, self.clocks.cost()))
    }

    /// Brings the machines together whose time controls listen at `paths`: from now on they share this one's time.
    fn gather<'a>(&mut self, paths: impl Iterator<Item = &'a str>) -> std::io::Result<()> {
        self.leave()?;
        let mut group = wire::addresses();
        let mut lines = Vec::new();
        for path in paths {
            let stream = UnixStream::connect(path)?;
            stream.set_read_timeout(Some(WITHIN))?;
            let mut read = BufReader::new(stream.try_clone()?);
            writeln!(&stream, "follow")?;
            let mut said = String::new();
            read.read_line(&mut said)?;
            let mut words = said.split_whitespace();
            if words.next() != Some("ok") {
                return Err(std::io::Error::other(format!("{path}: {}", said.trim())));
            }
            if words.next().and_then(|khz| khz.parse().ok()) != Some(self.clocks.khz) {
                return Err(std::io::Error::other(format!(
                    "{path}: its clock is of another speed, as after a move from another server"
                )));
            }
            let addresses = words.filter_map(|word| word.parse::<std::net::Ipv4Addr>().ok());
            group.extend(addresses.map(|address| address.octets()));
            lines.push((stream, read));
        }
        let (patience, whole) = wire::asked_patience();
        let mut all = format!("with {patience} {}", u8::from(whole));
        for address in &group {
            all += &format!(" {}", std::net::Ipv4Addr::from(*address));
        }
        for (stream, read) in &mut lines {
            writeln!(stream, "{all}")?;
            let mut said = String::new();
            read.read_line(&mut said)?;
            if said.trim() != "ok" {
                return Err(std::io::Error::other(said));
            }
        }
        self.wire.join();
        self.wire.with(group);
        self.lines = lines
            .into_iter()
            .map(|(stream, _)| Line::new(stream))
            .collect::<Result<_, _>>()?;
        self.leader = Leader::new(1 + self.lines.len());
        // They began to count one after the other, while the machines went on.
        self.hold()?;
        self.settle().inspect_err(|_| self.part())?;
        self.set_free()
    }

    /// Does what the leader at `line` says, until it leaves.
    fn follow(&mut self, mut line: Line) -> std::io::Result<()> {
        self.clocks.linger(true);
        let mut patience = Patience::new();
        loop {
            if !self.clocks.may_run() {
                return Err(taken());
            }
            if self.asked.elapsed() > LONG_BREAK {
                self.asked = Instant::now();
                self.clocks.look_around();
            }
            let mut said = None;
            while let Some(word) = line.hears()? {
                said = self.obey(word, true)?.or(said);
                patience = Patience::new();
            }
            if self.side.is_stopped() {
                if said.is_none() && self.woken()? {
                    said = self.side.wakes();
                }
            } else if self.side.may_rest() && self.seems_to_rest(true, &mut Duration::default()) {
                said = self.stop(false, true)?;
                patience = Patience::new();
            }
            if let Some(word) = said {
                line.say(word)?;
            }
            // While the machine is stopped, only a word of the leader's or a frame can change anything.
            if self.side.is_stopped() && patience.0.elapsed() > A_MOMENT {
                let mut these = vec![line.stream.as_raw_fd()];
                these.extend(self.wire.sockets());
                listens(&these, LONG_BREAK);
            } else {
                pause(patience.pause(self.clocks.crowded()));
            }
        }
    }

    fn answer(&mut self, order: &str, to: &mut UnixStream) -> std::io::Result<()> {
        let mut words = order.split_whitespace();
        let word = words.next().unwrap_or("");
        let mut number = || words.next().and_then(|word| word.parse::<u64>().ok());
        let since = Instant::now();
        let done = match word {
            "here" => Ok(String::new()),
            "hold" => self.hold().map(|()| String::new()),
            "free" => self.set_free().map(|()| String::new()),
            // `real` skips nothing.
            "live" | "real" => match number() {
                Some(span) => {
                    let life = Life {
                        skip: word == "live",
                        listen: true,
                        tell: words.next() == Some("tell"),
                    };
                    self.live(span, life, to)
                        .map(|lived| format!(" {}", lived.told(since)))
                }
                None => Err(std::io::Error::other("no such order")),
            },
            "patience" => match number() {
                Some(span) => {
                    wire::patience(span, words.next() == Some("whole"));
                    Ok(String::new())
                }
                None => Err(std::io::Error::other("no such order")),
            },
            "with" => self.gather(words).map(|()| String::new()),
            _ => Err(std::io::Error::other("no such order")),
        };
        match done {
            Ok(said) => writeln!(to, "ok{said}"),
            Err(error) => writeln!(to, "failed {error}"),
        }
    }

    /// Serves one caller until it leaves. Then the machine goes on by itself, in ordinary time.
    fn serve(&mut self, mut to: UnixStream, wake: &UnixStream) -> std::io::Result<()> {
        to.set_nonblocking(false)?;
        let mut read = BufReader::new(to.try_clone()?);
        let mut order = String::new();
        loop {
            if read.buffer().is_empty() {
                comes(to.as_raw_fd(), wake);
                if self.over.load(Ordering::Relaxed) {
                    return Ok(());
                }
                if !self.clocks.may_run() {
                    // Paused, saved or about to stop, while nobody asked for anything.
                    let _ = self.go_on(false);
                    self.part();
                }
                if !called(&to) {
                    continue;
                }
            }
            order.clear();
            if read.read_line(&mut order)? == 0 {
                return Ok(());
            }
            if order.trim() == "follow" {
                return self.join(to, &mut read);
            }
            self.answer(order.trim(), &mut to)?;
        }
    }

    /// Becomes one of a group that another time control leads, and follows until that one leaves.
    fn join(
        &mut self,
        mut to: UnixStream,
        read: &mut BufReader<UnixStream>,
    ) -> std::io::Result<()> {
        self.leave()?;
        self.hands.on(true);
        let mut said = format!("ok {}", self.clocks.khz);
        for address in wire::addresses() {
            said += &format!(" {}", std::net::Ipv4Addr::from(address));
        }
        writeln!(to, "{said}")?;
        let mut order = String::new();
        read.read_line(&mut order)?;
        let mut words = order.split_whitespace();
        if words.next() != Some("with") {
            return Err(std::io::Error::other("nobody said with whom"));
        }
        let mut number = || words.next().and_then(|word| word.parse::<u64>().ok());
        if let (Some(patience), Some(whole)) = (number(), number()) {
            wire::patience(patience, whole != 0);
        }
        let group: Vec<_> = words
            .filter_map(|word| word.parse::<std::net::Ipv4Addr>().ok())
            .map(|address| address.octets())
            .collect();
        self.wire.join();
        self.wire.with(group);
        writeln!(to, "ok")?;
        let followed = Line::new(to).and_then(|line| self.follow(line));
        self.clocks.linger(false);
        followed
    }
}

/// Sleeps until there is something to do at `fd`, or until this is woken.
fn comes(fd: RawFd, wake: &UnixStream) {
    let one = |fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    let mut both = [one(fd), one(wake.as_raw_fd())];
    // SAFETY: the array outlives the call, which writes only into it.
    unsafe { libc::poll(both.as_mut_ptr(), 2, -1) };
    if both[1].revents != 0 {
        let mut said = [0u8; 64];
        let _ = (&*wake).read(&mut said);
    }
}

/// The time control of a running machine; dropping it lets go of the machine.
pub struct Chamber {
    at: PathBuf,
    /// The names it can be found by.
    links: Vec<PathBuf>,
    hands: Arc<Hands>,
    wake: UnixStream,
    over: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Chamber {
    /// Opens it for a machine whose counter makes `khz` thousand cycles a second. A machine runs without one where it
    /// cannot be opened: nothing but the skipping depends on it.
    pub fn open(
        processors: &Processors,
        helper: Option<RawFd>,
        vm: &Arc<VmFd>,
        root: &Arc<Mutex<pci::Root>>,
        khz: Option<u32>,
        names: Vec<String>,
    ) -> Option<Self> {
        let at = AT.get()?.clone();
        let _ = std::fs::remove_file(&at);
        let listener = UnixListener::bind(&at).ok()?;
        listener.set_nonblocking(true).ok()?;
        let khz = u64::from(khz.filter(|khz| *khz != 0)?);
        let (wake, woken) = UnixStream::pair().ok()?;
        woken.set_nonblocking(true).ok()?;
        let over = Arc::new(AtomicBool::new(false));
        let hands = Arc::new(Hands::default());
        let mut control = Control {
            clocks: Clocks::new(processors, helper, vm, khz, &over),
            root: root.clone(),
            leader: Leader::new(1),
            lines: Vec::new(),
            parted: false,
            side: Follower::default(),
            read: None,
            still: None,
            missing: None,
            doubt: LOST,
            wire: Wire::silent(),
            unseen: (Vec::new(), Instant::now()),
            again: (Instant::now(), Duration::ZERO),
            kept: None,
            asked: Instant::now(),
            looked: Instant::now(),
            hands: hands.clone(),
            over: over.clone(),
        };
        let ended = over.clone();
        let thread = std::thread::Builder::new()
            .name("virtax-chamber".into())
            .spawn(move || {
                // SAFETY: takes no pointer; short sleeps are then as short as asked.
                unsafe { libc::prctl(libc::PR_SET_TIMERSLACK, 1u64) };
                while !ended.load(Ordering::Relaxed) {
                    let Ok((to, _)) = listener.accept() else {
                        comes(listener.as_raw_fd(), &woken);
                        continue;
                    };
                    if let Err(error) = control.serve(to, &woken) {
                        tracing::debug!(%error, "whoever controlled the machine's time is gone");
                    }
                    if let Err(error) = control.leave() {
                        tracing::warn!(%error, "the machine goes on, but its clocks could not be set");
                    }
                }
            })
            .ok()?;
        let links = link(&at, names);
        Some(Self {
            at,
            links,
            hands,
            wake,
            over,
            thread: Some(thread),
        })
    }

    /// Has the time control take its hands off the machine, whose processors virtax has just stopped: from then on the
    /// machine's clocks are what virtax makes of them, until it lets the machine run again.
    pub fn let_go(&self) {
        let _ = (&self.wake).write(&[1]);
        if !self.hands.off_within(WITHIN) {
            tracing::warn!("the time control did not let go of the machine in time");
        }
    }
}

impl Drop for Chamber {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
        let _ = (&self.wake).write(&[1]);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        for link in &self.links {
            if std::fs::read_link(link).is_ok_and(|to| to == self.at) {
                let _ = std::fs::remove_file(link);
            }
        }
        let _ = std::fs::remove_file(&self.at);
    }
}

/// Makes a socket findable by each of the names, in a folder `time` beside it: the monitor is not told its machine's own
/// name, but knows its disks. A link that a dead monitor left behind is replaced.
fn link(at: &Path, names: Vec<String>) -> Vec<PathBuf> {
    let Some(folder) = at.parent().map(|folder| folder.join("time")) else {
        return Vec::new();
    };
    let _ = std::fs::create_dir_all(&folder);
    names
        .into_iter()
        .map(|name| folder.join(name))
        .filter(|link| {
            let _ = std::fs::remove_file(link);
            std::os::unix::fs::symlink(at, link).is_ok()
        })
        .collect()
}
