//! Time control for one machine: lets it live an exact span of its own time, taking it straight to its next timer
//! whenever it only waits, and holds it still in between with its clocks stopped. Spoken to over a socket beside the
//! vmm's own. leap.rs says when time may be skipped, wire.rs what the machine waits for from outside.

use std::io::{BufRead, BufReader, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use kvm_ioctls::VmFd;

use super::bus::lock;
use super::leap::{Seen, cycles, nanos};
use super::pci;
use super::vcpu::{Gate, Processors, Vcpu, kick_thread};
use super::wire::{self, Wire};

/// Where this vmm's time control listens: set once, from the path of its orders' socket.
pub static AT: OnceLock<PathBuf> = OnceLock::new();

const TSC: u32 = 0x10;
const TSC_DEADLINE: u32 = 0x6e0;
const HALTED: u32 = 3;
/// How long the processors must have used no time before they are taken for asleep.
const LOOK: Duration = Duration::from_micros(25);

// KVM's requests, from linux/kvm.h; each is given the structure that it takes below.
const KVM_ENABLE_CAP: libc::c_ulong = 0x4068_aea3;
const KVM_CAP_HALT_POLL: u32 = 182;
const KVM_SET_CLOCK: libc::c_ulong = 0x4030_ae7b;
const KVM_GET_CLOCK: libc::c_ulong = 0x8030_ae7c;
const KVM_GET_MSRS: libc::c_ulong = 0xc008_ae88;
const KVM_SET_MSRS: libc::c_ulong = 0x4008_ae89;
const KVM_GET_MP_STATE: libc::c_ulong = 0x8004_ae98;
const KVM_GET_LAPIC: libc::c_ulong = 0x8400_ae8e;
const KVM_SET_DEVICE_ATTR: libc::c_ulong = 0x4018_aee1;
const KVM_GET_DEVICE_ATTR: libc::c_ulong = 0x4018_aee2;

/// One model-specific register, as KVM reads and sets them.
#[repr(C)]
#[derive(Default)]
struct Msrs {
    count: u32,
    pad: u32,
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

fn ioctl<T>(fd: RawFd, request: libc::c_ulong, argument: *mut T) -> std::io::Result<()> {
    // SAFETY: each caller names the request with the structure KVM takes for it, alive over the call.
    match unsafe { libc::ioctl(fd, request as _, argument) } {
        ..0 => Err(std::io::Error::last_os_error()),
        _ => Ok(()),
    }
}

fn msr(vcpu: RawFd, index: u32) -> std::io::Result<u64> {
    let mut one = Msrs {
        count: 1,
        index,
        ..Default::default()
    };
    ioctl(vcpu, KVM_GET_MSRS, &raw mut one)?;
    Ok(one.data)
}

fn set_msr(vcpu: RawFd, index: u32, data: u64) -> std::io::Result<()> {
    let mut one = Msrs {
        count: 1,
        index,
        data,
        ..Default::default()
    };
    ioctl(vcpu, KVM_SET_MSRS, &raw mut one)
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

fn halted(vcpu: RawFd) -> std::io::Result<bool> {
    let mut state = 0u32;
    ioctl(vcpu, KVM_GET_MP_STATE, &raw mut state)?;
    if state != HALTED {
        return Ok(false);
    }
    // An interrupt that came and was not taken yet, in the APIC's request register: the processor is about to wake.
    let mut page = [0u32; 256];
    ioctl(vcpu, KVM_GET_LAPIC, page.as_mut_ptr())?;
    Ok((0..8).all(|word| page[(0x200 + word * 0x10) / 4] == 0))
}

/// The machine's time at an instant its processors were held.
#[derive(Clone)]
struct Times {
    tsc: u64,
    clock: u64,
    armed: Vec<u64>,
}

#[derive(Default)]
struct Lived {
    nanos: u64,
    leaps: u64,
    waited: Duration,
}

struct Control {
    gate: Arc<Gate>,
    threads: Vec<libc::pthread_t>,
    vcpus: Vec<Vcpu>,
    /// From virtax 0.1.26 on: the processor that puts the machine's memory back in sight. The machine is never told of
    /// it, but KVM keeps the machine's clock well only while all its processors count alike, this one too.
    helper: Option<RawFd>,
    vm: Arc<VmFd>,
    root: Arc<Mutex<pci::Root>>,
    khz: u64,
    held: Option<Times>,
    /// What the machine waits for from outside, listened to since the first span it was let live.
    wire: Option<Wire>,
    over: Arc<AtomicBool>,
}

// SAFETY: a pthread_t only names a processor's thread, and the control is dropped before those are joined.
unsafe impl Send for Control {}

impl Control {
    /// How much processor time each processor's thread has used.
    fn used(&self) -> Vec<u64> {
        self.threads
            .iter()
            .map(|thread| {
                let mut clock = 0;
                let mut time = libc::timespec {
                    tv_sec: 0,
                    tv_nsec: 0,
                };
                // SAFETY: the thread is not joined as long as the control lives, and both pointers are to locals.
                unsafe {
                    if libc::pthread_getcpuclockid(*thread, &raw mut clock) == 0 {
                        libc::clock_gettime(clock, &raw mut time);
                    }
                }
                time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
            })
            .collect()
    }

    /// Holds every processor, and comes back once all are. Not for a machine that is being stopped: its processors
    /// come no more.
    fn still(&self) -> std::io::Result<()> {
        self.gate.set_held(true);
        loop {
            for thread in &self.threads {
                kick_thread(*thread);
            }
            match self.gate.held(self.threads.len(), Duration::from_millis(2)) {
                Some(true) => return Ok(()),
                Some(false) if !self.over.load(Ordering::Relaxed) => {}
                _ => {
                    self.gate.set_held(false);
                    return Err(std::io::Error::other("the machine is being stopped"));
                }
            }
        }
    }

    fn descriptors(&self) -> Vec<RawFd> {
        self.vcpus
            .iter()
            .map(|vcpu| lock(vcpu).as_raw_fd())
            .collect()
    }

    fn clock(&self, set: Option<u64>) -> std::io::Result<u64> {
        let mut data = [0u64; 6];
        if let Some(clock) = set {
            data[0] = clock;
        }
        ioctl(
            self.vm.as_raw_fd(),
            if set.is_some() {
                KVM_SET_CLOCK
            } else {
                KVM_GET_CLOCK
            },
            data.as_mut_ptr(),
        )?;
        Ok(data[0])
    }

    fn times(&self) -> std::io::Result<Times> {
        let vcpus = self.descriptors();
        Ok(Times {
            tsc: msr(vcpus[0], TSC)?,
            clock: self.clock(None)?,
            armed: vcpus
                .iter()
                .map(|vcpu| msr(*vcpu, TSC_DEADLINE))
                .collect::<Result<_, _>>()?,
        })
    }

    /// Makes the machine's time what `times` says: every processor's counter by one step, then KVM's clock, then
    /// each armed timer again, since it was set against the counter as it was.
    fn set(&self, times: &Times) -> std::io::Result<()> {
        let vcpus = self.descriptors();
        let step = times.tsc.wrapping_sub(msr(vcpus[0], TSC)?);
        for vcpu in vcpus.iter().chain(&self.helper) {
            offset(*vcpu, Some(offset(*vcpu, None)?.wrapping_add(step)))?;
        }
        self.clock(Some(times.clock))?;
        for (vcpu, armed) in vcpus.iter().zip(&times.armed) {
            if *armed != 0 {
                set_msr(*vcpu, TSC_DEADLINE, *armed)?;
            }
        }
        Ok(())
    }

    fn hold(&mut self) -> std::io::Result<()> {
        if self.held.is_none() {
            self.still()?;
            self.held = Some(self.times().inspect_err(|_| self.gate.set_held(false))?);
        }
        Ok(())
    }

    /// Lets the machine go on by itself, from the time it was held at. It goes on even if its clocks cannot be set.
    fn free(&mut self) -> std::io::Result<()> {
        let Some(times) = self.held.take() else {
            return Ok(());
        };
        let set = self.set(&times);
        self.gate.set_held(false);
        set
    }

    /// Whether every processor sleeps with no interrupt on its way to it.
    fn asleep(&self) -> std::io::Result<bool> {
        let present = self.gate.present();
        for (at, vcpu) in self.descriptors().into_iter().enumerate() {
            if present.get(at).copied().unwrap_or(false) && !halted(vcpu)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Lets the machine live `span` nanoseconds of its own time and holds it again. With `skip` it goes straight on to
    /// its next timer whenever it only waits, and with `listen` not while an answer from outside is on its way.
    fn live(&mut self, span: u64, skip: bool, listen: bool) -> std::io::Result<Lived> {
        self.hold()?;
        let mut wire = self.wire.take().unwrap_or_else(Wire::open);
        wire.join();
        let lived = self.live_with(&mut wire, span, skip, listen);
        self.wire = Some(wire);
        if lived.is_err() {
            // Whatever went wrong, the machine is not left standing.
            self.gate.set_held(false);
        }
        lived
    }

    fn live_with(
        &mut self,
        wire: &mut Wire,
        span: u64,
        skip: bool,
        listen: bool,
    ) -> std::io::Result<Lived> {
        let mut now = self.held.take().expect("held by live()");
        let from = now.tsc;
        let end = from.saturating_add(cycles(span, self.khz));
        let mut leaps = 0;
        // How long nothing kept the machine but an answer from outside.
        let mut waited = Duration::ZERO;
        while now.tsc < end {
            self.set(&now)?;
            let left = Duration::from_nanos(nanos(end - now.tsc, self.khz));
            let since = Instant::now();
            self.gate.set_held(false);
            let mut before = self.used();
            loop {
                let elapsed = since.elapsed();
                if elapsed >= left || self.over.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(LOOK.min(left.saturating_sub(elapsed)));
                if skip {
                    let after = self.used();
                    if after == before {
                        if !(listen && wire.waits()) {
                            break;
                        }
                        waited += LOOK;
                    }
                    before = after;
                }
            }
            self.still()?;
            now = self.times()?;
            if skip {
                let seen = Seen {
                    now: now.tsc,
                    end,
                    armed: &now.armed,
                    asleep: self.asleep()?,
                    disk_owes: lock(&self.root).in_flight(),
                    outside_owes: listen && wire.waits(),
                };
                if let Some(to) = seen.leap() {
                    now.clock += nanos(to - now.tsc, self.khz);
                    now.tsc = to;
                    leaps += 1;
                }
            }
        }
        let lived = Lived {
            nanos: nanos(now.tsc - from, self.khz),
            leaps,
            waited,
        };
        self.held = Some(now);
        Ok(lived)
    }

    fn answer(&mut self, order: &str, to: &mut UnixStream) -> std::io::Result<()> {
        let mut words = order.split_whitespace();
        let word = words.next().unwrap_or("");
        let number = words.next().and_then(|word| word.parse::<u64>().ok());
        let since = Instant::now();
        match (word, number) {
            ("here", _) => writeln!(to, "ok"),
            ("hold", _) => self.hold().and_then(|()| writeln!(to, "ok")),
            ("free", _) => self.free().and_then(|()| writeln!(to, "ok")),
            // `real` skips nothing. `deaf` does not listen to the network: only for the tests, which must notice it.
            ("live" | "real" | "deaf", Some(span)) => self
                .live(span, word != "real", word != "deaf")
                .and_then(|lived| {
                    writeln!(
                        to,
                        "ok {} {} {} {}",
                        lived.nanos,
                        since.elapsed().as_nanos(),
                        lived.leaps,
                        lived.waited.as_nanos()
                    )
                }),
            ("patience", Some(span)) => {
                wire::patience(span, words.next() == Some("whole"));
                writeln!(to, "ok")
            }
            _ => writeln!(to, "failed no such order"),
        }
        .or_else(|error| writeln!(to, "failed {error}"))
    }

    /// Serves one caller until it leaves. Then the machine goes on by itself, in ordinary time.
    fn serve(&mut self, mut to: UnixStream) -> std::io::Result<()> {
        to.set_nonblocking(false)?;
        to.set_read_timeout(Some(Duration::from_millis(100)))?;
        let mut read = BufReader::new(to.try_clone()?);
        let mut order = String::new();
        while !self.over.load(Ordering::Relaxed) {
            match read.read_line(&mut order) {
                Ok(0) => break,
                Ok(_) => {
                    self.answer(order.trim(), &mut to)?;
                    order.clear();
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

/// The time control of a running machine; dropping it lets go of the machine.
pub struct Chamber {
    at: PathBuf,
    /// The names it can be found by.
    links: Vec<PathBuf>,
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
        // KVM looks on for a while before it lets a sleeping processor's thread sleep: that wait would be real time
        // spent on every leap. The longest such wait is set to none, for this machine alone.
        let mut no_poll = [0u32; 26];
        no_poll[0] = KVM_CAP_HALT_POLL;
        let _ = ioctl(vm.as_raw_fd(), KVM_ENABLE_CAP, no_poll.as_mut_ptr());
        let over = Arc::new(AtomicBool::new(false));
        let mut control = Control {
            gate: processors.gate(),
            threads: processors.threads(),
            vcpus: processors.vcpus().to_vec(),
            helper,
            vm: vm.clone(),
            root: root.clone(),
            khz,
            held: None,
            wire: None,
            over: over.clone(),
        };
        let ended = over.clone();
        let thread = std::thread::Builder::new()
            .name("virtax-chamber".into())
            .spawn(move || {
                // SAFETY: takes no pointer; short sleeps are then as short as asked.
                unsafe { libc::prctl(libc::PR_SET_TIMERSLACK, 1u64) };
                while !ended.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((to, _)) => {
                            if let Err(error) = control.serve(to) {
                                tracing::debug!(%error, "whoever controlled the machine's time is gone");
                            }
                            if let Err(error) = control.free() {
                                tracing::warn!(%error, "the machine goes on, but its clocks could not be set");
                            }
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(5)),
                    }
                }
            })
            .ok()?;
        let links = link(&at, names);
        Some(Self {
            at,
            links,
            over,
            thread: Some(thread),
        })
    }
}

impl Drop for Chamber {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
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
