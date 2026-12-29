# Timechamber

[![prove](https://github.com/creative-coder-2006/timechamber/actions/workflows/prove.yml/badge.svg)](https://github.com/creative-coder-2006/timechamber/actions/workflows/prove.yml)

**Skip the waiting, not the work.** An hour-long lab experiment finishes in 84 seconds, and the programs inside still see the
full hour go by.

Timechamber lets a [virtax](https://github.com/boxd-sh/virtax) machine skip its own waiting, not its work. It does so while a
live AI uses the machine, with the internet on, and nothing inside the machine is changed.

```console
$ ./timechamber.py run demo -- sh -c 'date; sleep 3600; date'
Tue Dec 29 21:33:14 UTC 2026
Tue Dec 29 22:33:14 UTC 2026
The machine lived 60.4 minutes in 5.8 seconds: 626.1 times as fast.
```

The less a machine does while it waits, the faster its waits go by. This is for whoever makes computers wait all day: AI
agents that practise on whole computers, and programs that take days to test because most of what they do is wait.

## What it gave

| | Normal speed | Timechamber | Faster | Result |
|---|---|---|---|---|
| [OSWorld](docs/benchmarks.md#osworld), 360 office tasks | 185 s a task | **106 s** | **1.7x** | score 72.0% and 72.2% |
| [SentinelBench](docs/benchmarks.md#sentinelbench), 99 tasks of watching websites | 385 s a task | **156 s** | **2.5x** | 55 and 58 passed |
| [Lab robot](docs/benchmarks.md#lab-robot), a one-hour experiment | 61 min | **84 s** | **44x** | all 532 steps done |
| [Lab robot](docs/benchmarks.md#lab-robot), a one-day experiment | 25 hours* | **29 min** | **53x** | all 322 steps done |
| [Lab robot](docs/benchmarks.md#lab-robot), a four-day experiment | 97 hours* | **90 min** | **65x** | all 510 steps done |

- In the first two rows a live AI ([Holo4-35B](https://huggingface.co/Hcompany), asked over the internet) decided every step,
  once at each speed. There is no AI in the lab robot's rows: the robot's own software follows a published experiment.
- **78% of OSWorld's gain comes from two pauses that the benchmark itself makes.** Without them it is 1.2x. In SentinelBench
  the waiting is the task.
- \* By the robot's own clock. Only the one-hour experiment was also run at normal speed.

[More on each, and what to know before quoting it](docs/benchmarks.md).

## Does it skip anything that it must not?

[`prove/`](prove) tries to catch it: random rounds of naps, questions to a server outside, files and sums, all at once, with
every wait skipped. Then everything is checked by the machine's own clocks.

| | Rounds right | Questions answered |
|---|---|---|
| On a rented server, virtax 0.1.23 | **120 of 120** | 1,001 of 1,001 |
| [On 12 fresh servers of GitHub's](https://github.com/creative-coder-2006/timechamber/actions/runs/52507789253), virtax 0.1.26 and 0.1.23 | **300 of 300** | 2,580 of 2,580 |
| On both, with the rule for the network switched off | **0 of 58** | about 3 in 10 |

The last row matters as much as the others. It shows that the test notices, and that this rule is what makes skipping safe
while the internet is on. Every change to the code [is tried again on GitHub](https://github.com/creative-coder-2006/timechamber/actions/workflows/prove.yml).

## How it works

virtax runs each machine in a process of its own. Timechamber is a patch to that process.

1. When no processor of the machine does anything, they are all held for a moment.
2. Does anything but time keep the machine? An interrupt on its way, a disk, an answer from the internet?
3. If not, all of its clocks move to its next timer at once, and it goes on.

So work takes as long as ever, and only the gaps between go. While the machine waits for somebody outside, its time runs as
everybody's does, because the answer will not come any sooner. [How it works, in full, with its limits](docs/how-it-works.md).

The code is in [`virtax/`](virtax): [`leap.rs`](virtax/leap.rs) decides, [`chamber.rs`](virtax/chamber.rs) holds the processors and
moves the clocks, [`wire.rs`](virtax/wire.rs) listens to the network.

## Try it

You need an x86-64 server of your own with KVM and Linux 6.17 or later, for trying things out, and `sudo`. Machines that
others rely on do not belong on it.

```sh
git clone https://github.com/creative-coder-2006/timechamber && cd timechamber
tools/virtax.sh && . ~/virtax/env      # only if virtax is not on the server yet; installs 0.1.26
tools/build.sh                         # needs git, gcc, make and rustup's cargo
sudo tools/install.sh                  # sudo tools/install.sh undo puts virtax's own monitor back
```

There is a patch for virtax 0.1.26 and one for 0.1.23. For the older one, write `VIRTAX=0.1.23` in front of the first two.

Then start a machine, and take its waits away:

```sh
disk=$(vx disk from-image docker.io/library/alpine:3.22 --name demo --json | jq -r .id) && vx disk wait $disk
net=$(vx network create --name demo --json | jq -r .id)
vx machine create $disk --name demo --cpus 1 --memory 256M --net eth0=$net --wait -- sleep 10000000

./timechamber.py run demo -- sleep 3600     # an hour, in a few seconds
./timechamber.py skip demo --for 1d         # a day in the machine's life
./timechamber.py --help
```

## What is different here

- **[later](https://github.com/duongnq2798/later)**, another entry to this hackathon, was there first with the same core: it holds an
  idle virtax machine and moves its clocks to the next timer. It takes copies of a service weeks ahead, with their network
  off, to find out when they fail. Its notes say that it does not claim that waiting for the outside is safe. That is the
  part that was built here, so that somebody can work in the machine meanwhile.
- **[AgentEnv](https://www.agentenvframework.com/docs/environments/virtual-clock)** by Scale AI gives a set of apps for training agents
  one virtual clock. Its app servers need code to follow it. Here the whole machine's clock moves, and programs need nothing.
- **[libfaketime](https://github.com/wolfcw/libfaketime)** tells single programs another time, from inside. Programs that ask the
  kernel themselves, such as those written in Go, get past it.

## Limits

- For virtax **0.1.26 and 0.1.23**, on x86-64. All benchmarks were run on 0.1.23.
- The machine's date runs ahead of the world's.
- Machines that work together do not share one time.
- What never rests gains nothing: a robot in a physics simulator took as long as before.
- Skipping costs about one processor for as long as it lasts.

## Made during the hackathon

All of this was made for the virtax holiday hackathon, from 27 December 2026 on, by team "sudo make me win".

The code is under the [Apache License 2.0](LICENSE). The patch, and the files in [`virtax/`](virtax) that it adds, change a program of
boxd's and are under virtax's own terms, the [PolyForm Noncommercial License with the Virtax Small Company
Exception](virtax/LICENSE.md).
