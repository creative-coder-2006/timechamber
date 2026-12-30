#!/usr/bin/env python3
"""Plants one fault at a time into the monitor, has real machines live with it, and says whether the tests notice.

  prove/faults.py prove BUILD [PART/OF]                  each fault in turn, or every so many: builds it and has machines
                                                         live with it. BUILD is build/, as tools/build.sh leaves it
  prove/faults.py build SOURCE TARGET FOLDER [NAME...]   only builds a monitor with each fault: FOLDER/NAME
  prove/faults.py list                                   the faults, and which test has to notice each
  prove/faults.py plan                                   the same, for a program to read

virtax's source is put back as it was after each build. The monitor that people get has none of this in it: each fault is a
line of the source that is changed for one build. A line that is no longer there ends this with an error, so that the list
cannot fall behind the source.
"""
import dataclasses, os, pathlib, subprocess, sys, time

HERE = pathlib.Path(__file__).resolve().parent
VM = 'worker/vmm/src/vm/'


@dataclasses.dataclass
class Fault:
    name: str
    words: str          # what goes wrong, for people
    file: str
    old: str
    new: str
    test: str           # which test has to notice it: what it is called with
    noticed: bool = True
    also: tuple = ()    # one more change, that makes what goes wrong likelier: file, old, new
    amd: bool = False   # on Intel's processors KVM does by itself what is left out here: nothing goes wrong there


ONE, FAR, FARTHER, SAFE = '--machines 1 --processors 2', '--machines 1 --processors 2 --far 150', '--machines 1 --processors 2 --far 900', 'safe'
# From so far away the next part of an answer comes after 0.9 s, and prove.py's patience allows it a second. Here it is less.
SOONER = ('talk.rs', 'const PARTS: u32 = 4;', 'const PARTS: u32 = 6;')
TWO, SLOW = '--machines 2 --processors 1', '--machines 2 --processors 1 --slow-net 50'
BAD = '--machines 1 --processors 2 --bad 3 --twice 40'
# Between a disk's answer and the interrupt that tells of it lie a few microseconds. Here it is half a millisecond.
LATE = ('virtio/vhost_user.rs', '                link.frontend.set_vring_call(index, event)?;\n', '''                let late = vmm_sys_util::eventfd::EventFd::new(0)?;
                let (heard, event) = (late.try_clone()?, event.try_clone()?);
                std::thread::spawn(move || {
                    while heard.read().is_ok() {
                        std::thread::sleep(std::time::Duration::from_micros(500));
                        let _ = event.write(1);
                    }
                });
                link.frontend.set_vring_call(index, &late)?;
''')
# Here a disk hears of a request only after as long, during which it owes the machine something.
SLOW_DISK = ('virtio/vhost_user.rs', '            link.frontend.set_vring_kick(index, &active.kick)?;\n', '''            let late = vmm_sys_util::eventfd::EventFd::new(0)?;
            let (kick, tells) = (active.kick.try_clone()?, late.try_clone()?);
            std::thread::spawn(move || {
                // Whoever reads this one does not wait at it.
                loop {
                    std::thread::sleep(std::time::Duration::from_micros(500));
                    if kick.read().is_ok() {
                        let _ = tells.write(1);
                    }
                }
            });
            link.frontend.set_vring_kick(index, &late)?;
''')
# The same for what the server says to a machine over the line that it runs commands by, such as that it is still there.
SLOW_ANSWERS = ('virtio/vsock/mod.rs', '        self.with(|connections, key| connections.poll_write(key, context, data))\n', '''        std::thread::sleep(Duration::from_millis(60));
        self.with(|connections, key| connections.poll_write(key, context, data))
''')

FAULTS = [
    Fault('one-counter-stays', "one processor's counter is not moved with the others", 'clocks.rs',
          'one.shift(fds[id], step.load(Ordering::Acquire))', 'one.shift(fds[id], if id == 1 { 0 } else { step.load(Ordering::Acquire) })', ONE),
    Fault('kvm-clock-stays', "KVM's own clock is not moved", 'clocks.rs',
          'self.clock(Some(clock + nanos(now.saturating_sub(counter), self.khz)))?;', 'let _ = (now, clock, counter);', ONE),
    Fault('kvm-clock-overshoots', "KVM's own clock is moved a hundredth too far", 'clocks.rs',
          'self.clock(Some(clock + nanos(now.saturating_sub(counter), self.khz)))?;', 'self.clock(Some(clock + nanos(now.saturating_sub(counter) / 100 * 101, self.khz)))?;', ONE),
    Fault('timers-not-set-again', 'timers go off when they would have without the leap', 'clocks.rs',
          'set_msr(fd, TSC_DEADLINE, self.armed)?;', 'let _ = set_msr;', ONE, amd=True),
    Fault('first-timer-passed', 'the machine is taken to its last timer instead of its first', 'leap.rs',
          '            .min()\n', '            .max()\n', ONE),
    Fault('interrupts-ignored', 'an interrupt on its way to a sleeping processor is not looked at', 'clocks.rs',
          'asleep: !(requested && takes_interrupts),', 'asleep: requested || !requested || takes_interrupts,', ONE),
    Fault('work-is-rest', 'a processor that works is taken for one that sleeps', 'clocks.rs',
          '        _ => return Ok(Sleep::default()),\n', '        _ => {\n            return Ok(Sleep {\n                asleep: true,\n                hidden: false,\n            });\n        }\n', ONE),
    Fault('disk-ignored', 'a disk that still works for the machine is not waited for', 'virtio/mod.rs',
          'any |= !room && laid != back;', 'any |= !room && laid != back && self.label.kind != saved::Kind::Block;', ONE, also=SLOW_DISK),
    # virtax's helper never runs. That KVM keeps the machine's clock less well without this shows in no test so far.
    Fault('helper-forgotten', "virtax's helper processor is not moved with the machine's own", 'clocks.rs',
          'if let Some(helper) = self.helper {', 'if let Some(helper) = self.helper.filter(|_| false) {', ONE, noticed=False),
    Fault('held-time-counts', "time goes on for a machine whose time stands still", 'chamber.rs',
          'self.leader.moves(time.wrapping_sub(now).cast_signed());', 'let _ = (time, now);', ONE),
    Fault('held-time-counts-back', 'time that stood still is taken off twice', 'chamber.rs',
          'self.leader.moves(time.wrapping_sub(now).cast_signed());', 'self.leader.moves(time.wrapping_sub(now).cast_signed() * 2 - self.leader.moved());', ONE),
    Fault('end-ignored', 'the machine lives longer than it was given', 'group.rs',
          'let first = timers.fold(end, u64::min);', 'let first = timers.fold(end.max(u64::MAX), u64::min);', ONE),
    Fault('network-ignored', 'nobody listens to what the machine waits for from outside', 'wire.rs',
          'self.talks.waits(Instant::now(), patience, whole)', 'self.talks.waits(Instant::now(), patience, whole) && false', ONE),
    Fault('datagrams-ignored', 'only connections are listened to, not datagrams', 'talk.rs',
          'TCP | UDP => {', 'TCP => {', ONE),
    Fault('pings-ignored', 'a ping is no question', 'talk.rs',
          'ICMP => (kind == IPV4', 'ICMP => (kind == IPV6', FAR),
    Fault('distance-ignored', 'the next part of an answer is expected as soon from far away as from near by', 'talk.rs',
          'let part = MORE.min(patience / PARTS) + 2 * self.way.unwrap_or_default();', 'let part = MORE.min(patience / PARTS);', FARTHER, also=SOONER),
    Fault('parts-expected-sooner', 'the next part of an answer is expected a third sooner', *SOONER, FARTHER, noticed=False),
    Fault('hanging-up-ends-it', 'whoever hangs up its own end is taken to wait for nothing', 'talk.rs',
          'self.over = self.we.ended && self.asked.is_none() && (hangs_up || !self.they.under_way());', 'self.over = self.we.ended || (hangs_up && self.asked.is_none());', FAR),
    Fault('callers-forgotten', 'what the machine sends to a caller is not followed until it has come', 'talk.rs',
          '&& (self.we.under_way() || self.they.under_way()', '&& (self.they.under_way()', FAR),
    Fault('init-forgotten', 'a machine that asks whether its caller is still there is not given the time for the answer', 'virtio/vsock/connections.rs',
          '|| self.pings.open(Instant::now()))', '|| (self.pings.open(Instant::now()) && false))', SAFE, also=SLOW_ANSWERS),
    Fault('tickets-are-answers', 'the tickets that a server hands out over HTTPS are taken for its answer', 'sealed.rs',
          'Self::Tls(tls) => tls.counts(piece),', 'Self::Tls(tls) => tls.counts(piece).max(Counts::Fully),', FAR),
    Fault('late-is-an-answer', 'whatever a server says a tenth of a second after a question is taken for its answer', 'talk.rs',
          'counts = self.sealed.counts(&piece, connection, web, now);\n', '''counts = self.sealed.counts(&piece, connection, web, now);
            if !said.ours && self.asked.is_some_and(|asked| now.saturating_duration_since(asked) > Duration::from_millis(100)) {
                counts = Counts::Fully;
            }
''', ONE),
    Fault('said-again-is-an-answer', 'what a server only says once more is taken for the answer to what was asked since', 'talk.rs',
          '|| self.they.under_way()\n            || self.they.to.is_none_or(', '|| true\n            || self.they.to.is_none_or(', BAD),
    Fault('second-part-ignored', 'an answer counts as whole when its first part has come', 'talk.rs',
          'const MORE: Duration = Duration::from_secs(2);', 'const MORE: Duration = Duration::from_secs(0);', ONE),
    Fault('caller-not-missed', 'nobody notices that whoever controls the time is gone', 'chamber.rs',
          'if called(from) {', 'if called(from) && false {', ONE),
    Fault('left-standing', 'a machine that virtax paused in the middle of a skip is not let go afterwards', 'chamber.rs',
          '        self.clocks.leave();\n', '', SAFE),
    Fault('long-spans-run-over', 'numbers are too small for spans of hours', 'leap.rs',
          'u64::try_from(u128::from(cycles) * 1_000_000 / u128::from(khz.max(1))).unwrap_or(u64::MAX)', 'cycles.wrapping_mul(1_000_000) / khz.max(1)', '--machines 1 --processors 2 --long'),
    Fault('date-falls-back', "virtax's own pause sets the date back to the server's", 'comeback.rs',
          '.saturating_add_signed(super::clocks::ahead())', '.saturating_add_signed(0)', SAFE),
    Fault('date-not-saved', 'a saved machine forgets how far ahead its date is', 'arch/x86_64/legacy.rs',
          '    pub fn setting(&self) -> i64 {\n        ahead()\n', '    pub fn setting(&self) -> i64 {\n        0\n', SAFE),
    Fault('one-machine-stays', 'one machine of a group is not moved with the others', 'chamber.rs',
          'if step != 0 {', 'if step != 0 && !self.lines.is_empty() {', TWO),
    Fault('others-timers-ignored', "only the first machine's timers are looked at", 'group.rs',
          'let timers = self.how.iter().flatten().filter_map(|how| how.until);', 'let timers = self.how.iter().take(1).flatten().filter_map(|how| how.until);', TWO),
    Fault('frames-under-way-ignored', 'time is skipped while something is under way between two machines', 'group.rs',
          'self.quiet() && sent.wrapping_sub(got) != self.lost', 'self.quiet() && sent.wrapping_sub(got) != self.lost && false', SLOW),
    Fault('hand-over-ignored', 'a frame that came is not waited for until the machine has it', 'wire.rs',
          '        let Some(came) = self.came else {\n            return true;\n        };\n', '        let Some(came) = self.came.filter(|_| false) else {\n            return true;\n        };\n', TWO),
    Fault('answers-lie-unseen', "a disk's answer that the machine has not noticed yet is not waited for", 'chamber.rs',
          'owes || (!self.unseen.0.is_empty() && self.unseen.1.elapsed() < UNCARED)', 'owes', ONE, also=LATE),
    # No faults: only what makes others likelier. The machines have to live with these as if they were not there.
    Fault('disk-hears-late', 'a disk hears of what the machine wants of it up to half a millisecond later', *SLOW_DISK, ONE, noticed=False),
    Fault('server-answers-late', 'the server is slow to answer whatever a machine asks it', *SLOW_ANSWERS, SAFE, noticed=False),
    Fault('disk-says-so-late', 'a disk tells the machine of its answers half a millisecond after it gave them', *LATE, ONE, noticed=False),
]


def planted(source, fault):
    """Changes the source, and gives back each file and what it was."""
    were = []
    for file, old, new in [(fault.file, fault.old, fault.new), *([fault.also] if fault.also else [])]:
        path = pathlib.Path(source, VM, file)
        was = path.read_text()
        if was.count(old) != 1:
            sys.exit(f'{fault.name}: {file} has the line {was.count(old)} times')
        path.write_text(was.replace(old, new))
        were.append((path, was))
    return were


def build(source, target, folder, names, quiet=False):
    pathlib.Path(folder).mkdir(parents=True, exist_ok=True)
    environment = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_PROFILE_RELEASE_LTO='off', CARGO_PROFILE_RELEASE_CODEGEN_UNITS='16')
    for fault in FAULTS:
        if names and fault.name not in names:
            continue
        were = planted(source, fault)
        try:
            done = subprocess.run(['cargo', 'build', '--release', '--locked', '--package', 'virtax-vmm'], cwd=source, env=environment, capture_output=True, text=True)
            if done.returncode:
                sys.exit(f'{fault.name} does not build: {done.stderr[-1500:]}')
            subprocess.run(['install', '-m', '755', f'{target}/release/virtax-vmm', f'{folder}/{fault.name}'], check=True)
            if not quiet:
                print(f'{fault.name}: {fault.words}', flush=True)
        finally:
            # Two changes may be in one file: the last one is taken back first.
            for path, was in reversed(were):
                path.write_text(was)


def prove(folder, part):
    """Has machines live with each fault. Gives how many were not noticed though they had to be, or the other way round."""
    folder, (number, of), missed = pathlib.Path(folder).resolve(), map(int, part.split('/')), 0
    version = (folder / 'VERSION').read_text().strip()
    processor = next(line.split(':')[1].strip() for line in open('/proc/cpuinfo') if line.startswith('model name'))
    print(f'on {processor}:', flush=True)
    os.environ.update(PATH=f'{folder}/kit/zig:{os.environ["PATH"]}', VIRTAX_RELEASE=version)
    for fault in FAULTS[number::of]:
        build(folder / f'virtax-{version}', folder / 'target', folder / 'faulty', [fault.name], quiet=True)
        with_it = ['--fault', str(folder / 'faulty' / fault.name)]
        # Most faults show in the first rounds, and some only in one round of eight. What does no harm is given fewer.
        rounds = '60' if fault.noticed else '20'
        test = [HERE / 'safe.py', *with_it] if fault.test == SAFE else [HERE / 'prove.py', '--rounds', rounds, '--seed', '500', *with_it, *fault.test.split()]
        since = time.monotonic()
        ran = subprocess.run([str(word) for word in test], capture_output=True, text=True)
        noticed = ran.returncode == 0
        matters = not fault.amd or 'AMD' in processor
        missed += matters and noticed != fault.noticed
        said = (ran.stdout + ran.stderr).strip().splitlines() or ['nothing']
        what = 'noticed' if noticed else 'NOT NOTICED' if fault.noticed and matters else 'no harm'
        print(f'{what:12} {fault.name}: {fault.words}: {said[0][:260]} ({time.monotonic() - since:.0f} s)', flush=True)
    return missed


if __name__ == '__main__':
    if sys.argv[1:2] == ['prove'] and len(sys.argv) in (3, 4):
        sys.exit(prove(sys.argv[2], sys.argv[3] if sys.argv[3:] else '0/1') > 0)
    elif sys.argv[1:2] == ['build'] and len(sys.argv) > 4:
        build(*sys.argv[2:5], sys.argv[5:])
    elif sys.argv[1:] == ['plan']:
        for fault in FAULTS:
            print(fault.name, fault.test)
    elif sys.argv[1:] == ['list']:
        for fault in FAULTS:
            print(f'{fault.name:26} {fault.words}  [{fault.test}]' + ('' if fault.noticed else '  (does no harm)'))
    else:
        sys.exit(__doc__)
