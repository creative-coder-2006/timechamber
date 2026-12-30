#!/usr/bin/env python3
"""Tries to catch Timechamber skipping something that it must not. Starts virtax machines, lets them live random trips
(trip.py) with their waits skipped, and judges each one (judge.py). Ends with 0 only if every round was right.

  prove/prove.py [--rounds 30] [--processors 2] [--machines 3] [--seed 1] [--keep FOLDER]
  ... --machines 3          so many machines share one time, and ask each other as well
  ... --outside HOST:PORT   where outside.py runs on another server, with a certificate. Else one more machine plays the
                            world outside, whose time nobody touches
  ... --long      every trip has a nap of hours in it, not only one in ten of a machine by itself
  ... --slow-net 5          what goes to a machine takes so many milliseconds longer
  ... --far 150             the world outside is so many milliseconds away, there and back
  ... --bad 1               of a hundred packets to or from the world outside so many are lost and as many come twice, and
                            some come out of order. With --twice 40 so many come twice
  ... --system    the machines boot a whole Debian through firmware, as a computer of its own does, instead of running a
                  command from the files of an image
  ... --fault F   the machines run on the monitor F, which has a fault in it (faults.py): ends with 0 as soon as anything
                  is wrong
  ... --normal    without Timechamber, to see that the test itself is fair
"""
import argparse, atexit, base64, contextlib, fcntl, itertools, json, os, pathlib, random, shutil, signal, socket, struct, subprocess, sys, tempfile, time

HERE = pathlib.Path(__file__).resolve().parent
IMAGES = 'public.ecr.aws/docker/library/'
IMAGE = IMAGES + 'python:3.12-alpine'
SYSTEM = 'https://cloud.debian.org/images/cloud/trixie/20261217-2695/debian-13-nocloud-amd64-20261217-2695.raw'
sys.path[:0] = [str(HERE), str(HERE.parent)]
import judge
import timechamber

# Where a machine answers the others of its group, and where the world outside answers.
FELLOW, WORLD = 7200, 7100
# No span that a machine is let live takes so many seconds more here than at the least pace that judge.py allows, unless
# its waits are not skipped.
LONGEST = 100


class Broken(Exception):
    """Something does not work any more that has to."""


class Enough(Exception):
    """Whoever started this wants it to end, and to say how it went so far."""


def enough(*_):
    raise Enough


def vx(*words, patience=60):
    try:
        done = subprocess.run(['vx', *words], capture_output=True, text=True, timeout=patience)
    except subprocess.TimeoutExpired:
        raise Broken(f'vx {" ".join(words[:3])} does not come back') from None
    if done.returncode:
        raise Broken(f'vx {" ".join(words[:3])}: {done.stderr.strip()[-600:]}')
    return done.stdout


# After some 19,000 commands in a machine virtax's line to it breaks, without Timechamber as well (lost.py), and whatever is
# under way then fails with these words. The next one gets a new line.
LOST, lost = 'or init in the machine, does not answer', []
# Nothing of virtax's runs in a machine that boots a whole system. Commands go to it through another machine: by its id, which
# one that is, and its own address.
through = {}


def inside(machine, script):
    """What a command in a machine says. One that virtax lost on the way is given once more."""
    order = 'machine', 'exec', machine, '--', 'sh', '-c', script
    if machine in through:
        other, at = through[machine]
        order = 'machine', 'exec', other, '--', 'python3', '/do.py', at, script
    try:
        return vx(*order).strip()
    except Broken as error:
        if LOST not in str(error):
            raise
        lost.append(script)
        return vx(*order).strip()


def begin(machine, script):
    """Has something go on in a machine by itself: once, even if the order for it is given twice."""
    mark = f'/tmp/began-{time.monotonic_ns()}'
    inside(machine, f'[ -e {mark} ] || {{ : > {mark}; nohup {script} & }}')


def fetch(what, name):
    """A disk with an image on it. Now and then a registry sends a server nothing: then another one that has the same is asked."""
    others = [other + what.removeprefix(IMAGES) for other in ('mirror.gcr.io/library/', 'docker.io/library/')] if what.startswith(IMAGES) else [what]
    for source in (what, *others, what):
        disk = json.loads(vx('disk', 'from-image', source, '--name', name, '--json'))['id']
        try:
            vx('disk', 'wait', disk, patience=180)
            return disk
        except Broken as error:
            problem = error
            subprocess.run(['vx', 'disk', 'remove', disk], capture_output=True)
    raise problem


images = {}


def image(name):
    """A disk with the image, fetched once however many machines there will be."""
    if IMAGE not in images:
        images[IMAGE] = fetch(IMAGE, f'{name}-image')
        atexit.register(subprocess.run, ['vx', 'disk', 'remove', images[IMAGE]], capture_output=True)
    return images[IMAGE]


def machine(name, processors, network, *programs, more=()):
    """A new machine with Python and these programs, that does nothing yet."""
    disk = copied(image(name), name)
    made = json.loads(vx('machine', 'create', disk, '--name', name, '--cpus', str(processors), '--memory', '512M', *more, '--net', f'eth0={network}', '--wait', '--json', '--', 'sleep', '1000000000'))
    bring(made, *programs)
    return made


# What a system needs that does what do.py is told: that, and nobody at its serial port to answer questions when it starts for
# the first time, nor anybody who sets its clock by the internet's.
READY = '''set -e
for _ in $(seq 100); do [ -e /dev/vdb1 ] && break; sleep .1; done
mkdir -p /mnt; mount /dev/vdb1 /mnt; cp /do.py /mnt/do.py; cd /mnt/etc/systemd/system
printf '[Unit]\\nAfter=network-online.target\\nWants=network-online.target\\n[Service]\\nExecStart=/usr/bin/python3 /do.py\\nKillMode=process\\nRestart=always\\n' > do.service
ln -sf ../do.service multi-user.target.wants/do.service
ln -sf /dev/null systemd-firstboot.service; ln -sf /dev/null systemd-timesyncd.service
cd /; umount /mnt; sync'''


def system(name, other):
    """A disk with a whole Debian on it, fetched once, and made ready in another machine."""
    if SYSTEM not in images:
        disk = json.loads(vx('disk', 'from-url', SYSTEM, '--name', f'{name}-system', '--json'))['id']
        atexit.register(subprocess.run, ['vx', 'disk', 'remove', disk], capture_output=True)
        vx('disk', 'wait', disk, patience=900)
        bring(other, 'do.py')
        vx('machine', 'plug', other['id'], 'block', 'system', disk)
        inside(other['id'], READY)
        vx('machine', 'unplug', other['id'], 'system')
        images[SYSTEM] = disk
    return images[SYSTEM]


def copied(disk, name):
    """A copy of a disk. One that a machine had until just now takes virtax a moment to let go of."""
    since = time.monotonic()
    while True:
        try:
            copy = json.loads(vx('disk', 'copy', disk, '--name', name, '--json'))['id']
            vx('disk', 'wait', copy)
            return copy
        except Broken as error:
            if 'has not let the disk go yet' not in str(error) or time.monotonic() - since > 20:
                raise
            time.sleep(.2)


def computer(name, processors, network, other, more=()):
    """A new machine that has booted a whole system, and is given its commands through another one."""
    disk = copied(system(name, other), name)
    made = json.loads(vx('machine', 'create', disk, '--kind', 'efi', '--name', name, '--cpus', str(processors), '--memory', '1G', *more, '--net', f'eth0={network}', '--wait', '--json'))
    through[made['id']] = other['id'], address(made)
    since = time.monotonic()
    while True:
        try:
            inside(made['id'], 'true')
            return made
        except Broken as error:
            if time.monotonic() - since > 120:
                raise Broken(f'the system does not start: {error}') from None
            time.sleep(.2)


def address(made):
    return next(device['address'] for device in made['shape']['devices'] if device['kind'] == 'net')


def bring(made, *programs):
    for program in programs:
        code = base64.b64encode((HERE / program).read_bytes()).decode()
        inside(made['id'], f'echo {code} | base64 -d > /{program}')


def certificate():
    """A certificate that nobody knows, with its key."""
    with tempfile.TemporaryDirectory() as place:
        subprocess.run(['openssl', 'req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-subj', '/CN=outside', '-keyout', f'{place}/key', '-out', f'{place}/certificate'], check=True, capture_output=True)
        return pathlib.Path(place, 'key').read_text() + pathlib.Path(place, 'certificate').read_text()


# Waits until somebody listens at these ports.
LISTENS = 'import socket, sys, time\nfor port in map(int, sys.argv[1:]):\n    for _ in range(100):\n        if not socket.socket().connect_ex(("127.0.0.1", port)): break\n        time.sleep(.1)'


def answers(made, port, sealed=False):
    """Has a machine answer questions at `port`, and with `sealed` over HTTPS as well. Says where that is."""
    if sealed:
        inside(made['id'], f"cat > /certificate <<'X'\n{certificate()}X")
    inside(made['id'], f"nohup python3 /outside.py {port} {'/certificate' * sealed} > /tmp/outside.log 2>&1 & python3 -c '{LISTENS}' {port} {'443' * sealed}")
    return f'{address(made)}:{port}'


PLACE = pathlib.Path('/usr/local/bin/virtax-vmm')


@contextlib.contextmanager
def monitor(file):
    """While this lasts, machines that are started get this monitor. One at a time: there is one place for it."""
    if file is None:
        yield
        return
    with open('/run/lock/prove-monitor', 'w') as lock, tempfile.TemporaryDirectory() as kept:
        fcntl.flock(lock, fcntl.LOCK_EX)
        shutil.copy2(PLACE, f'{kept}/was')
        put(file)
        try:
            yield
        finally:
            put(f'{kept}/was')


def put(file):
    shutil.copy2(file, f'{PLACE}.new')
    os.rename(f'{PLACE}.new', PLACE)
    # virtax keeps one ready for its next machine. One that has no machine yet is replaced by one of the new kind.
    for process in pathlib.Path('/proc').glob('[0-9]*'):
        try:
            if (process / 'comm').read_text().strip() == 'virtax-vmm' and not any('virtax-memory' in os.readlink(one) for one in (process / 'fd').iterdir()):
                os.kill(int(process.name), signal.SIGTERM)
        except OSError:
            pass
    time.sleep(1)


def process(made):
    """The number of a machine's monitor: whoever listens for orders about its time."""
    with socket.socket(socket.AF_UNIX) as line:
        line.connect(timechamber.control(made))
        return struct.unpack('3i', line.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))[0]


def net(made, *how):
    """What goes to a machine is held up, lost or doubled as netem says: its monitor has the tap that the server sends it by."""
    taps = {line.split()[1] for info in pathlib.Path(f'/proc/{process(made)}/fdinfo').iterdir() for line in info.read_text().splitlines() if line.startswith('iff:')}
    for tap in taps:
        subprocess.run(['tc', 'qdisc', 'replace', 'dev', tap, 'root', 'netem', *how], check=True)


# Brings a file to the disk in pieces, as a database does, and says how long that took.
FILE = '''
import os, time
began = time.monotonic()
with open('/file', 'wb') as f:
    for _ in range(40):
        f.write(bytes(4000)); f.flush(); os.fsync(f.fileno())
print(time.monotonic() - began)
'''


def remove(at):
    subprocess.run(['vx', 'machine', 'stop', at, '--force'], capture_output=True)
    for _ in range(10):
        if subprocess.run(['vx', 'machine', 'remove', at, '--disks', 'all'], capture_output=True).returncode == 0:
            break
        time.sleep(.5)


class Round:
    """The machines of a proof and whoever has their time in hand."""

    def __init__(self, machines, mode, world, bad):
        self.machines, self.mode, self.world, self.bad, self.chamber, self.noted = machines, mode, world, bad, None, {}
        self.dice = random.Random()
        self.take()

    def take(self):
        if self.mode == 'normal':
            return
        self.chamber = timechamber.find(self.machines[0])
        self.chamber.patience(5 if self.bad else 4)
        self.chamber.share(self.machines[1:])

    def close(self):
        if self.chamber:
            self.chamber.close()

    def lives(self, span):
        longest = LONGEST + span / judge.PACE
        self.chamber.socket.settimeout(longest)
        try:
            return self.chamber.live(span)
        except TimeoutError:
            raise Broken(f'{span:.0f} s of its life took more than {longest:.0f} s here') from None

    def live(self, turn):
        """Some of their life with its waits skipped, and what else whoever has their time in hand may do."""
        if self.chamber is None:
            time.sleep(.5)
            return
        # In small pieces first; what takes long in spite of that is a nap of hours.
        span = self.dice.uniform(1, 9) * max(1, min(1.3 ** (turn - 20), 200))
        began = time.monotonic()
        lived, took, leaps, waited = self.lives(span)
        for name, more in (('lived_here', lived), ('took_here', took), ('leaps', leaps), ('waited', waited)):
            self.noted[name] = self.noted.get(name, 0) + more
        self.noted.setdefault('over', []).append(lived - span)
        # Their time stands still from the end of the span until they are let go on, and now and then for longer.
        does = self.dice.random()
        if does < .2:
            time.sleep(self.dice.uniform(.01, .8))
        if .2 <= does < .4:
            self.chamber.say(f'live {10 ** 12}')
        else:
            self.chamber.free()
        self.noted['held'] = self.noted.get('held', 0) + time.monotonic() - began - took
        if .2 <= does < .4:
            # Whoever has their time in hand is gone in the middle of it, as if killed.
            time.sleep(self.dice.uniform(0, .05))
            self.close()
            self.take()
            self.chamber.free()

    def trips(self, seed, outside, fellows, long):
        """One trip for each machine, all at once."""
        self.noted, began = {}, time.monotonic()
        dice = random.Random(seed)
        clock, long = dice.choice(('tsc', 'kvm-clock', *(('acpi_pm',) if self.machines[0]['id'] in through else ()))), int(long or dice.random() < .1 and self.mode != 'normal' and not self.machines[1:])
        for at, made in enumerate(self.machines):
            others = ' '.join(fellow for other, fellow in enumerate(fellows) if other != at)
            inside(made['id'], 'rm -f /tmp/trip.json')
            begin(made['id'], f'python3 /trip.py {seed * 10 + at if self.machines[1:] else seed} {clock} {long} {int(self.bad > 0)} {outside} {others} > /tmp/trip.log 2>&1')
        noted = {}
        for turn in itertools.count():
            if len(noted) == len(self.machines):
                break
            self.live(turn)
            for made in self.machines:
                if made['id'] not in noted and (said := inside(made['id'], 'cat /tmp/trip.json 2>/dev/null || true')):
                    noted[made['id']] = json.loads(said)
            if time.monotonic() - began > (600 if long else 200):
                raise Broken(f'seed {seed} does not end: {self.noted} ' + inside(self.machines[0]['id'], 'tail -c 400 /tmp/trip.log'))
        self.noted.update(real=time.monotonic() - began)
        if self.chamber:
            self.noted.update(self.alone(3 * 3600 if long else 300, outside.split(':')[0]))
        if self.chamber and self.machines[1:]:
            self.noted.update(talking=self.talking(fellows))
        for at, made in enumerate(self.machines):
            noted[made['id']].update(self.noted, machine=at)
        if self.world:
            calls = inside(self.world['id'], 'cat /tmp/calls; : > /tmp/calls').splitlines()
            noted[self.machines[0]['id']]['calls'] = [call.split() for call in calls]
        return list(noted.values())

    def stood(self):
        """For how long the world outside stood still itself at the most since somebody last asked, in seconds."""
        return max(map(float, inside(self.world['id'], 'cat /tmp/stood 2> /dev/null; : > /tmp/stood').split()), default=0.) if self.world else 0.

    def answered(self):
        """After how many seconds the world outside answered each question of this round, by its word."""
        said = inside(self.world['id'], 'cat /tmp/answered 2> /dev/null; : > /tmp/answered') if self.world else ''
        return dict(line.split() for line in said.splitlines())

    def alone(self, span, world):
        """What a machine does that has nothing to do. By how much its stopwatch goes on more than it is let live, for `span`
        seconds of its time and for five minutes more: once its time stands still for a while after that, and once whoever has
        it in hand is simply gone. How fast that went: for a whole system in the quicker of the two times, since now and then
        it has work of its own. And in the middle of that, how long the quickest of three files takes, against one in ordinary
        time, since now and then the server's disk has other things to do; and how many of three pings come back from the
        `world` outside."""
        at = self.machines[-1]['id']
        watch = lambda: float(inside(at, "python3 -c 'import time; print(time.monotonic())'"))
        usual = float(inside(at, 'python3 /file.py'))
        inside(at, 'rm -f /tmp/pings /tmp/file')
        begin(at, f'sh -c "for _ in 1 2 3; do sleep 30; python3 /file.py >> /tmp/file; done; sleep 30; python3 /outside.py --ping {world} > /tmp/pings" > /dev/null 2>&1')
        drift, took = [], []
        for length, stands in ((span, .7), (300, 0.)):
            before, since = watch(), time.monotonic()
            lived, here, _, _ = self.lives(length)
            took.append(here)
            time.sleep(stands)
            if stands:
                self.chamber.free()
            else:
                self.close()
            drift.append(watch() - before - lived - (time.monotonic() - since - here - stands))
        self.take()
        pace = max(span / took[0], 300 / took[1]) if at in through else (span + 300) / sum(took)
        return dict(drift=drift, pace=pace, files=(usual, min(map(float, inside(at, 'cat /tmp/file').split()))), pings=int(inside(at, 'cat /tmp/pings 2> /dev/null || true') or 0))

    def talking(self, fellows):
        """How fast machines live that do nothing but tell each other ten times a second that they are still there."""
        for one in self.machines:
            begin(one['id'], f'timeout 60 python3 /outside.py --chat {" ".join(fellow.split(":")[0] for fellow in fellows)} > /dev/null 2>&1')
        self.lives(5)
        lived, took, _, _ = self.lives(30)
        self.lives(60)
        self.chamber.free()
        return lived / took


def said(mode, given, trips, wrong):
    total = judge.count(trips)
    line = f'{mode}, {given.machines} machine{"s with one time" * (given.machines > 1)}, {given.processors} processor{"s" * (given.processors > 1)}{" each" * (given.machines > 1)}'
    line += f', a whole system{" each" * (given.machines > 1)}' * given.system
    line += f', the world {given.far:.0f} ms away' * (given.far > 0) + f', a net {given.slow_net:.0f} ms slower' * (given.slow_net > 0) + f', over a bad line' * (given.bad > 0) + ': '
    line += f'{total["right"]} of {total["rounds"]} rounds right, {total["steps"]} steps, {total["answered"]} of {total["asked"]} questions answered, '
    if given.machines > 1:
        line += f'{total["heard"]} of {total["fellows"]} to each other, '
    if total['calls']:
        line += f'{total["served"]} of {total["calls"]} callers from outside served, '
    line += (f'a clock went back {total["back"]} times in {total["looks"]} looks, {total["lived"]:.0f} s lived in {total["took"]:.0f} s, '
             f'naps late by {total["late"] * 1e3:.2f} ms in the middle and {total["latest"] * 1e3:.1f} ms at most')
    return line + ''.join(f'; {one}' for one in wrong)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--outside', metavar='HOST:PORT')
    parser.add_argument('--rounds', type=int, default=30)
    parser.add_argument('--processors', type=int, default=2)
    parser.add_argument('--machines', type=int, default=1)
    parser.add_argument('--seed', type=int, default=1)
    parser.add_argument('--network', help='a virtax network to use, instead of a new one')
    parser.add_argument('--keep', type=pathlib.Path, help='a folder for what each round noted')
    parser.add_argument('--long', action='store_true')
    parser.add_argument('--slow-net', type=float, default=0)
    parser.add_argument('--far', type=float, default=0)
    parser.add_argument('--bad', type=float, default=0)
    parser.add_argument('--twice', type=float)
    parser.add_argument('--system', action='store_true')
    how = parser.add_mutually_exclusive_group()
    how.add_argument('--fault', type=pathlib.Path)
    how.add_argument('--normal', action='store_true')
    given = parser.parse_args()
    if given.system and given.outside:
        parser.error('a whole system is given its commands through the machine that plays the world outside: --outside leaves that out')
    timechamber.as_root()
    signal.signal(signal.SIGTERM, enough)
    mode = 'normal' if given.normal else 'live'
    fault = given.fault.name if given.fault else None
    name = f'prove-{"system-" * given.system}{fault or mode}-{given.machines}-{given.processors}-{given.seed}'
    network = given.network or json.loads(vx('network', 'create', '--name', name, '--json'))['id']
    made, trips, hands, outside, wrong_with, stood = [], [], None, given.outside, [], []
    try:
        if outside is None:
            made.append(machine(f'{name}-world', 1, network, 'outside.py'))
            outside = answers(made[0], WORLD, sealed=True)
        machines = []
        system(name, made[0]) if given.system else image(name)
        with monitor(given.fault):
            for at in range(given.machines):
                machines.append(computer(f'{name}-{at}', given.processors, network, made[0]) if given.system else machine(f'{name}-{at}', given.processors, network))
                made.append(machines[-1])
        for one in machines:
            bring(one, 'trip.py', 'outside.py')
            inside(one['id'], f"cat > /file.py <<'X'\n{FILE}\nX")
        fellows = [answers(one, FELLOW) for one in machines]
        for one in machines if given.slow_net else []:
            net(one, 'delay', f'{given.slow_net}ms')
        world = made[0] if given.outside is None else None
        if world and given.far:
            net(world, 'delay', f'{given.far}ms')
        for one in made if given.bad else []:
            # What takes longer than what comes behind it is overtaken.
            net(one, 'delay', '20ms', '8ms', 'loss', f'{given.bad}%', 'duplicate', f'{given.bad if given.twice is None else given.twice}%')
        if world:
            inside(world['id'], f'nohup python3 /outside.py --call {" ".join(fellows)} >> /tmp/calls 2>&1 &')
        hands = Round(machines, mode, world, given.bad)
        for seed in range(given.seed, given.seed + given.rounds):
            for once_more in (True, False):
                lived = hands.trips(seed, outside, fellows if given.machines > 1 else [], given.long)
                answered = hands.answered()
                for trip in lived:
                    trip.update(answered=answered, far=given.far / 1e3, slow=given.slow_net / 1e3, bad=given.bad, together=int(given.machines > 1), round=seed)
                # Whoever answers late because its server had other things to do says nothing about whoever asked.
                still = hands.stood()
                if still < judge.ANSWER / 2 or not once_more or not any(map(judge.faults, lived)):
                    break
                stood.append(still)
            for trip in lived:
                trips.append(trip)
                wrong = judge.faults(trip)
                if wrong:
                    print(f'seed {trip["seed"]}: ' + '; '.join(wrong[:4]), flush=True)
                if given.keep:
                    given.keep.mkdir(parents=True, exist_ok=True)
                    (given.keep / f'{fault or mode}-{given.machines}-{given.processors}-{trip["seed"]}.json').write_text(json.dumps(dict(trip, mode=mode, faults=wrong)))
            if fault and any(judge.faults(trip) for trip in trips):
                break
    except Enough:
        pass
    except (Broken, timechamber.Refused, OSError) as error:
        wrong_with.append(str(error))
    finally:
        if hands:
            hands.close()
        for one in made:
            remove(one['id'])
        if given.network is None:
            subprocess.run(['vx', 'network', 'remove', network], capture_output=True)
    wrong_with += judge.together(trips)
    print(said(fault or mode, given, trips, wrong_with), flush=True)
    if lost:
        print(f'virtax lost {len(lost)} of the commands on the way: they were given once more', flush=True)
    if stood:
        print(f'{len(stood)} rounds in which the world outside stood still itself, for {max(stood):.1f} s at most, were lived once more', flush=True)
    total = judge.count(trips)
    right = total['right'] == total['rounds'] and not wrong_with
    return int(right if fault else not right)


if __name__ == '__main__':
    sys.exit(main())
