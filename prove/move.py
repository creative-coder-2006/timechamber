#!/usr/bin/env python3
"""Moves a running machine from one server to another and back, again and again, in the middle of a skip. Whoever skips must be
told, the machine must keep its time to the second, and its waits can be skipped on the other server too. Needs a virtax
cluster of two workers, both with Timechamber, whose disks lie in a pool that both reach.  prove/move.py [--rounds 10]"""
import argparse, json, random, subprocess, sys, time

import prove
import safe
from prove import inside, vx
from real import Skipping, lived
from safe import SECONDS, Life, check, runs


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--rounds', type=int, default=10)
    parser.add_argument('--processors', type=int, default=2)
    parser.add_argument('--seed', type=int, default=1)
    given = parser.parse_args()
    dice, began, name = random.Random(given.seed), time.monotonic(), 'move'
    workers = [node['name'] for node in json.loads(vx('node', 'list', '--json'))['members'] if node['kind'] == 'worker']
    if len(workers) < 2:
        sys.exit('this cluster has one worker: there is nowhere to move a machine to')
    network, machines, skipped, still = json.loads(vx('network', 'create', '--name', name, '--json'))['id'], [], 0., []
    try:
        prove.image(name)
        made = prove.machine(name, given.processors, network)
        machines.append(at := made['id'])
        inside(at, f"cat > /seconds.py <<'X'\n{SECONDS}\nX\nnohup python3 /seconds.py > /dev/null 2>&1 &")
        where = lambda: json.loads(vx('machine', 'get', at, '--json'))['on']
        # While a machine stands still its stopwatch does, but not the date that it has afterwards.
        apart = lambda: float(inside(at, "python3 -c 'import time; print(time.time() - time.monotonic())'"))
        life = Life(at)
        for number in range(given.rounds):
            here = where()
            there, before = next(worker for worker in workers if worker != here), apart()
            skipping = Skipping(at)
            time.sleep(dice.uniform(.5, 3))
            ordered = time.monotonic()
            vx('machine', 'move', at, '--to', there, '--wait', patience=120)
            said = skipping.end(20)
            runs(at)
            still.append(apart() - before)
            life.stands(0, time.monotonic() - ordered)
            what = f'move {number + 1}, from {here} to {there}'
            check(f'{what}: it hardly stands still', 0 <= still[-1] < .5, f'{still[-1]:.3f} s')
            check(f'{what}: it is there', where() == there, where())
            check(f'{what}: whoever skips is told', isinstance(said, str), said)
            life.look(what)
            answer = Skipping(at, span='1h').end(120)
            check(f'{what}: an hour can be skipped there', not isinstance(answer, str) and abs(lived(answer)[0] - 3600) < .01, answer)
            skipped = life.skipped
        seconds = [[float(word) for word in line.split()] for line in inside(at, 'cat /tmp/seconds').splitlines()]
        check('no second went backwards or was longer than a second', all(1 <= row[0] < 1.5 for row in seconds), f'{min(seconds)[0]:.3f} s to {max(seconds)[0]:.3f} s')
        check('the date and the stopwatch never part', all(abs(row[1] - row[0]) < 1.2 for row in seconds), max(abs(row[1] - row[0]) for row in seconds))
    except (prove.Broken, OSError, subprocess.TimeoutExpired) as error:
        check('nothing breaks', False, error)
    finally:
        for one in machines:
            prove.remove(one)
        subprocess.run(['vx', 'network', 'remove', network], capture_output=True)
    still.sort()
    print(f'moved {len(still)} times from one server to another in the middle of a skip: {safe.checks - len(safe.wrong)} of {safe.checks} right; it stood still for {still[len(still) // 2] if still else 0:.3f} s in the middle and {still[-1] if still else 0:.3f} s '
          f'at most; {skipped / 3600:.0f} hours skipped in all, {time.monotonic() - began:.0f} s here', flush=True)
    return int(bool(safe.wrong))


if __name__ == '__main__':
    sys.exit(main())
