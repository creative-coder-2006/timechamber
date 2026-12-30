//! A machine's processors and clocks in the hands of the time control: it sees from beside them when all processors
//! sleep, holds them, reads how they are, and moves whatever the machine counts its time by, all of it at once. For x86-64:
//! elsewhere arch::counter_khz names no counter, and nobody is given a time control.

use std::fs::File;
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kvm_ioctls::VmFd;

use super::arch;
use super::bus::lock;
use super::leap::{cycles, nanos};
use super::vcpu::{Gate, Processors, Vcpu, kick_thread};

const TSC: u32 = 0x10;
const TSC_DEADLINE: u32 = 0x6e0;

// KVM's requests, from linux/kvm.h; each is given the structure that it takes below.
const KVM_ENABLE_CAP: libc::c_ulong = 0x4068_aea3;
const KVM_CAP_HALT_POLL: u32 = 182;
const KVM_SET_CLOCK: libc::c_ulong = 0x4030_ae7b;
const KVM_GET_CLOCK: libc::c_ulong = 0x8030_ae7c;
const KVM_GET_MSRS: libc::c_ulong = 0xc008_ae88;
const KVM_SET_MSRS: libc::c_ulong = 0x4008_ae89;
const KVM_GET_MP_STATE: libc::c_ulong = 0x8004_ae98;
const KVM_GET_LAPIC: libc::c_ulong = 0x8400_ae8e;
const KVM_GET_VCPU_EVENTS: libc::c_ulong = 0x8040_ae9f;
const KVM_GET_STATS_FD: libc::c_ulong = 0xaece;
const KVM_SET_DEVICE_ATTR: libc::c_ulong = 0x4018_aee1;
const KVM_GET_DEVICE_ATTR: libc::c_ulong = 0x4018_aee2;

/// How long KVM looks on for work before it lets a sleeping processor's thread sleep, while time is skipped: as long as
/// the thread is awake, it is stopped and sent on in a few microseconds. Bounds what a sleeping processor costs.
const LINGER: u32 = 20_000;

/// About what a leap costs. A timer that goes off sooner is waited for.
const COST: Duration = Duration::from_micros(20);

/// How far the machine's date is ahead of this server's, in nanoseconds: what was skipped, less what it was held still.
/// Its real-time clock and the date that virtax gives it after a pause are told by it.
static AHEAD: AtomicI64 = AtomicI64::new(0);

pub fn ahead() -> i64 {
    AHEAD.load(Ordering::Relaxed)
}

/// For a machine that comes from a saved state: it stays as far ahead as it was.
pub fn set_ahead(nanos: i64) {
    AHEAD.store(nanos, Ordering::Relaxed);
}

/// How long the thread of a processor that is held looks on to be let go before it sleeps: mostly it is let go after a
/// few microseconds.
const A_MOMENT: Duration = Duration::from_micros(60);
/// How long an errand is left to the processor's own thread before the time control sees to it itself.
const BY_ITSELF: Duration = Duration::from_micros(3);

type Errand = Arc<dyn Fn(usize) + Send + Sync>;

/// What is done once for each processor while all are held, by their own threads as far as those look on: all at the same
/// time, and each where KVM has the processor's state at hand.
pub struct Errands {
    what: Mutex<Option<Errand>>,
    /// The number of the latest errand, and for each processor of the latest that somebody took on for it.
    latest: AtomicUsize,
    taken: Vec<AtomicUsize>,
    done: AtomicUsize,
    /// Whether the server has no processor to spare for threads that only look on.
    crowded: AtomicBool,
}

impl Errands {
    pub fn new(processors: usize) -> Self {
        Self {
            what: Mutex::new(None),
            latest: AtomicUsize::new(0),
            taken: (0..processors).map(|_| AtomicUsize::new(0)).collect(),
            done: AtomicUsize::new(0),
            crowded: AtomicBool::new(false),
        }
    }

    /// Whether the server has no processor to spare. Then whoever waits for another one sleeps instead of looking on: it
    /// would only keep that one waiting.
    pub fn crowded(&self) -> bool {
        self.crowded.load(Ordering::Relaxed)
    }

    /// Takes on errand `number` for processor `id`, unless somebody has. Each errand is taken on once for each, and only
    /// after the one before it.
    fn take(&self, id: usize, number: usize) -> bool {
        self.taken.get(id).is_some_and(|taken| {
            taken
                .compare_exchange(number - 1, number, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        })
    }

    /// Has `what` done for each processor and does `meanwhile` itself; comes back once all of it is done.
    fn run(&self, what: &Errand, meanwhile: impl FnOnce()) {
        *lock(&self.what) = Some(what.clone());
        self.done.store(0, Ordering::Release);
        let number = self.latest.fetch_add(1, Ordering::AcqRel) + 1;
        let since = Instant::now();
        meanwhile();
        while self.done.load(Ordering::Acquire) < self.taken.len() {
            std::hint::spin_loop();
            if since.elapsed() < BY_ITSELF {
                continue;
            }
            if let Some(id) = (0..self.taken.len()).find(|id| self.take(*id, number)) {
                what(id);
                self.done.fetch_add(1, Ordering::AcqRel);
            }
        }
        *lock(&self.what) = None;
    }

    /// What the thread of processor `id` does while it is held.
    pub fn attend(&self, id: usize, held: &AtomicBool) {
        let (mut since, mut seen) = (Instant::now(), 0);
        let looks_on = !self.crowded();
        while looks_on && held.load(Ordering::Acquire) && since.elapsed() < A_MOMENT {
            let latest = self.latest.load(Ordering::Acquire);
            if latest != seen {
                seen = latest;
                if latest != 0 && self.take(id, latest) {
                    // Set as long as this one is not done.
                    let what = lock(&self.what).clone();
                    if let Some(what) = what {
                        what(id);
                    }
                    self.done.fetch_add(1, Ordering::AcqRel);
                    since = Instant::now();
                }
            }
            std::hint::spin_loop();
        }
    }
}

/// Whether the server has a processor to spare. It has none if this machine alone needs them all, nor if the time
/// control's own thread had to wait for one lately, because other machines or programs want them too. Whoever looks on
/// then instead of sleeping keeps somebody from working, maybe the very one that it waits for.
#[derive(Default)]
struct Queue {
    alone: bool,
    /// Where the kernel says how long this thread has waited so far.
    waits: Option<File>,
    /// How long that was at the last look, and when that was.
    last: Option<(u64, Instant)>,
    until: Option<Instant>,
}

impl Queue {
    /// How often it is looked, what part of the time a wait has to be to count, and for how long it does then.
    const OFTEN: Duration = Duration::from_millis(5);
    const PART: u32 = 50;
    const STAYS: Duration = Duration::from_millis(100);

    /// For the thread that this is called on, and a machine with so many processors.
    fn begin(&mut self, processors: usize) {
        let there = std::thread::available_parallelism().map_or(1, usize::from);
        self.alone = processors >= there;
        self.waits = File::open("/proc/thread-self/schedstat").ok();
        self.last = None;
    }

    /// How long this thread has waited for a processor so far, in nanoseconds.
    fn waited(&self) -> Option<u64> {
        let mut text = [0u8; 80];
        let length = self.waits.as_ref()?.read_at(&mut text, 0).ok()?;
        let text = std::str::from_utf8(text.get(..length)?).ok()?;
        text.split_ascii_whitespace().nth(1)?.parse().ok()
    }

    fn look(&mut self) -> bool {
        let now = Instant::now();
        if self.last.is_none_or(|(_, then)| now - then >= Self::OFTEN)
            && let Some(waited) = self.waited()
        {
            self.note(waited, now);
        }
        self.crowded(now)
    }

    fn note(&mut self, waited: u64, now: Instant) {
        if let Some((before, then)) = self.last.replace((waited, now)) {
            let wait = Duration::from_nanos(waited.saturating_sub(before));
            if wait > (now - then) / Self::PART {
                self.until = Some(now + Self::STAYS);
            }
        }
    }

    fn crowded(&self, now: Instant) -> bool {
        self.alone || self.until.is_some_and(|until| now < until)
    }
}

/// Model-specific registers, as KVM reads and sets them.
#[repr(C)]
struct Msrs<const N: usize> {
    count: u32,
    pad: u32,
    entries: [Msr; N],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Msr {
    index: u32,
    reserved: u32,
    data: u64,
}

/// A processor's attribute; group 0, attribute 0 is the offset of its counter from the host's.
#[repr(C)]
struct Attribute {
    flags: u32,
    group: u32,
    attr: u64,
    addr: u64,
}

fn ioctl<T>(fd: RawFd, request: libc::c_ulong, argument: *mut T) -> std::io::Result<i32> {
    // SAFETY: each caller names the request with the structure KVM takes for it, alive over the call.
    match unsafe { libc::ioctl(fd, request as _, argument) } {
        ..0 => Err(std::io::Error::last_os_error()),
        answer => Ok(answer),
    }
}

fn msrs<const N: usize>(vcpu: RawFd, indices: [u32; N]) -> std::io::Result<[u64; N]> {
    let entry = |index| Msr {
        index,
        reserved: 0,
        data: 0,
    };
    let mut all = Msrs {
        count: N as u32,
        pad: 0,
        entries: indices.map(entry),
    };
    if ioctl(vcpu, KVM_GET_MSRS, &raw mut all)? != N as i32 {
        return Err(std::io::Error::other("KVM does not say a register"));
    }
    Ok(all.entries.map(|one| one.data))
}

fn set_msr(vcpu: RawFd, index: u32, data: u64) -> std::io::Result<()> {
    let mut one = Msrs {
        count: 1,
        pad: 0,
        entries: [Msr {
            index,
            reserved: 0,
            data,
        }],
    };
    match ioctl(vcpu, KVM_SET_MSRS, &raw mut one)? {
        1 => Ok(()),
        _ => Err(std::io::Error::other("KVM does not take a register")),
    }
}

fn offset(vcpu: RawFd, set: Option<u64>) -> std::io::Result<u64> {
    let mut value = set.unwrap_or(0);
    let mut attribute = Attribute {
        flags: 0,
        group: 0,
        attr: 0,
        addr: (&raw mut value) as u64,
    };
    let request = if set.is_some() {
        KVM_SET_DEVICE_ATTR
    } else {
        KVM_GET_DEVICE_ATTR
    };
    ioctl(vcpu, request, &raw mut attribute)?;
    Ok(value)
}

/// What one processor sleeps on.
#[derive(Clone, Copy, Debug, Default)]
struct Sleep {
    /// Whether it sleeps with no interrupt on its way to it.
    asleep: bool,
    /// Whether it counts on a timer of a kind that cannot be read to the cycle.
    hidden: bool,
}

/// How a processor that is held sleeps. Whatever is not known to be sleep is none.
fn sleep(vcpu: RawFd, takes_interrupts: bool) -> std::io::Result<Sleep> {
    const UNINITIALIZED: u32 = 1;
    const INIT_RECEIVED: u32 = 2;
    const HALTED: u32 = 3;
    let mut state = 0u32;
    ioctl(vcpu, KVM_GET_MP_STATE, &raw mut state)?;
    match state {
        // One that the machine has not started yet waits for another processor.
        UNINITIALIZED | INIT_RECEIVED => {
            return Ok(Sleep {
                asleep: true,
                hidden: false,
            });
        }
        HALTED => {}
        _ => return Ok(Sleep::default()),
    }
    // What came and was not taken yet: the processor is about to wake. An interrupt stands in the APIC's request
    // register; a non-maskable one, an exception or a system management interrupt only in KVM's own notes.
    let mut events = [0u8; 64];
    ioctl(vcpu, KVM_GET_VCPU_EVENTS, events.as_mut_ptr())?;
    let (exception, interrupt, nmi, smi) = (&events[..4], events[8], &events[12..14], events[25]);
    if exception[0] | exception[3] | interrupt | nmi[0] | nmi[1] | smi != 0 {
        return Ok(Sleep::default());
    }
    let mut apic = [0u32; 256];
    ioctl(vcpu, KVM_GET_LAPIC, apic.as_mut_ptr())?;
    let register = |at: usize| apic[at / 4];
    let requested = (0..8).any(|word| register(0x200 + word * 0x10) != 0);
    // The timer's entry: masked, or armed by its count (once or again and again) instead of by the counter.
    let (entry, count) = (register(0x320), register(0x380));
    let (masked, by_the_counter) = (entry & 1 << 16 != 0, entry >> 17 & 3 == 2);
    Ok(Sleep {
        // One that sleeps for good, such as a processor taken out of use, takes no interrupts.
        asleep: !(requested && takes_interrupts),
        hidden: !masked && !by_the_counter && count != 0,
    })
}

/// KVM's own counts of what a processor did, which can be read while it runs.
struct Counts {
    from: File,
    at: u64,
    length: usize,
    exits: usize,
    halts: usize,
    blocking: usize,
}

impl Counts {
    /// Only for a processor that is held: KVM answers nobody else.
    fn open(vcpu: RawFd) -> std::io::Result<Self> {
        let fd = ioctl::<u8>(vcpu, KVM_GET_STATS_FD, std::ptr::null_mut())?;
        // SAFETY: KVM made the descriptor for this call, and nobody else has it.
        let from = unsafe { File::from_raw_fd(fd) };
        let mut head = [0u8; 24];
        from.read_exact_at(&mut head, 0)?;
        let word = |bytes: &[u8], at: usize| {
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        };
        let (name, count) = (word(&head, 4) as usize, word(&head, 8) as usize);
        let (described, data) = (u64::from(word(&head, 16)), u64::from(word(&head, 20)));
        let mut all = vec![0u8; (16 + name) * count];
        from.read_exact_at(&mut all, described)?;
        let find = |wanted: &str| {
            all.chunks_exact(16 + name)
                .find(|one| one[16..].split(|byte| *byte == 0).next() == Some(wanted.as_bytes()))
                .map(|one| word(one, 8) as usize)
                .ok_or_else(|| std::io::Error::other(format!("KVM does not count {wanted}")))
        };
        let (exits, halts, blocking) = (find("exits")?, find("halt_exits")?, find("blocking")?);
        let (first, last) = (
            exits.min(halts).min(blocking),
            exits.max(halts).max(blocking),
        );
        Ok(Self {
            from,
            at: data + first as u64,
            length: last - first + 8,
            exits: exits - first,
            halts: halts - first,
            blocking: blocking - first,
        })
    }

    /// How often the processor left the machine, how often because the machine had nothing for it to do, and whether its
    /// thread sleeps for that now.
    fn read(&self) -> Option<(u64, u64, bool)> {
        let mut room = [0u8; 1024];
        let bytes = room.get_mut(..self.length)?;
        self.from.read_exact_at(bytes, self.at).ok()?;
        let number = |at: usize| {
            bytes
                .get(at..at + 8)
                .and_then(|eight| eight.try_into().ok())
                .map(u64::from_le_bytes)
        };
        Some((
            number(self.exits)?,
            number(self.halts)?,
            number(self.blocking)? != 0,
        ))
    }
}

/// What is known of a processor from beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Beside {
    exits: u64,
    halts: u64,
    /// How often it may have left the machine by now if it has not gone on since it halted; 0 for one that has.
    halted: u64,
    /// Its thread slept at the last look.
    slept: bool,
    rests: bool,
}

impl Beside {
    /// What the next look says: how often it left the machine, how often for a halt, and whether its thread sleeps.
    fn look(self, (exits, halts, sleeps): (u64, u64, bool)) -> Self {
        let halted = if halts != self.halts {
            // KVM counts the halt first and that the processor left the machine for it a moment later.
            exits + 1
        } else if exits > self.halted || (self.slept && !sleeps) {
            0
        } else {
            self.halted
        };
        Self {
            exits,
            halts,
            halted,
            slept: sleeps,
            // Asleep for KVM too, or halted and nothing has changed between two looks.
            rests: sleeps || (halted != 0 && halts == self.halts && exits == self.exits),
        }
    }
}

/// One processor of a machine that is held, as it was read. Times are in cycles of its own counter.
#[derive(Clone, Copy, Debug, Default)]
struct One {
    now: u64,
    /// When its timer goes off; 0 if it is not set.
    armed: u64,
    /// What its counter is ahead of this server's.
    ahead: u64,
    sleep: Sleep,
}

impl One {
    fn read(fd: RawFd, takes_interrupts: bool) -> std::io::Result<Self> {
        let [now, armed] = msrs(fd, [TSC, TSC_DEADLINE])?;
        Ok(Self {
            now,
            armed,
            ahead: offset(fd, None)?,
            sleep: sleep(fd, takes_interrupts)?,
        })
    }

    /// Moves its counter by `step`, and sets its timer again, since it was set against the counter as it was.
    fn shift(&mut self, fd: RawFd, step: i64) -> std::io::Result<()> {
        self.ahead = offset(fd, Some(self.ahead.wrapping_add_signed(step)))?;
        self.now = self.now.wrapping_add_signed(step);
        if self.armed != 0 {
            set_msr(fd, TSC_DEADLINE, self.armed)?;
        }
        Ok(())
    }
}

type Slots = Vec<Mutex<std::io::Result<One>>>;

/// What was read of a machine whose processors are held. Times are in cycles of its first processor's counter.
#[derive(Clone, Debug)]
pub struct Read {
    pub now: u64,
    /// When `now` was, by this server's clock: the machine's clocks run on while it is held.
    at: Instant,
    /// What it is ahead of this server's counter.
    ahead: u64,
    /// When each processor's timer goes off; 0 for one that is not set.
    pub armed: Vec<u64>,
    pub asleep: bool,
    pub hidden_timer: bool,
    sleeps: Vec<bool>,
}

impl Read {
    /// The machine's time now, if its clocks ran on.
    pub fn since(&self, khz: u64) -> u64 {
        self.now
            .saturating_add(cycles(self.at.elapsed().as_nanos() as u64, khz))
    }

    /// A time of the machine's by this server's counter, which all its machines count from.
    pub fn server(&self, time: u64) -> u64 {
        time.wrapping_sub(self.ahead)
    }
}

/// What every processor is asked while it is held: how it is, and to move its time by so many cycles.
struct Asked {
    read: Errand,
    shift: Errand,
    step: Arc<AtomicI64>,
    slots: Arc<Slots>,
}

impl Asked {
    fn of(vcpus: &[Vcpu], fds: &[RawFd]) -> Self {
        let (vcpus, fds) = (Arc::new(vcpus.to_vec()), Arc::new(fds.to_vec()));
        let slots: Arc<Slots> =
            Arc::new(fds.iter().map(|_| Mutex::new(Ok(One::default()))).collect());
        let step = Arc::new(AtomicI64::new(0));
        let read = {
            let (slots, fds) = (slots.clone(), fds.clone());
            Arc::new(move |id: usize| {
                let takes_interrupts = arch::takes_interrupts(&mut lock(&vcpus[id]));
                *lock(&slots[id]) = One::read(fds[id], takes_interrupts);
            })
        };
        let shift = {
            let (slots, step) = (slots.clone(), step.clone());
            Arc::new(move |id: usize| {
                let mut slot = lock(&slots[id]);
                if let Ok(one) = &mut *slot
                    && let Err(error) = one.shift(fds[id], step.load(Ordering::Acquire))
                {
                    *slot = Err(error);
                }
            })
        };
        Self {
            read,
            shift,
            step,
            slots,
        }
    }

    /// What each processor said.
    fn said(&self) -> std::io::Result<Vec<One>> {
        self.slots
            .iter()
            .map(|slot| match &*lock(slot) {
                Ok(one) => Ok(*one),
                Err(error) => Err(std::io::Error::new(error.kind(), error.to_string())),
            })
            .collect()
    }
}

/// Why a machine cannot be held any more: virtax has its own hands on it.
pub fn taken() -> std::io::Error {
    std::io::Error::other("the machine was paused, saved, moved or stopped")
}

pub struct Clocks {
    gate: Arc<Gate>,
    threads: Vec<libc::pthread_t>,
    /// The processors, and the descriptors by which KVM knows them.
    vcpus: Vec<Vcpu>,
    fds: Vec<RawFd>,
    asked: Option<Asked>,
    /// From virtax 0.1.26 on: the processor that puts the machine's memory back in sight. The machine is never told of
    /// it, but KVM keeps the machine's clock well only while all its processors count alike, this one too.
    helper: Option<RawFd>,
    vm: Arc<VmFd>,
    /// How many thousand cycles the machine's counter makes a second.
    pub khz: u64,
    /// Set when the machine ends: its processors come no more.
    over: Arc<AtomicBool>,
    counts: Vec<Counts>,
    beside: Vec<Beside>,
    /// The machine's counter and KVM's clock at one instant. The second is always worked out from the first by these, so
    /// that no error of a leap is still there after the next.
    pair: Option<(u64, u64)>,
    /// This server's counter when a machine's was read last, and when that was.
    read_at: (u64, Instant),
    /// How far the machine's date was ahead when it started here, and by how many cycles its time was moved since.
    started_ahead: i64,
    moved: i64,
    queue: Queue,
}

// SAFETY: a pthread_t only names a processor's thread, and the time control is dropped before those are joined.
unsafe impl Send for Clocks {}

impl Clocks {
    pub fn new(
        processors: &Processors,
        helper: Option<RawFd>,
        vm: &Arc<VmFd>,
        khz: u64,
        over: &Arc<AtomicBool>,
    ) -> Self {
        let vcpus = processors.vcpus().to_vec();
        Self {
            gate: processors.gate(),
            threads: processors.threads(),
            fds: Vec::new(),
            asked: None,
            vcpus,
            helper,
            vm: vm.clone(),
            khz,
            over: over.clone(),
            counts: Vec::new(),
            beside: Vec::new(),
            pair: None,
            read_at: (0, Instant::now()),
            started_ahead: ahead(),
            moved: 0,
            queue: Queue::default(),
        }
    }

    /// What a leap costs, in cycles.
    pub fn cost(&self) -> u64 {
        cycles(COST.as_nanos() as u64, self.khz)
    }

    /// This server's counter, as far as it can be told since it was read last. It is off by a few millionths of that time.
    pub fn about_now(&self) -> u64 {
        let (counter, at) = self.read_at;
        counter.saturating_add(cycles(at.elapsed().as_nanos() as u64, self.khz))
    }

    /// Brings what was `read` up to now, and gives this server's counter to the cycle. Only while the machine is held.
    pub fn exactly_now(&mut self, read: &mut Read) -> std::io::Result<u64> {
        let at = Instant::now();
        let [now] = msrs(self.fds[0], [TSC])?;
        (read.now, read.at) = (now, at);
        self.read_at = (read.server(now), at);
        Ok(self.read_at.0)
    }

    /// Whether whoever waits for the machine sleeps instead of looking on.
    pub fn crowded(&self) -> bool {
        self.gate.errands.crowded()
    }

    /// Notes whether the server has a processor to spare.
    pub fn look_around(&mut self) {
        let crowded = self.queue.look();
        self.gate.errands.crowded.store(crowded, Ordering::Relaxed);
    }

    /// Whether virtax wants the machine to run: not while it is paused or saved, nor once it is to stop.
    pub fn may_run(&self) -> bool {
        self.gate.runs() && !self.over.load(Ordering::Relaxed)
    }

    /// Has KVM look on for a moment before a sleeping processor's thread sleeps, or as long as it does by itself.
    pub fn linger(&mut self, linger: bool) {
        let by_itself = || {
            std::fs::read_to_string("/sys/module/kvm/parameters/halt_poll_ns")
                .ok()
                .and_then(|text| text.trim().parse().ok())
                .unwrap_or(200_000)
        };
        let present = self.gate.present().into_iter().filter(|present| *present);
        self.queue.begin(present.count());
        self.look_around();
        let mut asked = [0u32; 26];
        asked[0] = KVM_CAP_HALT_POLL;
        asked[2] = if linger { LINGER } else { by_itself() };
        let _ = ioctl(self.vm.as_raw_fd(), KVM_ENABLE_CAP, asked.as_mut_ptr());
    }

    /// Holds every processor, and comes back once all are out of the machine. Not for a machine that is being stopped.
    pub fn hold(&mut self) -> std::io::Result<()> {
        self.gate.set_held(true);
        loop {
            for thread in &self.threads {
                kick_thread(*thread);
            }
            match self.gate.held(self.threads.len(), Duration::from_millis(2)) {
                Some(true) => break,
                Some(false) if !self.over.load(Ordering::Relaxed) => {}
                _ => {
                    self.gate.set_held(false);
                    return Err(taken());
                }
            }
        }
        if self.fds.is_empty() {
            self.fds = self
                .vcpus
                .iter()
                .map(|vcpu| lock(vcpu).as_raw_fd())
                .collect();
            self.beside = vec![Beside::default(); self.fds.len()];
            self.asked = Some(Asked::of(&self.vcpus, &self.fds));
        }
        if self.pair.is_none() {
            self.compare()?;
        }
        Ok(())
    }

    /// Others may set the machine's clocks from now on.
    pub fn leave(&mut self) {
        self.pair = None;
        self.release(None);
    }

    /// Lets the processors go on. Those that sleep, by what was `read`, are taken to sleep until something shows that
    /// they went on.
    pub fn release(&mut self, read: Option<&Read>) {
        if let Some(read) = read {
            let soon = read.since(self.khz) + self.cost();
            for (at, beside) in self.beside.iter_mut().enumerate() {
                if let Some((exits, halts, _)) = self.counts.get(at).and_then(Counts::read) {
                    // One that wakes in a moment is not taken to its timer, and so not stopped for it either.
                    let armed = read.armed.get(at).copied().unwrap_or(0);
                    let rests = read.sleeps.get(at).copied().unwrap_or(false)
                        && (armed == 0 || armed > soon);
                    *beside = Beside {
                        exits,
                        halts,
                        halted: if rests { exits } else { 0 },
                        slept: false,
                        rests,
                    };
                }
            }
        }
        self.gate.set_held(false);
    }

    /// Whether every processor seems to sleep. Said from beside them, without a stop: whether it is so shows once they
    /// are held.
    pub fn rests(&mut self) -> bool {
        let present = self.gate.present();
        let mut all = true;
        for (at, (counts, beside)) in self.counts.iter().zip(&mut self.beside).enumerate() {
            if !present.get(at).copied().unwrap_or(false) {
                continue;
            }
            let Some(look) = counts.read() else {
                return false;
            };
            *beside = beside.look(look);
            all &= beside.rests;
        }
        all
    }

    /// Reads how the machine is; only while it is held.
    pub fn read(&mut self) -> std::io::Result<Read> {
        if self.counts.is_empty() {
            self.counts = self
                .fds
                .iter()
                .map(|fd| Counts::open(*fd))
                .collect::<Result<_, _>>()?;
        }
        let Some(asked) = &self.asked else {
            return Err(std::io::Error::other("only a machine that is held is read"));
        };
        let present = self.gate.present();
        let at = Instant::now();
        self.gate.errands.run(&asked.read, || ());
        let all = asked.said()?;
        let first = all.first().copied().unwrap_or_default();
        let there = |at: usize| present.get(at).copied().unwrap_or(false);
        self.read_at = (first.now.wrapping_sub(first.ahead), at);
        Ok(Read {
            now: first.now,
            ahead: first.ahead,
            at,
            armed: all.iter().map(|one| one.armed).collect(),
            asleep: all
                .iter()
                .enumerate()
                .all(|(at, one)| one.sleep.asleep || !there(at)),
            // Timers are compared by the first processor's counter: one that counts otherwise tells another time.
            hidden_timer: all.iter().enumerate().any(|(at, one)| {
                there(at) && (one.sleep.hidden || (one.armed != 0 && one.ahead != first.ahead))
            }),
            sleeps: all.iter().map(|one| one.sleep.asleep).collect(),
        })
    }

    fn clock(&self, set: Option<u64>) -> std::io::Result<u64> {
        let mut data = [0u64; 6];
        if let Some(clock) = set {
            data[0] = clock;
        }
        let request = if set.is_some() {
            KVM_SET_CLOCK
        } else {
            KVM_GET_CLOCK
        };
        ioctl(self.vm.as_raw_fd(), request, data.as_mut_ptr())?;
        Ok(data[0])
    }

    /// Notes how the machine's two clocks go together, before the first shift and after others may have set them.
    fn compare(&mut self) -> std::io::Result<()> {
        let mut best = u64::MAX;
        for _ in 0..5 {
            let [before] = msrs(self.fds[0], [TSC])?;
            let clock = self.clock(None)?;
            let [after] = msrs(self.fds[0], [TSC])?;
            if after.wrapping_sub(before) < best {
                best = after.wrapping_sub(before);
                self.pair = Some((before + best / 2, clock));
            }
        }
        Ok(())
    }

    /// Moves the machine's time by `step` cycles, forth or back, from what was `read`: every processor's counter, KVM's
    /// clock, each armed timer again since it was set against the counter as it was, and the machine's date.
    pub fn shift(&mut self, read: &mut Read, step: i64) -> std::io::Result<()> {
        let Some(asked) = &self.asked else {
            return Err(std::io::Error::other(
                "only a machine that is held is moved",
            ));
        };
        asked.step.store(step, Ordering::Release);
        let ahead = lock(&asked.slots[0]).as_ref().map_or(0, |one| one.ahead);
        let mut helped = Ok(0);
        self.gate.errands.run(&asked.shift, || {
            if let Some(helper) = self.helper {
                helped = offset(helper, Some(ahead.wrapping_add_signed(step)));
            }
        });
        asked.said()?;
        helped?;
        read.now = read.now.wrapping_add_signed(step);
        read.ahead = read.ahead.wrapping_add_signed(step);
        if read.at.elapsed() > Duration::from_millis(1) {
            // Told by the server's clock alone, the time since would be off by some millionths, and KVM's clock with it.
            self.exactly_now(read)?;
        }
        let (counter, clock) = self.pair.unwrap_or((read.now, 0));
        for _ in 0..3 {
            let since = Instant::now();
            let now = read.since(self.khz);
            self.clock(Some(clock + nanos(now.saturating_sub(counter), self.khz)))?;
            // Set again where this thread was kept waiting in between: the two clocks would be apart by that.
            if since.elapsed() < Duration::from_micros(20) {
                break;
            }
        }
        self.moved += step;
        let moved = nanos(self.moved.unsigned_abs(), self.khz) as i64;
        set_ahead(self.started_ahead + if self.moved < 0 { -moved } else { moved });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is said of a processor look by look: whether it rests.
    fn looks(all: &[(u64, u64, bool)]) -> Vec<bool> {
        let mut beside = Beside::default();
        all.iter()
            .map(|look| {
                beside = beside.look(*look);
                beside.rests
            })
            .collect()
    }

    #[test]
    fn a_server_is_crowded_once_somebody_waits_for_a_processor() {
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut queue = Queue::default();
        // A few microseconds now and then are nothing.
        queue.note(0, at(0));
        queue.note(50_000, at(5));
        assert!(!queue.crowded(at(5)));
        // A whole millisecond is something, and counts for a while.
        queue.note(1_050_000, at(10));
        queue.note(1_050_000, at(15));
        assert!(queue.crowded(at(15)) && queue.crowded(at(109)));
        assert!(!queue.crowded(at(110)));
        // A machine that needs all processors by itself never leaves one to spare.
        queue.alone = true;
        assert!(queue.crowded(at(500)));
    }

    #[test]
    fn the_kernel_says_how_long_a_thread_waited() {
        let mut queue = Queue::default();
        queue.begin(usize::MAX);
        assert_eq!(queue.waited().is_some(), queue.waits.is_some());
        assert!(queue.look(), "nobody has so many processors");
        assert_eq!(queue.last.is_some(), queue.waits.is_some());
    }

    #[test]
    fn a_processor_that_halted_rests_until_it_does_anything() {
        // It halts, and that it left the machine for it is counted a moment later.
        let halts = [(10, 3, false), (11, 3, false), (11, 3, false)];
        assert_eq!(looks(&halts), [false, false, true]);
        // It leaves the machine once more, for something else: it works.
        let works = [&halts[..], &[(12, 3, false), (12, 3, false)]].concat();
        assert_eq!(looks(&works)[3..], [false, false]);
        // Its thread sleeps, and then does not although nothing was counted: it is on its way back.
        let wakes = [&halts[..], &[(11, 3, true), (11, 3, false), (11, 3, false)]].concat();
        assert_eq!(looks(&wakes)[3..], [true, false, false]);
        // It went on and halted again between two looks.
        let again = [&halts[..], &[(13, 4, false), (13, 4, false)]].concat();
        assert_eq!(looks(&again)[3..], [false, true]);
    }

    #[test]
    fn a_processor_that_never_halted_works_however_quiet_it_is() {
        assert_eq!(looks(&[(0, 0, false); 5]), [false; 5]);
        assert_eq!(looks(&[(7, 0, false); 3]), [false; 3]);
    }

    #[test]
    fn an_errand_is_done_once_for_each_processor_whoever_attends() {
        const PROCESSORS: usize = 3;
        for attending in 0..=PROCESSORS {
            let errands = Arc::new(Errands::new(PROCESSORS));
            let held = Arc::new(AtomicBool::new(true));
            let threads: Vec<_> = (0..attending)
                .map(|id| {
                    let (errands, held) = (errands.clone(), held.clone());
                    std::thread::spawn(move || {
                        while held.load(Ordering::Acquire) {
                            errands.attend(id, &held);
                        }
                    })
                })
                .collect();
            let done: Arc<[AtomicUsize; PROCESSORS]> = Arc::default();
            let counts = done.clone();
            let what: Errand = Arc::new(move |id: usize| {
                counts[id].fetch_add(1, Ordering::Relaxed);
            });
            for number in 1..=3000 {
                let mut meanwhile = 0;
                errands.run(&what, || meanwhile += 1);
                assert_eq!(meanwhile, 1);
                for one in done.iter() {
                    assert_eq!(one.load(Ordering::Relaxed), number, "{attending} attend");
                }
            }
            held.store(false, Ordering::Release);
            for thread in threads {
                thread.join().expect("it only attends");
            }
        }
    }

    #[test]
    fn a_machine_s_time_is_told_by_the_server_s_counter() {
        let read = Read {
            now: 5000,
            at: Instant::now(),
            ahead: 1000_u64.wrapping_neg(),
            armed: Vec::new(),
            asleep: true,
            hidden_timer: false,
            sleeps: Vec::new(),
        };
        assert_eq!(read.server(5000), 6000, "its counter is behind");
        let since = read.since(2_000_000);
        assert!((5000..5000 + 2_000_000_000).contains(&since), "{since}");
    }
}
