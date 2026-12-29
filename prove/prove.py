#!/usr/bin/env python3
"""Tries to catch Timechamber skipping something that it must not. Starts a virtax machine, lets it live random trips
(trip.py) with its waits skipped, and judges each one (judge.py). Ends with 0 only if every round was right.

  prove/prove.py [--rounds 30] [--processors 2] [--seed 1] [--keep FOLDER]
  ... --outside HOST:PORT   where outside.py runs on another server. Else a second machine plays the world outside, whose
                            time nobody touches
  ... --deaf      with the rule for the network switched off. The test then has to notice: ends with 0 if every round fails
  ... --normal    without Timechamber, to see that the test itself is fair
"""
import argparse, base64, json, pathlib, subprocess, sys, time

HERE = pathlib.Path(__file__).resolve().parent
IMAGE = 'docker.io/library/python:3.12-alpine'
sys.path[:0] = [str(HERE), str(HERE.parent)]
import judge
import timechamber


def vx(*words):
    done = subprocess.run(['vx', *words], capture_output=True, text=True)
    if done.returncode:
        raise SystemExit(f'vx {" ".join(words[:3])}: {done.stderr.strip()[-600:]}')
    return done.stdout


def inside(machine, script):
    return vx('machine', 'exec', machine, '--', 'sh', '-c', script).strip()


def machine(name, processors, network, *programs):
    """A new machine with Python and these programs, that does nothing yet."""
    disk = json.loads(vx('disk', 'from-image', IMAGE, '--name', name, '--json'))['id']
    vx('disk', 'wait', disk)
    made = json.loads(vx('machine', 'create', disk, '--name', name, '--cpus', str(processors), '--memory', '512M', '--net', f'eth0={network}', '--wait', '--json', '--', 'sleep', '1000000'))
    for program in programs:
        code = base64.b64encode((HERE / program).read_bytes()).decode()
        inside(made['id'], f'echo {code} | base64 -d > /{program}')
    return made


def world(name, network):
    """A machine that plays the world outside, and where to ask it."""
    made = machine(name, 1, network, 'outside.py')
    inside(made['id'], 'nohup python3 /outside.py 7100 > /tmp/outside.log 2>&1 &')
    address = next(device['address'] for device in made['shape']['devices'] if device['kind'] == 'net')
    return made['id'], f'{address}:7100'


def remove(at):
    subprocess.run(['vx', 'machine', 'stop', at, '--force'], capture_output=True)
    for _ in range(10):
        if subprocess.run(['vx', 'machine', 'remove', at, '--disks', 'all'], capture_output=True).returncode == 0:
            break
        time.sleep(.5)


def trip(at, chamber, seed, outside, how):
    inside(at, f'rm -f /tmp/trip.json; nohup python3 /trip.py {seed} {outside} > /tmp/trip.log 2>&1 &')
    began = time.monotonic()
    while not inside(at, 'ls /tmp/trip.json 2>/dev/null || true'):
        if chamber:
            chamber.live(5, how)
            chamber.free()
        else:
            time.sleep(.5)
        if time.monotonic() - began > 300:
            raise SystemExit(f'seed {seed} does not end: ' + inside(at, 'tail -c 400 /tmp/trip.log'))
    noted = json.loads(inside(at, 'cat /tmp/trip.json'))
    noted['real'] = time.monotonic() - began
    return noted


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--outside', metavar='HOST:PORT')
    parser.add_argument('--rounds', type=int, default=30)
    parser.add_argument('--processors', type=int, default=2)
    parser.add_argument('--seed', type=int, default=1)
    parser.add_argument('--network', help='a virtax network to use, instead of a new one')
    parser.add_argument('--keep', type=pathlib.Path, help='a folder for what each round noted')
    how = parser.add_mutually_exclusive_group()
    how.add_argument('--deaf', action='store_true')
    how.add_argument('--normal', action='store_true')
    given = parser.parse_args()
    timechamber.as_root()
    mode = 'deaf' if given.deaf else 'normal' if given.normal else 'live'
    name = f'prove-{mode}-{given.processors}-{given.seed}'
    network = given.network or json.loads(vx('network', 'create', '--name', name, '--json'))['id']
    machines, trips, chamber, outside = [], [], None, given.outside
    try:
        if outside is None:
            other, outside = world(f'{name}-world', network)
            machines.append(other)
        at = machine(name, given.processors, network, 'trip.py')['id']
        machines.append(at)
        if not given.normal:
            chamber = timechamber.find(timechamber.named(at))
        for seed in range(given.seed, given.seed + given.rounds):
            trips.append(trip(at, chamber, seed, outside, mode))
            wrong = judge.faults(trips[-1])
            if wrong and not given.deaf:
                print(f'seed {seed}: ' + '; '.join(wrong[:4]), flush=True)
            if given.keep:
                given.keep.mkdir(parents=True, exist_ok=True)
                (given.keep / f'{mode}-{given.processors}-{seed}.json').write_text(json.dumps(dict(trips[-1], mode=mode, faults=wrong)))
    finally:
        if chamber:
            chamber.close()
        for one in machines:
            remove(one)
        if given.network is None:
            subprocess.run(['vx', 'network', 'remove', network], capture_output=True)
    total = judge.count(trips)
    print(f'{mode}, {given.processors} processors: {total["right"]} of {total["rounds"]} rounds right, {total["steps"]} steps, '
          f'{total["answered"]} of {total["asked"]} questions answered, a clock went back {total["back"]} times in {total["looks"]} looks, '
          f'{total["lived"]:.0f} s lived in {total["took"]:.0f} s, naps late by {total["late"] * 1e3:.2f} ms in the middle and {total["latest"] * 1e3:.1f} ms at most', flush=True)
    return 0 if total['right'] == (0 if given.deaf else total['rounds']) else 1


if __name__ == '__main__':
    sys.exit(main())
