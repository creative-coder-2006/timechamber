#!/usr/bin/env python3
"""How long a file takes that a machine brings to its disk in 40 pieces, thousands of times: in ordinary time, and with its
waits skipped, by its own clock. The random rounds ask the same of a few files each. If one takes long there, this tells whether
the server's disk has such moments by itself, or whether time was skipped that the file needed.

  prove/files.py [--times 1000] [--turns 5] [--machines 3]
"""
import argparse, json, subprocess, sys

import prove
from prove import inside, vx
from real import Skipping

LOOP = r'''
import json, os, sys, time
rest, times, took = float(sys.argv[1]), int(sys.argv[2]), []
for _ in range(times):
    time.sleep(rest)
    began = time.monotonic()
    with open('/file', 'wb') as file:
        for _ in range(40):
            file.write(bytes(4096))
            file.flush()
            os.fsync(file.fileno())
    took.append(round(time.monotonic() - began, 4))
json.dump(took, open(sys.argv[3], 'w'))
'''


def say(what, took):
    took = sorted(took)
    over = ', '.join(f'{sum(one > limit for one in took)} over {limit} s' for limit in (.1, .2, .3))
    print(f'{what}: {len(took):,} files: {took[len(took) // 2]:.3f} s in the middle, {took[len(took) * 999 // 1000]:.3f} s for 999 of 1,000, {took[-1]:.3f} s at most; {over}', flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--times', type=int, default=1000)
    parser.add_argument('--turns', type=int, default=5)
    parser.add_argument('--machines', type=int, default=3)
    given = parser.parse_args()
    network, made, took = json.loads(vx('network', 'create', '--name', 'files', '--json'))['id'], [], dict(ordinary=[], skipping=[])
    try:
        for number in range(given.machines):
            made.append(prove.machine(f'files-{number}', 1, network)['id'])
        inside(made[-1], f"cat > /loop.py <<'X'\n{LOOP}\nX")
        for _ in range(given.turns):
            for how, rest in (('ordinary', .02), ('skipping', 5)):
                skipping = Skipping(*made) if how == 'skipping' else None
                vx('machine', 'exec', made[-1], '--', 'python3', '/loop.py', str(rest), str(given.times), '/took', patience=3600)
                if skipping:
                    skipping.asked.terminate()
                    skipping.end()
                took[how] += json.loads(inside(made[-1], 'cat /took'))
                say(how, took[how])
    finally:
        for one in made:
            prove.remove(one)
        subprocess.run(['vx', 'network', 'remove', network], capture_output=True)


if __name__ == '__main__':
    sys.exit(main())
