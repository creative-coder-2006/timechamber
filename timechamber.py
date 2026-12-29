#!/usr/bin/env python3
"""Skips the waiting of a virtax machine, not its work.

  ./timechamber.py run  MACHINE -- COMMAND...   runs a command in the machine and skips whatever it waits for
  ./timechamber.py skip MACHINE [--for 4d]      skips the machine's waits until it has lived that long, or until ctrl-c
  ./timechamber.py hold MACHINE -- COMMAND...   stops the machine's time while a command runs here
  ./timechamber.py list                         the machines on this server whose time can be controlled

A machine is given by its name or its id, and must have been started after Timechamber was installed. While it asks
something of the world outside, its time runs as everybody's does until the answer has come. For programs that call
something slow and hang up after the answer, such as an AI at the other end of a line: --whole-calls --patience 110s.
As soon as this program ends, however it ends, the machine goes on by itself in ordinary time. Only root may control time,
so it starts itself again with sudo.
"""
import argparse, json, os, re, socket, stat, subprocess, sys, time

# Where each monitor makes its time control findable, by the names of its machine's disks.
BY_DISK = '/run/virtax/vmm/time'


def as_root():
    """Starts this program again with sudo, if need be. The key for virtax's API is handed on without showing it to others,
    and the PATH by hand: sudo has its own. Not every sudo knows -E."""
    if os.geteuid():
        keep = ','.join(name for name in ('VIRTAX_API', 'VIRTAX_API_KEY') if name in os.environ)
        os.execvp('sudo', ['sudo', *([f'--preserve-env={keep}'] if keep else []), 'env', f'PATH={os.environ["PATH"]}', sys.executable, os.path.abspath(sys.argv[0]), *sys.argv[1:]])


class Refused(Exception):
    """The machine's monitor did not do what it was asked."""


class Chamber:
    """The time of one machine. Spans are in seconds of the machine's own time."""

    def __init__(self, path):
        self.path, self.socket = path, socket.socket(socket.AF_UNIX)
        self.socket.connect(path)
        self.lines = self.socket.makefile('r')

    def ask(self, order):
        self.say(order)
        return self.heard()

    def say(self, order):
        self.socket.sendall((order + '\n').encode())

    def heard(self):
        words = self.lines.readline().split()
        if not words or words[0] != 'ok':
            raise Refused(' '.join(words) or 'the machine is gone')
        return words[1:]

    def hold(self):
        self.ask('hold')

    def free(self):
        self.ask('free')

    def patience(self, seconds, whole_calls=False):
        """How long an answer from outside is waited for. With whole_calls a connection counts as one question until
        somebody hangs up."""
        self.ask(f'patience {round(seconds * 1e9)}' + (' whole' if whole_calls else ''))

    def share(self, others):
        """From now on these machines share this one's time, as named() gives them: whatever is done to it is done to all."""
        if others:
            self.ask('with ' + ' '.join(control(other) for other in others))

    def live(self, seconds, how='live'):
        """Lets the machine live that long and holds it again. Gives back what it lived, how long that took here, how
        often it was taken to its next timer, and for how long it only waited for an answer from outside."""
        lived, took, leaps, waited = (int(word) for word in self.ask(f'{how} {round(seconds * 1e9)}'))
        return lived / 1e9, took / 1e9, leaps, waited / 1e9

    def close(self):
        self.lines.close()
        self.socket.close()


def vx(*words):
    done = subprocess.run(['vx', *words, '--json'], capture_output=True, text=True)
    if done.returncode:
        raise Refused(done.stderr.strip() or f'vx {" ".join(words)} failed')
    return json.loads(done.stdout)


def disks(machine):
    return {device['disk'] for device in machine['shape']['devices'] if device.get('disk')}


def named(name):
    """The machine with this id or name; of several with one name, the one that runs."""
    machines = [machine for machine in vx('machine', 'list')['machines'] if name in (machine['id'], machine.get('name'))]
    running = [machine for machine in machines if machine['phase'] == 'running']
    if len(running) == 1:
        return running[0]
    raise Refused(f'{len(running)} machines named {name} run' if running else f'{name} does not run' if machines else f'there is no machine {name}')


def control(machine):
    """Where the time control of a machine listens, as named() gives it."""
    for disk in sorted(disks(machine)):
        at = os.path.join(BY_DISK, disk)
        try:
            if stat.S_ISSOCK(os.stat(at).st_mode):
                return os.path.realpath(at)
        except PermissionError:
            raise Refused('controlling the time of machines needs sudo') from None
        except OSError:
            continue
    raise Refused(f'{machine["id"]} has no time control here. Does it run on this server, and was it started after Timechamber was installed?')


def find(machine, patience=.5):
    """The time control of a machine, as named() gives it. Serves one caller at a time."""
    chamber = Chamber(control(machine))
    chamber.socket.settimeout(patience)
    try:
        chamber.ask('here')
    except TimeoutError:
        chamber.close()
        raise Refused(f'somebody else controls the time of {machine["id"]} right now') from None
    chamber.socket.settimeout(None)
    return chamber


def span(text):
    """90, 90s, 15m, 2h or 4d, in seconds."""
    match = re.fullmatch(r'(\d+(?:\.\d+)?)([smhd]?)', text)
    if not match:
        raise argparse.ArgumentTypeError(f'{text} is no span of time, such as 90s, 15m, 2h or 4d')
    return float(match[1]) * {'': 1, 's': 1, 'm': 60, 'h': 3600, 'd': 86400}[match[2]]


def said(seconds):
    for unit, name in ((86400, 'days'), (3600, 'hours'), (60, 'minutes')):
        if seconds >= 2 * unit:
            return f'{seconds / unit:.1f} {name}'
    return f'{seconds:.1f} seconds'


def skip(chamber, length=None, going=lambda: True, longest=60.0):
    """Lets the machine live `length` seconds, or as long as `going` says so, without its waits."""
    lived = took = waited = 0.0
    leaps, piece, since = 0, 0.25, time.monotonic()
    while going() and (length is None or lived < length):
        part = chamber.live(min(piece, length - lived) if length is not None else piece)
        lived, leaps, waited = lived + part[0], leaps + part[2], waited + part[3]
        # Short pieces first, so that a short command is not followed by a long wait that nobody asked for.
        piece = min(piece * 1.5, longest)
    return lived, time.monotonic() - since, leaps, waited


def report(lived, took, leaps, waited):
    line = f'The machine lived {said(lived)} in {said(took)}: {lived / max(took, 1e-9):.1f} times as fast.'
    if waited >= 0.05:
        line += f' For {said(waited)} of them it waited for the world outside, in ordinary time.'
    print(line, file=sys.stderr)


def main(arguments=None):
    parser = argparse.ArgumentParser(prog='timechamber.py', description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    orders = parser.add_subparsers(dest='order', required=True)
    for name in ('run', 'skip', 'hold'):
        order = orders.add_parser(name)
        order.add_argument('machine')
        if name != 'hold':
            order.add_argument('--patience', type=span, default=None, metavar='SPAN')
            order.add_argument('--whole-calls', action='store_true')
        if name == 'skip':
            order.add_argument('--for', dest='length', type=span, default=None, metavar='SPAN')
        else:
            order.add_argument('command', nargs=argparse.REMAINDER)
    orders.add_parser('list')
    given = parser.parse_args(arguments)
    as_root()
    if given.order == 'list':
        for machine in vx('machine', 'list')['machines']:
            if machine['phase'] == 'running' and any(os.path.exists(os.path.join(BY_DISK, disk)) for disk in disks(machine)):
                print(machine['id'], machine.get('name') or '')
        return 0
    command = [word for at, word in enumerate(getattr(given, 'command', [])) if at or word != '--']
    if given.order != 'skip' and not command:
        parser.error(f'{given.order} needs a command, after --')
    machine = named(given.machine)
    chamber = find(machine)
    try:
        if given.order == 'hold':
            chamber.hold()
            return subprocess.run(command).returncode
        if given.patience is not None or given.whole_calls:
            chamber.patience(given.patience or 110, given.whole_calls)
        if given.order == 'skip':
            report(*skip(chamber, given.length))
            return 0
        inside = subprocess.Popen(['vx', 'machine', 'exec', machine['id'], '--', *command])
        report(*skip(chamber, going=lambda: inside.poll() is None))
        return inside.wait()
    except KeyboardInterrupt:
        return 130
    finally:
        chamber.close()


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (Refused, OSError) as error:
        sys.exit(f'timechamber: {error}')
