#!/usr/bin/env python3
"""Has virtax do what it does with machines while their waits are skipped: pause, hibernate, capture, start again from the
captured point, stop; give them processors, memory, a disk and a net, and take them away again. And has a monitor die in the
middle of it, and the server have far too much to do. A machine must keep its own time through all of it, and whoever skips
must be told if it ends. Ends with 0 only if everything was right.

  prove/safe.py [--rounds 1] [--processors 2]
  ... --system    the first half of it, with machines that boot a whole Debian through firmware
  ... --fault F   the machines run on the monitor F, which has a fault in it (faults.py): ends with 0 if anything is wrong
"""
import argparse, json, os, pathlib, signal, socket, subprocess, sys, threading, time

HERE = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent)]
import prove
import timechamber
from prove import inside, vx

# Runs inside: how long each second was by the stopwatch, and how much the date went on meanwhile.
SECONDS = '''
import time
last = time.monotonic(), time.time()
with open('/tmp/seconds', 'w', buffering=1) as f:
    while True:
        time.sleep(1)
        now = time.monotonic(), time.time()
        print(now[0] - last[0], now[1] - last[1], file=f)
        last = now
'''
# Runs inside: whether the clock of any processor that the machine has now is behind that of another, and how late timers are.
EVERYWHERE = '''
import os, time
last, back, late = time.monotonic(), 0, 0
for _ in range(15):
    for processor in sorted(os.sched_getaffinity(0)):
        os.sched_setaffinity(0, {processor})
        for _ in range(50):
            now = time.monotonic()
            back += now < last
            last = now
        time.sleep(.01)
        late = max(late, time.monotonic() - now - .01)
print(back, late)
'''
checks, wrong = 0, []


def check(what, right, seen):
    global checks
    checks += 1
    if not right:
        wrong.append(what)
        print(f'WRONG  {what}: {seen}', flush=True)


def runs(at):
    """Waits until a machine really runs: right after a capture it is said to before it was even paused for it."""
    for _ in range(100):
        vx('machine', 'wait', at, 'running')
        try:
            return inside(at, 'true')
        except prove.Broken:
            time.sleep(.1)
    raise prove.Broken(f'{at} does not run')


class Clocks:
    """What a machine's date and stopwatch say at one moment, and this server's before and after they were asked."""

    def __init__(self, at):
        self.before = time.monotonic()
        self.date, self.watch = map(float, inside(at, "python3 -c 'import time; print(time.time(), time.monotonic())'").split())
        self.after, self.offset = time.monotonic(), time.time() - time.monotonic()
        # How far its date is ahead of this server's, at least and at most.
        self.ahead = [self.date - self.offset - at for at in (self.after, self.before)]

    def since(self, other):
        """How long its stopwatch went on since then; how long this server's did, at least and at most; and by how much more
        its date went on than its stopwatch did, which does not depend on how long the machine took to say so."""
        return self.watch - other.watch, (self.before - other.after, self.after - other.before), self.date - self.watch - other.date + other.watch - self.offset + other.offset


class Life:
    """What a machine's clocks must say, by all that was done to it since they were looked at last."""

    def __init__(self, at):
        self.at, self.stood, self.skipped, self.last = at, (0., 0.), 0., Clocks(at)
        # Nothing of virtax's runs in a whole system and sets its date right afterwards. Its date and its stopwatch go on
        # together: both of them through a pause, neither while it is hibernated, with Timechamber and without.
        self.whole = at in prove.through

    def stands(self, least, most):
        """It stood still, paused or saved, for so long at least and at most."""
        self.stood = least, most

    def look(self, what):
        """Whether its date is ahead by all that was skipped: then it went on by what the stopwatch did and for as long as the
        machine stood still, and by nothing else. And whether the machine lives in ordinary time now."""
        now, (least, most) = Clocks(self.at), (0., 0.) if self.whole else self.stood
        lived, (_, here), apart = now.since(self.last)
        check(f'{what}: something was skipped', lived + apart - here > 1, f'{lived + apart - here:.2f} s')
        check(f'{what}: the date stays ahead by what was skipped', least - .1 < apart < most + .1,
              f'it went on by {apart:.2f} s more than the stopwatch, and the machine stood still for {least:.2f} to {most:.2f} s')
        self.skipped += lived + apart - here
        time.sleep(1)
        self.last, self.stood = Clocks(self.at), (0., 0.)
        lived, (least, most), apart = self.last.since(now)
        check(f'{what}: the machine goes on in ordinary time', least - .05 < lived < most + .05 and abs(apart) < .05, f'{lived:.2f} s in {least:.2f} to {most:.2f} s, the date {apart:.2f} s more')
        return self.last


class Skipping(threading.Thread):
    """Skips machines' waits until something ends it, and knows how much it has skipped, which it is told every second."""

    def __init__(self, machines):
        super().__init__(daemon=True)
        self.chamber, self.said, self.skipped = timechamber.find(machines[0]), None, 0.
        self.chamber.share(machines[1:])
        self.start()

    def run(self):
        try:
            self.chamber.say(f'live {30 * 86400 * 10 ** 9} tell')
            while (words := self.chamber.lines.readline().split())[:1] == ['so']:
                self.skipped = (int(words[1]) - int(words[2])) / 1e9
            self.said = words if words[:1] == ['ok'] else ' '.join(words) or 'the machine is gone'
        except OSError as error:
            self.said = str(error)
        self.chamber.close()

    def wait(self, seconds, patience=60):
        """Waits until so much was skipped. Mostly that takes no time, but a whole system has work of its own now and then, such
        as tidying up a quarter of an hour after its start."""
        since = time.monotonic()
        while self.is_alive() and self.skipped < seconds and time.monotonic() - since < patience:
            time.sleep(.02)

    def end(self):
        self.chamber.socket.shutdown(socket.SHUT_RDWR)
        self.join(3)


def during(what, machines, *order):
    """Gives virtax an order while the waits of machines are skipped. What it said, and when it was given."""
    skipping = Skipping(machines)
    skipping.wait(60)
    began = time.monotonic()
    said = vx(*order)
    took = time.monotonic() - began
    skipping.join(3)
    check(f'{what}: whoever skips is told', isinstance(skipping.said, str) and ('paused' in skipping.said or 'left' in skipping.said), skipping.said)
    check(f'{what}: the order is not kept waiting', took < 3, f'{took:.1f} s')
    return said, began


def changes(name, network, machines):
    """Processors, memory, a disk and a net come and go while a machine's waits are skipped, which goes on all the while."""
    made = prove.machine(name, 2, network, more=('--most-cpus', '4', '--most-memory', '1G'))
    machines.append(at := made['id'])
    inside(at, f"cat > /everywhere.py <<'X'\n{EVERYWHERE}\nX")
    skipping = Skipping([made])

    def comes(what, script, wanted):
        """Waits until the machine has taken note of it, and looks at its clocks then."""
        since = time.monotonic()
        while (seen := inside(at, script)) != str(wanted) and time.monotonic() - since < 10:
            time.sleep(.05)
        check(f'{what}: the machine takes note of it', seen == str(wanted), f'{seen} instead of {wanted}')
        back, late = inside(at, 'python3 /everywhere.py').split()
        check(f'{what}: its processors have one time', back == '0', f'a clock went back {back} times')
        check(f'{what}: its timers go off on time', float(late) < .1, f'{late} s late')
        check(f'{what}: the skipping goes on', skipping.is_alive(), skipping.said)

    for processors in (4, 1, 3):
        vx('machine', 'resize', at, '--cpus', str(processors))
        comes(f'{processors} processors', 'nproc', processors)
    vx('machine', 'resize', at, '--memory', '1G')
    comes('more memory', "awk '/MemTotal/ {print int($2 / 900000)}' /proc/meminfo", 1)
    disk = json.loads(vx('disk', 'create', '1G', '--name', name, '--json'))['id']
    vx('disk', 'wait', disk)
    vx('machine', 'plug', at, 'block', 'more', disk)
    comes('one more disk', 'ls /sys/block | grep -c "^vd"', 2)
    copied = inside(at, 'dd if=/dev/urandom of=/some bs=64k count=100 2> /dev/null; dd if=/some of=/dev/vdb bs=64k oflag=direct 2> /dev/null; dd if=/dev/vdb bs=64k count=100 iflag=direct 2> /dev/null | cmp - /some && echo same')
    check('one more disk: it keeps what it is given', copied == 'same', copied)
    vx('machine', 'unplug', at, 'more')
    comes('that disk taken away', 'ls /sys/block | grep -c "^vd"', 1)
    vx('machine', 'plug', at, 'net', 'eth1', network)
    comes('one more net', 'ls /sys/class/net | grep -c "^eth"', 2)
    world = prove.machine(f'{name}-world', 1, network, 'outside.py')
    machines.append(world['id'])
    host, port = prove.answers(world, prove.WORLD).split(':')
    ask = f"import socket, time; a = time.monotonic(); s = socket.socket(); s.setsockopt(1, 25, b'eth1'); s.settimeout(3); s.connect(('{host}', {port})); s.sendall(b'GET /1/yes HTTP/1.0\\r\\n\\r\\n'); s.shutdown(1); print(s.makefile().read()[-3:], round(time.monotonic() - a, 1))"
    said = inside(at, f'python3 -c "{ask}"')
    check('one more net: an answer that comes over it is waited for', said in ('yes 1.0', 'yes 1.1'), said)
    vx('machine', 'unplug', at, 'eth1')
    comes('that net taken away', 'ls /sys/class/net | grep -c "^eth"', 1)
    skipping.end()


def deaths(name, processors, network, machines):
    """A monitor is killed in the middle of a skip: of the machine that leads two, or of the one that follows."""
    for dies in ('leads', 'follows'):
        two = [prove.machine(f'{name}-{at}', processors, network) for at in ('leads', 'follows')]
        machines += [one['id'] for one in two]
        victim, other = two if dies == 'leads' else two[::-1]
        life, skipping = Life(other['id']), Skipping(two)
        skipping.wait(60)
        os.kill(prove.process(victim), signal.SIGKILL)
        skipping.join(3)
        check(f'the monitor of the machine that {dies} dies: whoever skips is told', isinstance(skipping.said, str), skipping.said)
        life.look(f'the monitor of the machine that {dies} dies')
        chamber = timechamber.find(other)
        lived, took, _, _ = chamber.live(60)
        chamber.close()
        check(f'the monitor of the machine that {dies} dies: the other can be skipped again', lived >= 60 > took * 5, f'{lived:.0f} s in {took:.0f} s')


def busy(name, network, machines):
    """A server with far too much to do, on which virtax's own program for a machine gets no more than a two-hundredth of a
    processor. Every ten seconds of its time a machine asks whoever runs a command in it whether they are still there, and
    waits ten more for the answer: while its waits are skipped, that is a few milliseconds here."""
    made = prove.machine(name, 1, network)
    machines.append(made['id'])
    for task in pathlib.Path(f'/proc/{prove.process(made)}/task').iterdir():
        if not (task / 'comm').read_text().startswith(('virtax-cpu', 'virtax-chamber', 'vhost')):
            os.setpriority(os.PRIO_PROCESS, int(task.name), 19)
    others = [subprocess.Popen([sys.executable, '-c', 'while True: pass']) for _ in range(3 * os.cpu_count())]
    try:
        commands = [subprocess.Popen(['vx', 'machine', 'exec', made['id'], '--', 'sh', '-c', 'sleep 7000; echo whole'], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True) for _ in range(4)]
        time.sleep(3)
        chamber = timechamber.find(made, patience=10)
        chamber.live(7200)
        chamber.close()
        for command in commands:
            said = command.communicate(timeout=60)[0].strip()
            check('a server with too much to do: a command inside a machine lives through two hours', said == 'whole', said[-200:])
    finally:
        for other in others:
            other.kill()


def one_round(name, processors, network, machines, points, other=None):
    """With `other`, a machine to give commands through, the machines boot a whole system."""
    def machine(name):
        made = prove.computer(name, processors, network, other) if other else prove.machine(name, processors, network)
        machines.append(made['id'])
        inside(made['id'], f"cat > /seconds.py <<'X'\n{SECONDS}\nX\nnohup python3 /seconds.py > /dev/null 2>&1 &")
        return made

    made, fellow = machine(name), machine(f'{name}-other')
    at, life, others = made['id'], Life(made['id']), Life(fellow['id'])
    for what, stop, stopped, go_on in (('pause', 'pause', 'paused', 'resume'), ('hibernation', 'hibernate', 'hibernated', 'wake')):
        _, ordered = during(what, [made], 'machine', stop, at)
        vx('machine', 'wait', at, stopped, patience=120)
        stands = time.monotonic()
        time.sleep(1)
        goes_on = time.monotonic()
        vx('machine', go_on, at)
        runs(at)
        life.stands(goes_on - stands, time.monotonic() - ordered)
        life.look(what)

    said, ordered = during('capture', [made], 'machine', 'capture', at, '--json')
    point = json.loads(said)
    points.append(point['id'])
    runs(at)
    life.stands(0, time.monotonic() - ordered)
    captured = life.look('capture').ahead
    vx('point', 'wait', point['id'])
    copy = json.loads(vx('disk', 'copy', point['disks'][0]['disk'], '--name', f'{name}-again', '--json'))['id']
    vx('disk', 'wait', copy)
    again = json.loads(vx('machine', 'create', copy, '--point', point['id'], '--name', f'{name}-again', '--net', f'eth0={network}', '--wait', '--json'))
    machines.append(again['id'])
    behind = 0
    if other:
        prove.through[again['id']] = other['id'], prove.address(again)
        behind = time.monotonic() - ordered
    first = Clocks(again['id'])
    check('from a point: the machine has the date that it was captured at', first.ahead[0] - .3 < captured[1] and captured[0] - behind - .3 < first.ahead[1], f'{first.ahead} s ahead, the one it was taken of {captured} s')
    chamber = timechamber.find(again)
    lived, took, _, _ = chamber.live(3600)
    chamber.close()
    then = Clocks(again['id'])
    more = [(then.ahead[at] - first.ahead[1 - at]) for at in (0, 1)]
    check('from a point: its waits can be skipped too', more[0] - .3 < lived - took < more[1] + .3, f'{lived:.0f} s in {took:.1f} s took the date {more} s further ahead')

    # One of two that share one time is paused: the other goes on, in ordinary time.
    _, ordered = during('one of a group is paused', [made, fellow], 'machine', 'pause', fellow['id'])
    vx('machine', 'wait', fellow['id'], 'paused')
    stands = time.monotonic()
    life.look('one of a group is paused')
    goes_on = time.monotonic()
    vx('machine', 'resume', fellow['id'])
    runs(fellow['id'])
    others.stands(goes_on - stands, time.monotonic() - ordered)
    others.look('the paused one of a group')

    # A second that a whole system was paused in is as long as that pause: its clocks run on.
    longest = 1.5 if not other else 3
    for one in (made, fellow):
        seconds = [[float(word) for word in line.split()] for line in inside(one['id'], 'cat /tmp/seconds').splitlines()]
        check('no second went backwards or was longer than a second', all(1 <= row[0] < longest for row in seconds), f'{min(seconds)[0]:.3f} s to {max(seconds)[0]:.3f} s')
        gaps = [row[1] - row[0] for row in seconds if abs(row[1] - row[0]) > .02]
        check('the date and the stopwatch part only for the pauses', len(gaps) <= 4 and all(0 < gap < 10 for gap in gaps), gaps)

    during('stop', [made], 'machine', 'stop', at, '--force')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--rounds', type=int, default=1)
    parser.add_argument('--processors', type=int, default=2)
    parser.add_argument('--network', help='a virtax network to use, instead of a new one')
    parser.add_argument('--fault', type=pathlib.Path)
    parser.add_argument('--system', action='store_true')
    given = parser.parse_args()
    timechamber.as_root()
    name = f'safe-{given.fault.name}' if given.fault else f'safe-{given.processors}{"-system" * given.system}'
    network = given.network or json.loads(vx('network', 'create', '--name', name, '--json'))['id']
    machines, points, done, other = [], [], 0, None

    def clear():
        while machines:
            prove.remove(machines.pop())
        while points:
            subprocess.run(['vx', 'point', 'remove', points.pop()], capture_output=True)

    try:
        prove.image(name)
        if given.system:
            other = prove.machine(f'{name}-other', 1, network)
            prove.system(name, other)
        with prove.monitor(given.fault):
            for at in range(given.rounds):
                one_round(f'{name}-{at}', given.processors, network, machines, points, other)
                if not given.system:
                    busy(f'{name}-{at}-busy', network, machines)
                if not given.fault and not given.system:
                    changes(f'{name}-{at}-changes', network, machines)
                    deaths(f'{name}-{at}', given.processors, network, machines)
                done += 1
                clear()
                if given.fault and wrong:
                    break
    except (prove.Broken, timechamber.Refused, OSError, subprocess.TimeoutExpired) as error:
        check('nothing breaks', False, error)
    finally:
        clear()
        if other:
            prove.remove(other['id'])
        if given.network is None:
            subprocess.run(['vx', 'network', 'remove', network], capture_output=True)
    print(f'{name}: {done} rounds of all that virtax does with a machine: {checks - len(wrong)} of {checks} right', flush=True)
    return int(not wrong if given.fault else bool(wrong))


if __name__ == '__main__':
    sys.exit(main())
