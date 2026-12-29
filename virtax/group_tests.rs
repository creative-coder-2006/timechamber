//! Walks through every way that a small group of machines can go: each order in which their processors, their network
//! cards, the frames between them and the words of their time controls can take turns. At every step it is checked that no
//! time was skipped that somebody needed. Then the same walk with one rule broken at a time, which it has to notice.

use std::collections::VecDeque;
use std::hash::{Hash, Hasher};

use super::*;

/// The rules that are broken on purpose, one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Broken {
    /// What was sent is not compared with what came.
    NothingIsCounted,
    /// A machine that works is taken for one that rests.
    WorkIsRest,
    /// The first timer of all is not looked at.
    ATimerIsForgotten,
    /// What a machine laid on its card and the card has not sent.
    TheCardStillSends,
    /// What the card took from the net and has not handed over.
    TheCardHandsOver,
    /// An interrupt that came and was not taken yet.
    AnInterruptWaits,
    /// The frames are counted before the card is asked whether it has sent all.
    CountedTooSoon,
    /// The card is asked what it still hands over before the frames are counted.
    AskedTooSoon,
    /// The interrupts are looked at before the card is asked what it still hands over.
    LookedTooSoon,
    /// A machine goes on by itself once it has said that it rests.
    ItDoesNotWait,
    /// The end of the span that they were given.
    TheEndIsForgotten,
    /// What is missing is looked into although it may still be under way.
    SettledTooSoon,
    /// What is missing is taken for lost by what the machines said before it arrived.
    SettledByOldAnswers,
    /// The time that they were kept stopped for that counts as theirs.
    SettlingTakesTime,
    /// One machine is not moved with the others.
    OneStaysBehind,
    /// One machine is moved twice as far.
    OneIsMovedTwice,
    /// A machine that slept through several leaps is moved by the last one only.
    OneMissesLeaps,
    /// The leader does not wait for the last answer.
    OneIsNotAsked,
    /// The shared time goes on from when the first machine was stopped.
    TimeGoesBack,
    /// A machine for which something came is not let go on.
    NobodyIsWoken,
}

const EVERY: [Broken; 20] = [
    Broken::NothingIsCounted,
    Broken::WorkIsRest,
    Broken::ATimerIsForgotten,
    Broken::TheCardStillSends,
    Broken::TheCardHandsOver,
    Broken::AnInterruptWaits,
    Broken::CountedTooSoon,
    Broken::AskedTooSoon,
    Broken::LookedTooSoon,
    Broken::ItDoesNotWait,
    Broken::TheEndIsForgotten,
    Broken::SettledTooSoon,
    Broken::SettledByOldAnswers,
    Broken::SettlingTakesTime,
    Broken::OneStaysBehind,
    Broken::OneIsMovedTwice,
    Broken::OneMissesLeaps,
    Broken::OneIsNotAsked,
    Broken::TimeGoesBack,
    Broken::NobodyIsWoken,
];

/// The looks that a time control takes at a machine it has stopped, one after another, while everything else goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Look {
    CardSends,
    Counts,
    CardHandsOver,
    Processors,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
struct Machine {
    awake: bool,
    /// When its timer goes off, by its own clock.
    timer: Option<u64>,
    /// Whom the frames are for that it laid on its card.
    laid: VecDeque<u8>,
    /// How many frames its card took from the net, and how many of its interrupts wait to be taken.
    came: u8,
    waiting: u8,
    /// An interrupt from outside the group, which nobody counted. It may come just after a leap as well as just before.
    foreign: bool,
    sent: u64,
    got: u64,
    /// How far its clock was moved, and what it showed when it was stopped last.
    moved: i64,
    showed: u64,
    stopped: bool,
    side: Follower,
    /// Whether it is being looked at, how many looks were taken, and what they said; whether that was asked for.
    looking: bool,
    looks: u8,
    busy: bool,
    how: How,
    told: bool,
}

/// What the leader is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Leads {
    Lets,
    Stops,
    /// It keeps them stopped, at this time that they share.
    Keeps(u64),
    /// It keeps them stopped until nothing is under way between them, and then asks them once more how they are.
    Settles(u64),
    Asks(u64),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct World {
    /// The server's counter.
    now: u64,
    leader: Leader,
    leads: Leads,
    machines: Vec<Machine>,
    /// Whom each frame between two cards is for.
    air: Vec<u8>,
    /// What the machines have said and the leader has not heard yet, and the other way round.
    up: Vec<VecDeque<Word>>,
    down: Vec<VecDeque<Word>>,
    /// What may still happen.
    frames: u8,
    timers: u8,
    losses: u8,
    keeps: u8,
    foreign: u8,
}

#[derive(Clone, Copy)]
struct Setting {
    machines: u8,
    frames: u8,
    timers: u8,
    losses: u8,
    keeps: u8,
    foreign: u8,
    /// Whether they began to count what they send at different times.
    uneven: bool,
    /// How long the server's counter runs, and when the span ends that the machines were given.
    until: u64,
    end: u64,
    /// How many states there may be. Words that go to and fro for ever would make them without end.
    most: usize,
}

impl Machine {
    fn clock(&self, now: u64) -> u64 {
        now.wrapping_add_signed(self.moved)
    }

    fn due(&self, now: u64) -> bool {
        self.timer.is_some_and(|at| at <= self.clock(now))
    }

    /// Whether an interrupt waits for one of its processors.
    fn interrupted(&self, now: u64) -> bool {
        self.waiting > 0 || self.foreign || self.due(now)
    }

    fn stop(&mut self, now: u64, told: bool) {
        if !self.stopped {
            self.showed = self.clock(now);
        }
        self.stopped = true;
        self.told = told;
        (self.looking, self.looks, self.busy) = (true, 0, false);
    }

    /// It goes on. Nothing is left of its stop that would tell two states apart that are the same.
    fn goes_on(&mut self) {
        self.stopped = false;
        self.told = false;
        self.looking = false;
        (self.showed, self.looks, self.busy, self.how) = (0, 0, false, How::default());
    }
}

impl World {
    fn new(setting: &Setting) -> Self {
        let count = usize::from(setting.machines);
        let mut world = Self {
            now: 10,
            leader: Leader::new(count),
            leads: Leads::Lets,
            machines: (0..count)
                .map(|_| {
                    let mut side = Follower::default();
                    side.stops(How::default());
                    let go = Word::Go {
                        moved: 0,
                        rests: true,
                    };
                    side.hears(go).expect("it was stopped");
                    Machine {
                        awake: true,
                        side,
                        ..Default::default()
                    }
                })
                .collect(),
            air: Vec::new(),
            up: vec![VecDeque::new(); count],
            down: vec![VecDeque::new(); count],
            frames: setting.frames,
            timers: setting.timers,
            losses: setting.losses,
            keeps: setting.keeps,
            foreign: setting.foreign,
        };
        world.machines[0].sent = u64::from(setting.uneven);
        world
    }

    /// The order in which a machine that was stopped is looked at.
    fn order(broken: Option<Broken>) -> [Look; 4] {
        use Look::*;
        match broken {
            Some(Broken::CountedTooSoon) => [Counts, CardSends, CardHandsOver, Processors],
            Some(Broken::AskedTooSoon) => [CardSends, CardHandsOver, Counts, Processors],
            Some(Broken::LookedTooSoon) => [CardSends, Counts, Processors, CardHandsOver],
            _ => [CardSends, Counts, CardHandsOver, Processors],
        }
    }

    /// The next look at machine `at`. After the last one it goes on if it does not rest, unless it was told to stop.
    fn look(&mut self, at: usize, broken: Option<Broken>) {
        let now = self.now;
        let machine = &mut self.machines[at];
        let look = Self::order(broken)[usize::from(machine.looks)];
        machine.looks += 1;
        match look {
            Look::CardSends => {
                machine.busy |=
                    !machine.laid.is_empty() && broken != Some(Broken::TheCardStillSends);
            }
            Look::Counts => {
                (machine.how.sent, machine.how.got) = (machine.sent, machine.got);
                if broken == Some(Broken::NothingIsCounted) {
                    (machine.how.sent, machine.how.got) = (0, 0);
                }
            }
            Look::CardHandsOver => {
                machine.busy |= machine.came != 0 && broken != Some(Broken::TheCardHandsOver);
            }
            Look::Processors => {
                machine.busy |= machine.awake
                    || (machine.interrupted(now) && broken != Some(Broken::AnInterruptWaits));
                machine.how.at = now;
                machine.how.until = Some(match machine.timer {
                    Some(due) if broken != Some(Broken::ATimerIsForgotten) => due,
                    _ => u64::MAX,
                });
            }
        }
        if machine.looks < 4 {
            return;
        }
        machine.looking = false;
        if machine.busy && broken != Some(Broken::WorkIsRest) {
            if !machine.told {
                machine.goes_on();
                return;
            }
            machine.how.until = None;
        }
        let word = machine.side.stops(machine.how);
        self.up[at].push_back(word);
        if broken == Some(Broken::ItDoesNotWait) {
            machine.stopped = false;
        }
    }

    /// The leader has machine `at` go on.
    fn go(&mut self, at: usize) {
        let word = self.leader.go(at, true);
        self.down[at].push_back(word);
    }

    fn all_go(&mut self) {
        for at in 0..self.machines.len() {
            self.go(at);
        }
    }

    /// The leader hears the next word of machine `at`.
    fn hear(&mut self, at: usize, broken: Option<Broken>) -> Result<(), String> {
        let word = self.up[at].pop_front().expect("one is there");
        let go = self
            .leader
            .hears(at, word)
            .map_err(|error| error.to_string())?;
        if go && self.leads == Leads::Lets && broken != Some(Broken::NobodyIsWoken) {
            self.go(at);
        }
        Ok(())
    }

    /// Machine `at` does what its leader says.
    fn obey(&mut self, at: usize, broken: Option<Broken>) -> Result<(), String> {
        let word = self.down[at].pop_front().expect("one is there");
        let last = at + 1 == self.machines.len();
        let (now, before) = (self.now, self.machines[at].side.moved());
        let machine = &mut self.machines[at];
        let step = match machine
            .side
            .hears(word)
            .map_err(|error| error.to_string())?
        {
            Act::Nothing => return Ok(()),
            Act::Stop => {
                machine.stop(now, true);
                return Ok(());
            }
            Act::Go(step) => step,
        };
        machine.moved += match broken {
            Some(Broken::OneStaysBehind) if last => 0,
            Some(Broken::OneIsMovedTwice) if last => step * 2,
            Some(Broken::OneMissesLeaps) if last && before != machine.side.moved() => step.min(1),
            _ => step,
        };
        if machine.clock(now) < machine.showed {
            return Err(format!("the clock of machine {at} went back"));
        }
        machine.goes_on();
        Ok(())
    }

    /// What must hold whenever time is skipped.
    fn nobody_minds(&self, step: u64, end: u64) -> Result<(), String> {
        let time = self.leader.time(self.now);
        if !self.air.is_empty() {
            return Err("time was skipped while a frame was under way".into());
        }
        for (at, machine) in self.machines.iter().enumerate() {
            if !machine.stopped || machine.awake {
                return Err(format!("time was skipped while machine {at} worked"));
            }
            if !machine.laid.is_empty() {
                return Err(format!(
                    "time was skipped while the card of machine {at} was to send"
                ));
            }
            if machine.came != 0 || machine.waiting != 0 {
                return Err(format!(
                    "time was skipped while something waited for machine {at}"
                ));
            }
            if machine.timer.is_some_and(|due| due < time + step) {
                return Err(format!("the timer of machine {at} was passed over"));
            }
        }
        if time + step > end {
            return Err("the machines lived longer than they were given".into());
        }
        Ok(())
    }

    /// What must hold always: machines that run have the same time.
    fn check(&self) -> Result<(), String> {
        let mut running = self.machines.iter().filter(|machine| !machine.stopped);
        let first = running.next().map(|machine| machine.moved);
        if running.any(|machine| Some(machine.moved) != first) {
            return Err("two machines run and their clocks are apart".into());
        }
        Ok(())
    }

    /// Every state that may come next.
    fn next(&self, setting: &Setting, broken: Option<Broken>) -> Result<Vec<Self>, String> {
        let mut all = Vec::new();
        let mut may = |change: &dyn Fn(&mut Self) -> Result<(), String>| -> Result<(), String> {
            let mut world = self.clone();
            change(&mut world)?;
            world.air.sort_unstable();
            world.check()?;
            all.push(world);
            Ok(())
        };
        if self.now < setting.until {
            may(&|world| {
                world.now += 1;
                Ok(())
            })?;
        }
        for (at, machine) in self.machines.iter().enumerate() {
            let clock = machine.clock(self.now);
            if machine.awake && !machine.stopped {
                for to in
                    (0..setting.machines).filter(|to| usize::from(*to) != at && self.frames > 0)
                {
                    may(&|world| {
                        world.frames -= 1;
                        world.machines[at].laid.push_back(to);
                        Ok(())
                    })?;
                }
                for span in [1, 3].into_iter().filter(|_| self.timers > 0) {
                    may(&|world| {
                        world.timers -= 1;
                        world.machines[at].timer = Some(clock + span);
                        Ok(())
                    })?;
                }
                may(&|world| {
                    world.machines[at].awake = false;
                    Ok(())
                })?;
            }
            if !machine.awake && !machine.stopped && machine.interrupted(self.now) {
                may(&|world| {
                    let now = world.now;
                    let machine = &mut world.machines[at];
                    if machine.due(now) {
                        machine.timer = None;
                    }
                    machine.waiting = 0;
                    machine.foreign = false;
                    machine.awake = true;
                    Ok(())
                })?;
            }
            if !machine.laid.is_empty() {
                may(&|world| {
                    let to = world.machines[at].laid.pop_front().expect("one is there");
                    world.machines[at].sent += 1;
                    world.air.push(to);
                    Ok(())
                })?;
            }
            if machine.came > 0 {
                may(&|world| {
                    world.machines[at].came -= 1;
                    world.machines[at].waiting += 1;
                    Ok(())
                })?;
            }
            if self.foreign > 0 && !machine.foreign {
                may(&|world| {
                    world.foreign -= 1;
                    world.machines[at].foreign = true;
                    Ok(())
                })?;
            }
            // From beside it a machine may seem to rest at any time, rightly or not, and is stopped then.
            if !machine.stopped && machine.side.may_rest() {
                may(&|world| {
                    let now = world.now;
                    world.machines[at].stop(now, false);
                    Ok(())
                })?;
            }
            if machine.looking {
                may(&|world| {
                    world.look(at, broken);
                    Ok(())
                })?;
            } else if !self.down[at].is_empty() {
                may(&|world| world.obey(at, broken))?;
            }
            let came = machine.came > 0 || machine.waiting > 0 || machine.foreign;
            if came && machine.side.clone().wakes().is_some() {
                may(&|world| {
                    let word = world.machines[at].side.wakes().expect("it was to say so");
                    world.up[at].push_back(word);
                    Ok(())
                })?;
            }
            if !self.up[at].is_empty() && !matches!(self.leads, Leads::Keeps(_) | Leads::Settles(_))
            {
                may(&|world| world.hear(at, broken))?;
            }
            if self.leads == Leads::Lets && self.leader.due(at, self.now) {
                may(&|world| {
                    world.go(at);
                    Ok(())
                })?;
            }
        }
        for frame in 0..self.air.len() {
            if frame > 0 && self.air[frame] == self.air[frame - 1] {
                continue;
            }
            may(&|world| {
                let to = usize::from(world.air.remove(frame));
                world.machines[to].got += 1;
                world.machines[to].came += 1;
                Ok(())
            })?;
            if self.losses > 0 {
                may(&|world| {
                    world.air.remove(frame);
                    world.losses -= 1;
                    Ok(())
                })?;
            }
        }
        let end = match broken {
            Some(Broken::TheEndIsForgotten) => u64::MAX / 2,
            _ => setting.end,
        };
        match self.leads {
            Leads::Lets => {
                let mut leader = self.leader.clone();
                if broken == Some(Broken::OneIsNotAsked) && !leader.runs(0) && !leader.all_stopped()
                {
                    for at in 1..self.machines.len() {
                        let how = How {
                            at: self.now,
                            until: Some(u64::MAX),
                            ..How::default()
                        };
                        let _ = leader.hears(at, Word::Stopped(how));
                    }
                }
                if let Some(step) = leader.leap(self.now, end, 0) {
                    self.nobody_minds(step, setting.end)?;
                    may(&|world| {
                        let moved = world.leader.moved() + step.cast_signed();
                        world.leader.moves(moved);
                        Ok(())
                    })?;
                }
                if self.leader.misses() {
                    may(&|world| {
                        let time = world.leader.time(world.now);
                        world.leads = Leads::Settles(time.max(world.leader.stood()));
                        Ok(())
                    })?;
                }
                if self.keeps > 0 {
                    may(&|world| {
                        world.keeps -= 1;
                        world.leads = Leads::Stops;
                        for at in 0..world.machines.len() {
                            if world.leader.runs(at) {
                                world.down[at].push_back(Word::Stop);
                            }
                        }
                        Ok(())
                    })?;
                }
            }
            Leads::Asks(time) if self.leader.all_stopped() => {
                may(&|world| {
                    world.leader.settles();
                    world.leads = Leads::Keeps(match broken {
                        Some(Broken::SettlingTakesTime) => time - 1,
                        _ => time,
                    });
                    Ok(())
                })?;
            }
            Leads::Stops if self.leader.all_stopped() => {
                may(&|world| {
                    let first = world.machines.iter().map(|machine| machine.showed).min();
                    world.leads = Leads::Keeps(match broken {
                        Some(Broken::TimeGoesBack) => first.unwrap_or(0),
                        _ => world.leader.stood(),
                    });
                    Ok(())
                })?;
            }
            Leads::Stops | Leads::Asks(_) => {}
            Leads::Settles(time) => {
                if broken == Some(Broken::SettledByOldAnswers) {
                    may(&|world| {
                        world.leader.settles();
                        world.leads = Leads::Keeps(time);
                        Ok(())
                    })?;
                } else if self.air.is_empty() || broken == Some(Broken::SettledTooSoon) {
                    may(&|world| {
                        for at in 0..world.machines.len() {
                            let word = world.leader.again(at);
                            world.down[at].push_back(word);
                        }
                        world.leads = Leads::Asks(time);
                        Ok(())
                    })?;
                }
            }
            Leads::Keeps(time) => {
                may(&|world| {
                    let moved = time.wrapping_sub(world.now).cast_signed();
                    world.leader.moves(moved);
                    world.leads = Leads::Lets;
                    world.all_go();
                    Ok(())
                })?;
            }
        }
        Ok(all)
    }

    /// Whether nothing more happens by itself although somebody has something to do.
    fn stuck(&self) -> bool {
        self.machines.iter().any(|machine| {
            machine.stopped
                && (machine.looking
                    || machine.interrupted(self.now)
                    || machine.came > 0
                    || machine.awake)
        })
    }

    /// A number for the state that no other is likely to have in the age of the universe.
    fn number(&self) -> u128 {
        let hash = |salt: u64| {
            let mut hasher = std::hash::DefaultHasher::new();
            salt.hash(&mut hasher);
            self.hash(&mut hasher);
            u128::from(hasher.finish())
        };
        hash(1) << 64 | hash(2)
    }
}

/// How many states may be known and not looked into yet, many times more than there ever are.
const DEEPEST: usize = 5000;

/// Walks from the start until every state that can be reached was seen, or until something is wrong. Gives how many
/// states there are and in how many of them time was skipped.
fn walk(setting: &Setting, broken: Option<Broken>) -> Result<(usize, usize), String> {
    let first = World::new(setting);
    let mut seen = std::collections::HashSet::from([first.number()]);
    let mut open = vec![first];
    let mut skipped = 0;
    while let Some(world) = open.pop() {
        let next = world.next(setting, broken)?;
        if next.is_empty() && world.stuck() {
            return Err("a machine stays stopped for good".into());
        }
        for world in next {
            if seen.insert(world.number()) {
                skipped += usize::from(world.leader.moved() > 0);
                open.push(world);
            }
        }
        if seen.len() > setting.most || open.len() > DEEPEST {
            return Err("there is no end to what may happen".into());
        }
    }
    Ok((seen.len(), skipped))
}

/// The shortest way to what the walk found wrong, state by state, for whoever has to find out why.
fn story(setting: &Setting, broken: Option<Broken>) -> String {
    let first = World::new(setting);
    let mut seen = std::collections::HashSet::from([first.number()]);
    let mut all = vec![(first, usize::MAX)];
    let mut at = 0;
    while at < all.len() && all.len() < 200_000 {
        let why = match all[at].0.next(setting, broken) {
            Ok(next) if next.is_empty() && all[at].0.stuck() => {
                "a machine stays stopped for good".into()
            }
            Ok(next) => {
                for world in next {
                    if seen.insert(world.number()) {
                        all.push((world, at));
                    }
                }
                at += 1;
                continue;
            }
            Err(why) => why,
        };
        let mut told = vec![why];
        while let Some((world, before)) = all.get(at) {
            told.push(format!("{world:?}"));
            at = *before;
        }
        told.reverse();
        return told.join("\n\n");
    }
    "there is no short way to it".into()
}

const SMALL: Setting = Setting {
    machines: 2,
    frames: 1,
    timers: 1,
    losses: 0,
    keeps: 0,
    foreign: 0,
    uneven: false,
    until: 12,
    end: 14,
    most: 2_000_000,
};

const BIG: Setting = Setting {
    most: 60_000_000,
    ..SMALL
};

/// Walks through all of a setting, and says how many states there are.
fn all_is_well(name: &str, setting: &Setting) -> usize {
    let since = std::time::Instant::now();
    let (states, skipped) = walk(setting, None)
        .unwrap_or_else(|why| panic!("{name}: {why}\n\n{}", story(setting, None)));
    println!(
        "{name}: {states} states, time was skipped in {skipped}, {:.0?}",
        since.elapsed()
    );
    assert!(skipped > 1000, "{name}: time was hardly ever skipped");
    states
}

#[test]
fn a_small_group_never_skips_what_somebody_needs() {
    all_is_well("two machines, a frame, a timer", &SMALL);
}

#[test]
fn nor_if_it_is_stopped_for_a_while() {
    all_is_well(
        "the same, stopped for a while in between",
        &Setting {
            keeps: 1,
            frames: 0,
            ..SMALL
        },
    );
}

#[test]
fn nor_if_a_frame_is_lost() {
    all_is_well(
        "the same, and the frame may be lost",
        &Setting {
            losses: 1,
            until: 11,
            ..SMALL
        },
    );
}

#[test]
fn nor_if_they_began_to_count_at_different_times() {
    all_is_well(
        "the same, and one had begun to count before the other",
        &Setting {
            uneven: true,
            until: 11,
            ..SMALL
        },
    );
}

#[test]
fn nor_if_somebody_outside_calls() {
    all_is_well(
        "two machines, a timer, a call from outside",
        &Setting {
            foreign: 1,
            frames: 0,
            ..SMALL
        },
    );
}

#[test]
#[ignore = "takes some minutes"]
fn nor_does_a_bigger_one() {
    let states = all_is_well(
        "two machines, two frames, a timer",
        &Setting { frames: 2, ..BIG },
    ) + all_is_well(
        "two machines, a frame, two timers",
        &Setting { timers: 2, ..BIG },
    ) + all_is_well(
        "two machines, a frame, a timer, stopped for a while",
        &Setting { keeps: 1, ..BIG },
    ) + all_is_well(
        "two machines, two frames, one may be lost",
        &Setting {
            frames: 2,
            losses: 1,
            until: 11,
            ..BIG
        },
    ) + all_is_well(
        "two machines, a frame, a timer, a call from outside",
        &Setting { foreign: 1, ..BIG },
    ) + all_is_well(
        "two machines, two frames, a timer, one had begun to count before the other",
        &Setting {
            frames: 2,
            uneven: true,
            until: 11,
            ..BIG
        },
    ) + all_is_well(
        "three machines",
        &Setting {
            machines: 3,
            until: 11,
            ..BIG
        },
    );
    println!("{states} states in all");
}

#[test]
fn the_walk_notices_every_broken_rule() {
    let mut missed = Vec::new();
    for broken in EVERY {
        let setting = match broken {
            Broken::TimeGoesBack => Setting {
                keeps: 1,
                frames: 0,
                ..SMALL
            },
            Broken::OneMissesLeaps => Setting {
                frames: 0,
                timers: 2,
                end: 20,
                ..SMALL
            },
            Broken::NobodyIsWoken => Setting {
                frames: 0,
                foreign: 1,
                ..SMALL
            },
            Broken::SettlingTakesTime => Setting {
                uneven: true,
                frames: 0,
                ..SMALL
            },
            _ => SMALL,
        };
        match walk(&setting, Some(broken)) {
            Err(why) => println!("{broken:?}: {why}"),
            Ok((states, _)) => missed.push(format!("{broken:?} in {states} states")),
        }
    }
    assert!(missed.is_empty(), "not noticed: {missed:?}");
}

fn stopped(at: u64, until: Option<u64>, sent: u64, got: u64) -> Word {
    Word::Stopped(How {
        at,
        until,
        sent,
        got,
    })
}

#[test]
fn a_leap_is_as_far_as_the_first_timer_and_worth_what_it_costs() {
    let mut leader = Leader::new(2);
    assert!(
        !leader.all_stopped() && leader.runs(0) && leader.runs(1),
        "nobody has said anything"
    );
    assert!(!leader.runs(2), "there is no third");
    assert_eq!((leader.moved(), leader.stood()), (0, 0));
    assert_eq!(leader.hears(0, stopped(100, Some(500), 7, 0)), Ok(false));
    assert_eq!(leader.leap(100, 900, 0), None, "one has not answered");
    assert!(!leader.runs(0) && leader.runs(1));
    assert_eq!(
        leader.hears(1, stopped(103, Some(u64::MAX), 0, 7)),
        Ok(false)
    );
    assert!(leader.all_stopped());
    assert_eq!(leader.stood(), 103, "the last one's");
    assert!(!leader.misses());
    assert_eq!(leader.leap(110, 900, 0), Some(390), "to the timer");
    assert_eq!(leader.leap(110, 300, 0), Some(190), "to the end");
    assert_eq!(leader.leap(110, 900, 389), Some(390));
    assert_eq!(leader.leap(110, 900, 390), None, "it is not worth it");
    assert_eq!(leader.leap(501, 900, 0), None, "the timer is over");
    assert!(!leader.due(0, 499) && leader.due(0, 500) && !leader.due(1, 500));
    leader.moves(390);
    assert_eq!(
        (leader.moved(), leader.time(110), leader.stood()),
        (390, 500, 493)
    );
    assert!(leader.due(0, 110), "its timer goes off");
    assert!(!leader.due(1, 110), "the other one sleeps on");
    assert_eq!(
        leader.go(0, true),
        Word::Go {
            moved: 390,
            rests: true
        }
    );
    assert!(leader.runs(0) && !leader.runs(1) && !leader.due(0, 110));
    assert_eq!(
        leader.hears(0, stopped(120, Some(u64::MAX), 7, 0)),
        Ok(false)
    );
    assert_eq!(
        leader.leap(120, 900, 0),
        Some(390),
        "what the other one said is still true"
    );
}

#[test]
fn one_that_was_told_to_stop_goes_on_first() {
    let mut leader = Leader::new(1);
    leader.hears(0, stopped(100, None, 0, 0)).unwrap();
    assert!(
        leader.all_stopped() && leader.due(0, 100),
        "it never rested"
    );
    assert_eq!(leader.leap(100, 900, 0), None);
}

#[test]
fn whoever_wakes_is_let_go_on_once() {
    let mut leader = Leader::new(2);
    leader.hears(1, stopped(100, Some(500), 0, 0)).unwrap();
    assert_eq!(leader.hears(1, Word::Wakes), Ok(true));
    leader.go(1, false);
    assert_eq!(
        leader.hears(1, Word::Wakes),
        Ok(false),
        "said before it heard that it may"
    );
    let mut follower = Follower::default();
    assert_eq!(follower.wakes(), None, "it runs");
    let how = How::default();
    assert_eq!(follower.stops(how), Word::Stopped(how));
    assert!(follower.is_stopped());
    assert_eq!(follower.wakes(), Some(Word::Wakes));
    assert_eq!(follower.wakes(), None, "once is enough");
    assert!(!follower.may_rest());
    assert_eq!(
        follower.hears(Word::Go {
            moved: 0,
            rests: true
        }),
        Ok(Act::Go(0))
    );
    assert!(follower.may_rest(), "it was told that it may");
    follower.stops(how);
    assert!(!follower.may_rest(), "it does");
    assert_eq!(
        follower.wakes(),
        Some(Word::Wakes),
        "and once more the next time"
    );
}

#[test]
fn what_differs_for_good_is_found_out_once_and_the_rest_still_counts() {
    let round = |leader: &Leader, sent, got| {
        let mut leader = leader.clone();
        leader.hears(0, stopped(1, Some(9), sent, 0)).unwrap();
        leader.hears(1, stopped(1, Some(9), 0, got)).unwrap();
        leader
    };
    let fresh = Leader::new(2);
    let mut one = round(&fresh, 10, 4);
    assert!(one.misses());
    assert_eq!(one.leap(1, 9, 0), None);
    assert_eq!((one.again(0), one.again(1)), (Word::Again, Word::Again));
    assert!(
        one.runs(0) && one.runs(1) && !one.misses(),
        "nobody has answered yet"
    );
    let mut settled = round(&one, 10, 5);
    assert!(settled.settles(), "5 are lost");
    assert!(!settled.misses());
    assert_eq!(settled.leap(1, 9, 0), Some(8));
    settled.go(0, true);
    settled.go(1, true);
    assert!(
        !round(&settled, 15, 10).misses(),
        "all that was sent since has come"
    );
    assert!(round(&settled, 15, 9).misses(), "some of it has not");
    assert!(
        round(&settled, 15, 11).misses(),
        "what was lost has come after all"
    );
    assert!(!round(&settled, 15, 10).settles(), "nothing new");
    let mut whole = round(&settled, 15, 15);
    assert!(whole.settles() && !whole.misses());
    // One that works is asked nothing about what it sent.
    let mut busy = fresh.clone();
    busy.hears(0, stopped(1, None, 10, 0)).unwrap();
    busy.hears(1, stopped(1, Some(9), 0, 4)).unwrap();
    assert!(!busy.misses());
    assert_eq!(
        busy.again(2),
        Word::Again,
        "there is no third, which is no harm"
    );
}

#[test]
fn nobody_speaks_out_of_turn() {
    let mut leader = Leader::new(2);
    let how = stopped(1, Some(9), 0, 0);
    assert!(leader.hears(2, how).is_err(), "there is no third");
    assert!(leader.hears(1, how).is_ok());
    assert!(leader.hears(1, how).is_err(), "twice");
    assert!(
        leader.hears(1, Word::Stop).is_err()
            && leader
                .hears(
                    1,
                    Word::Go {
                        moved: 1,
                        rests: true
                    }
                )
                .is_err()
    );
    let mut follower = Follower::default();
    let go = Word::Go {
        moved: 5,
        rests: false,
    };
    assert!(follower.hears(go).is_err(), "it was not stopped");
    assert!(
        follower.hears(Word::Again).is_err(),
        "nor was it asked before"
    );
    assert_eq!(follower.hears(Word::Stop), Ok(Act::Stop));
    follower.stops(How::default());
    assert_eq!(
        follower.hears(Word::Stop),
        Ok(Act::Nothing),
        "both may say it at once"
    );
    assert!(follower.hears(Word::Wakes).is_err() && follower.hears(how).is_err());
    assert_eq!(
        follower.hears(Word::Again),
        Ok(Act::Stop),
        "it says once more how it is"
    );
    assert!(follower.is_stopped());
    assert_eq!(follower.hears(go), Ok(Act::Go(5)));
    assert_eq!(follower.moved(), 5);
    assert!(!follower.may_rest(), "it runs until it is told to stop");
    assert_eq!(follower.hears(Word::Stop), Ok(Act::Stop));
    follower.stops(How::default());
    assert_eq!(
        follower.hears(Word::Go {
            moved: 3,
            rests: true
        }),
        Ok(Act::Go(-2))
    );
}

#[test]
fn a_word_is_five_numbers_on_the_line() {
    let line = |numbers: [u64; 5]| -> Vec<u8> {
        numbers.iter().flat_map(|one| one.to_le_bytes()).collect()
    };
    assert_eq!(Word::LENGTH, 40);
    assert_eq!(Word::Stop.bytes()[..], line([1, 0, 0, 0, 0]));
    assert_eq!(stopped(5, Some(6), 8, 9).bytes()[..], line([2, 5, 6, 8, 9]));
    assert_eq!(stopped(5, None, 8, 9).bytes()[..], line([3, 5, 0, 8, 9]));
    assert_eq!(Word::Wakes.bytes()[..], line([4, 0, 0, 0, 0]));
    assert_eq!(Word::Again.bytes()[..], line([6, 0, 0, 0, 0]));
    assert_eq!(
        Word::Go {
            moved: -1,
            rests: false
        }
        .bytes()[..],
        line([5, u64::MAX, 0, 0, 0])
    );
    assert_eq!(
        Word::Go {
            moved: 7,
            rests: true
        }
        .bytes()[..],
        line([5, 7, 1, 0, 0])
    );
}

#[test]
fn a_word_is_read_as_it_was_said() {
    for word in [
        Word::Stop,
        Word::Again,
        stopped(5, Some(u64::MAX), 1 << 40, 7),
        stopped(5, None, 1 << 40, 7),
        Word::Wakes,
        Word::Go {
            moved: -12,
            rests: false,
        },
        Word::Go {
            moved: 12,
            rests: true,
        },
    ] {
        assert_eq!(Word::read(&word.bytes()), Some(word));
    }
    for kind in [0, 7, 9] {
        assert_eq!(Word::read(&[kind; Word::LENGTH]), None);
    }
}
