#!/usr/bin/env python3
"""Gives a machine small commands, one after the other, and says which of them virtax loses. With virtax 0.1.26 as boxd makes
it, one in some 19,000 fails with "the machine's worker, or init in the machine, does not answer", and the next one works
again: the monitor's connection to init breaks. Nothing is skipped here, and Timechamber need not be installed. Why that is
so, and what helps: found/README.md. The other tests give more commands than that, so they give a lost one once more
(prove.py, inside).

  prove/lost.py [COMMANDS]        60,000 unless told otherwise, which takes four minutes
"""
import json, subprocess, sys, threading, time

import prove
from prove import vx

many, given, failed, lock, began = int((sys.argv[1:] or [60_000])[0]), 0, [], threading.Lock(), time.monotonic()
network = json.loads(vx('network', 'create', '--name', 'lost', '--json'))['id']
at = prove.machine('lost', 1, network)['id']


def give():
    global given
    while given < many:
        done = subprocess.run(['vx', 'machine', 'exec', at, '--', 'cat', '/etc/hostname'], capture_output=True, text=True)
        with lock:
            given += 1
            if done.returncode:
                failed.append(given)
                print(f'number {given}, after {time.monotonic() - began:.0f} s: {done.stderr.splitlines()[0]}', flush=True)


# Two at a time, for speed: both of them fail then.
both = [threading.Thread(target=give) for _ in range(2)]
for one in both:
    one.start()
for one in both:
    one.join()
print(f'{len(failed)} of {given} commands were lost')
prove.remove(at)
vx('network', 'remove', network)
