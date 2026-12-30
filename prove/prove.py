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
  ... --fault F   the machines run on the monitor F, which has a fault in it (faults.py): ends with 0 as soon as anything
                  is wrong
  ... --normal    without Timechamber, to see that the test itself is fair
"""
import argparse, atexit, base64, contextlib, fcntl, itertools, json, os, pathlib, random, shutil, signal, socket, struct, subprocess, sys, tempfile, time

HERE = pathlib.Path(__file__).resolve().parent
IMAGES = 'public.ecr.aws/docker/library/'
IMAGE = IMAGES + 'python:3.12-alpine'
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


def inside(machine, script):
    """What a command in a machine says. One that virtax lost on the way is given once more."""
    order = 'machine', 'exec', machine, '--', 'sh', '-c', script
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
    disk = json.loads(vx('disk', 'copy', image(name), '--name', name, '--json'))['id']
    vx('disk', 'wait', disk)
    made = json.loads(vx('machine', 'create', disk, '--name', name, '--cpus', str(processors), '--memory', '512M', *more, '--net', f'eth0={network}', '--wait', '--json', '--', 'sleep', '1000000000'))
    bring(made, *programs)
    return made


def bring(made, *programs):
    for program in programs:
        code = base64.b64encode((HERE / program).read_bytes()).decode()
        inside(made['id'], f'echo {code} | base64 -d > /{program}')


def certificate():
    """A certificate that nobody knows, with its key."""
    with tempfile.TemporaryDirectory() as place:
        subprocess.run(['openssl', 'req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-subj', '/CN=outside', '-keyout', f'{place}/key', '-out', f'{place}/certificate'], check=True, capture_output=True)
        return pathlib.Path(place, 'key').read_text() + pathlib.Path(place, 'certificate').read_text()


def answers(made, port, sealed=False):
    """Has a machine answer questions at `port`, and with `sealed` over HTTPS as well. Says where that is."""
    if sealed:
        inside(made['id'], f"cat > /certificate <<'X'\n{certificate()}X")
    ports = f'{port} 443' if sealed else port
    inside(made['id'], f'nohup python3 /outside.py {port} {"/certificate" * sealed} > /tmp/outside.log 2>&1 & for port in {ports}; do for _ in $(seq 100); do nc -z 127.0.0.1 $port && break; sleep .1; done; done')
    address = next(device['address'] for device in made['shape']['devices'] if device['kind'] == 'net')
    return f'{address}:{port}'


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


def slow_net(made, delay):
    """What goes to a machine takes `delay` milliseconds longer: its monitor has the tap that the server sends it by."""
    taps = {line.split()[1] for info in pathlib.Path(f'/proc/{process(made)}/fdinfo').iterdir() for line in info.read_text().splitlines() if line.startswith('iff:')}
    for tap in taps:
        subprocess.run(['tc', 'qdisc', 'replace', 'dev', tap, 'root', 'netem', 'delay', f'{delay}ms'], check=True)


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

    def __init__(self, machines, mode, world):
        self.machines, self.mode, self.world, self.chamber, self.noted = machines, mode, world, None, {}
        self.dice = random.Random()
        self.take()

    def take(self):
        if self.mode == 'normal':
            return
        self.chamber = timechamber.find(self.machines[0])
        self.chamber.patience(3)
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
        clock, long = dice.choice(('tsc', 'kvm-clock')), int(long or dice.random() < .1 and self.mode != 'normal' and not self.machines[1:])
        for at, made in enumerate(self.machines):
            others = ' '.join(fellow for other, fellow in enumerate(fellows) if other != at)
            inside(made['id'], 'rm -f /tmp/trip.json')
            begin(made['id'], f'python3 /trip.py {seed * 10 + at if self.machines[1:] else seed} {clock} {long} {outside} {others} > /tmp/trip.log 2>&1')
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

    def alone(self, span, world):
        """What a machine does that has nothing to do. By how much its stopwatch goes on more than it is let live, for `span`
        seconds of its time and for five minutes more: once its time stands still for a while after that, and once whoever has
        it in hand is simply gone. How fast that went. And in the middle of that, how long the quickest of three files takes,
        against one in ordinary time, since now and then the server's disk has other things to do; and how many of three pings
        come back from the `world` outside."""
        at = self.machines[-1]['id']
        watch = lambda: float(inside(at, "python3 -c 'import time; print(time.monotonic())'"))
        usual = float(inside(at, 'python3 /file.py'))
        inside(at, 'rm -f /tmp/pings /tmp/file')
        begin(at, f'sh -c "for _ in 1 2 3; do sleep 30; python3 /file.py >> /tmp/file; done; sleep 30; ping -c 3 -W 5 {world} > /tmp/pings" > /dev/null 2>&1')
        drift, took = [], 0.
        for length, stands in ((span, .7), (300, 0.)):
            before, since = watch(), time.monotonic()
            lived, here, _, _ = self.lives(length)
            took += here
            time.sleep(stands)
            if stands:
                self.chamber.free()
            else:
                self.close()
            drift.append(watch() - before - lived - (time.monotonic() - since - here - stands))
        self.take()
        return dict(drift=drift, pace=(span + 300) / took, files=(usual, min(map(float, inside(at, 'cat /tmp/file').split()))), pings=int(inside(at, "cat /tmp/pings 2> /dev/null | grep -c 'bytes from' || true")))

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
    line += f', the world {given.far:.0f} ms away' * (given.far > 0) + f', a net {given.slow_net:.0f} ms slower' * (given.slow_net > 0) + ': '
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
    how = parser.add_mutually_exclusive_group()
    how.add_argument('--fault', type=pathlib.Path)
    how.add_argument('--normal', action='store_true')
    given = parser.parse_args()
    timechamber.as_root()
    signal.signal(signal.SIGTERM, enough)
    mode = 'normal' if given.normal else 'live'
    fault = given.fault.name if given.fault else None
    name = f'prove-{fault or mode}-{given.machines}-{given.processors}-{given.seed}'
    network = given.network or json.loads(vx('network', 'create', '--name', name, '--json'))['id']
    made, trips, hands, outside, wrong_with = [], [], None, given.outside, []
    try:
        if outside is None:
            made.append(machine(f'{name}-world', 1, network, 'outside.py'))
            outside = answers(made[0], WORLD, sealed=True)
        machines = []
        image(name)
        with monitor(given.fault):
            for at in range(given.machines):
                machines.append(machine(f'{name}-{at}', given.processors, network))
                made.append(machines[-1])
        for one in machines:
            bring(one, 'trip.py', 'outside.py')
            inside(one['id'], f"cat > /file.py <<'X'\n{FILE}\nX")
        fellows = [answers(one, FELLOW) for one in machines]
        for one in machines if given.slow_net else []:
            slow_net(one, given.slow_net)
        world = made[0] if given.outside is None else None
        if world and given.far:
            slow_net(world, given.far)
        if world:
            inside(world['id'], f'nohup python3 /outside.py --call {" ".join(fellows)} >> /tmp/calls 2>&1 &')
        hands = Round(machines, mode, world)
        for seed in range(given.seed, given.seed + given.rounds):
            for trip in hands.trips(seed, outside, fellows if given.machines > 1 else [], given.long):
                trip.update(far=given.far / 1e3, slow=given.slow_net / 1e3, together=int(given.machines > 1), round=seed)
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
    total = judge.count(trips)
    right = total['right'] == total['rounds'] and not wrong_with
    return int(right if fault else not right)


if __name__ == '__main__':
    sys.exit(main())
