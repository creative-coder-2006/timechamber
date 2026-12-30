#!/usr/bin/env python3
"""Skips through virtax's own Python client, as a program does that trains or tests an AI: a span of a machine's time, and for
as long as something else goes on. Then looks at the machines' clocks. Ends with 0 only if everything was right.

  uv run --with virtax-*.whl prove/client.py     with the package that tools/client.sh makes, or that of a download
"""
import asyncio, json, pathlib, subprocess, sys, time
from datetime import timedelta

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import prove
import virtax
from prove import inside, vx

checks, wrong = 0, []


def check(what, right, seen):
    global checks
    checks += 1
    if not right:
        wrong.append(what)
        print(f'WRONG  {what}: {seen}', flush=True)


def ahead(made):
    """How far a machine's date is ahead of this server's, in seconds."""
    before = time.time()
    said = float(inside(made['id'], "python3 -c 'import time; print(time.time())'"))
    return said - (before + time.time()) / 2


def about(seconds, wanted, by=2.):
    return abs(seconds - wanted) < by


def blocking(client, one, other):
    was = ahead(one)
    lived = client.machine.skip(one['id'], length=timedelta(hours=1))
    check('an hour is an hour', lived.lived == timedelta(hours=1), lived)
    check('and takes a small part of one', lived.took < timedelta(minutes=2) and lived.leaps > 0, lived)
    check('the date is ahead by what was skipped', about(ahead(one) - was, (lived.lived - lived.took).total_seconds()), ahead(one) - was)

    was = [ahead(made) for made in (one, other)]
    with client.machine.skipping(one['id'], other['id']) as skipping:
        with client.inside.exec(one['id'], ['sh', '-c', 'sleep 1800; echo slept']) as command:
            command.end()
            said = list(command)
        check('a command in the machine goes on meanwhile', said == [virtax.Output(bytes=b'slept\n'), virtax.Exited(code=0)], said)
    check('they lived for as long as the command took', skipping.lived.lived >= timedelta(minutes=30), skipping.lived)
    skipped = (skipping.lived.lived - skipping.lived.took).total_seconds()
    for made, before in zip((one, other), was):
        check('both of them, with one time', about(ahead(made) - before, skipped), (ahead(made) - before, skipped))

    try:
        with client.machine.skipping(one['id']) as skipping:
            next(skipping)
            client.machine.pause(one['id'], wait=True)
        check('whoever skips is told what ended it', False, skipping.lived)
    except virtax.VirtaxError as error:
        check('whoever skips is told what ended it', 'paused' in str(error), error)
    client.machine.resume(one['id'], wait=True)


async def together(one, other):
    """Two spans at the same time, of two machines with a time of their own each."""
    async with virtax.AsyncClient() as client:
        lived = await asyncio.gather(*(client.machine.skip(made['id'], length=timedelta(minutes=length)) for made, length in ((one, 20), (other, 40))))
    check('each lives its own span', [at.lived for at in lived] == [timedelta(minutes=20), timedelta(minutes=40)], lived)


def main():
    network = json.loads(vx('network', 'create', '--name', 'client', '--json'))['id']
    machines = []
    try:
        prove.image('client')
        machines += [prove.machine(f'client-{at}', 1, network) for at in range(2)]
        with virtax.Client() as client:
            blocking(client, *machines)
        asyncio.run(together(*machines))
    finally:
        for made in machines:
            prove.remove(made['id'])
        subprocess.run(['vx', 'network', 'remove', network], capture_output=True)
    print(f"virtax's Python client {virtax.__version__}: {checks - len(wrong)} of {checks} right", flush=True)
    return int(bool(wrong))


if __name__ == '__main__':
    sys.exit(main())
