<p align="center">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/pictures/banner-dark.svg">
<img src="docs/pictures/banner-light.svg" width="100%" alt="Timechamber: skip the waiting, not the work. One real task of a live AI, second by second: 194 s at normal speed, 68 s with Timechamber. The waiting fell from 113 s to 12 s, while the computer worked about as long as before.">
</picture>
</p>

<p align="center">
<a href="https://github.com/creative-coder-2006/timechamber/actions/workflows/prove.yml"><img src="https://github.com/creative-coder-2006/timechamber/actions/workflows/prove.yml/badge.svg" alt="The tests"></a>
<a href="#does-it-skip-anything-it-must-not"><img src="https://img.shields.io/badge/random_rounds_right-420_of_420-257de0" alt="420 of 420 random rounds right"></a>
<a href="#try-it"><img src="https://img.shields.io/badge/virtax-0.1.26_and_0.1.23-59636e" alt="For virtax 0.1.26 and 0.1.23"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/our_code-Apache_2.0-59636e" alt="Our code is under Apache 2.0"></a>
</p>

<p align="center">
<b><a href="#see-it-run">See it run</a></b> &nbsp;·&nbsp;
<a href="#who-it-is-for">Who it is for</a> &nbsp;·&nbsp;
<a href="#what-you-save">What you save</a> &nbsp;·&nbsp;
<a href="#the-results">Results</a> &nbsp;·&nbsp;
<a href="#how-it-works">How it works</a> &nbsp;·&nbsp;
<a href="#does-it-skip-anything-it-must-not">Proof</a> &nbsp;·&nbsp;
<a href="#try-it">Try it</a>
</p>

**Computers spend much of their time waiting: for a timer, for a pause to end, for the next try.** Timechamber lets a
[virtax](https://github.com/boxd-sh/virtax) machine skip that waiting and nothing else, even while a live AI uses it over the
internet. Its programs need no change, and they still see every second go by.

<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/pictures/tiles-dark.svg">
<img src="docs/pictures/tiles-light.svg" width="100%" alt="1.7x on office tasks and 2.5x on website tasks by a live AI, with the same score. 44x to 65x for a lab robot. 420 of 420 random rounds right, and 0 of 58 with our network rule switched off.">
</picture>

## See it run

<img src="docs/pictures/task.webp" width="100%" alt="Two screen recordings side by side. After 68 s with Timechamber the AI has opened a picture in GIMP, copied it, pasted it into a Writer document and saved that. Normal speed is still in its first pause then, and is done after 194 s.">

A real recording, eight times as fast. A live AI is told: *"I've stored my .xcf file on the Desktop. Can you assist me in copying
the image and pasting it into a LibreOffice Writer document? Save the document as 'image.docx' on the Desktop, please."* It opens
the picture in GIMP, copies it, pastes it into Writer and saves the document, in 16 steps at both speeds.
**194 s at normal speed, 68 s with Timechamber.**

This is more than usual, and about 19 s of it are luck: the AI's answers came sooner the second time. In the benchmark this task went
from 186 s to 81 s, 2.3x, and the average over all tasks is 1.7x ([all takes](docs/benchmarks.md#the-film)).

On the command line, an hour looks like this:

```console
$ ./timechamber.py run demo -- sh -c 'date; sleep 3600; date'
Tue Dec 29 21:33:14 UTC 2026
Tue Dec 29 22:33:14 UTC 2026
The machine lived 60.4 minutes in 5.8 seconds: 626.1 times as fast.
```

> [!TIP]
> **Judging this?** One minute: the recording above. Three more: [how it works](#how-it-works) and
> [the proof](#does-it-skip-anything-it-must-not). Then the code: [`leap.rs`](virtax/leap.rs) decides, [`chamber.rs`](virtax/chamber.rs)
> moves the clocks, [`wire.rs`](virtax/wire.rs) listens to the network. [A whole test run](https://github.com/creative-coder-2006/timechamber/actions/runs/52507789253)
> is public.

## Who it is for

**Anyone whose computers mostly wait.** Open the one that sounds like you.

<details>
<summary><b>You train or test AI agents on whole computers.</b> &nbsp;43% to 59% less time a run</summary>
<br>

Agents wait for pages, for fixed pauses, for a message to arrive, and every practice run waits for them again. On two public
benchmarks a live AI did the same tasks in 43% and 59% less time, with the same score. The websites, the browser and the agent
stayed as they were, because the whole machine has one clock.

</details>

<details>
<summary><b>You build software that waits for hours or days.</b> &nbsp;Four days in 90 minutes</summary>
<br>

Robots, schedulers, backups, retries, sign-ins that expire. The software of a real lab robot went through a four-day experiment
in 90 minutes. It did all 510 steps, and by its own clock it took the full four days.

</details>

<details>
<summary><b>Your tests are slow because they sleep.</b> &nbsp;An idle hour in 6 seconds</summary>
<br>

`./timechamber.py run MACHINE -- YOUR-TEST` runs a test in a machine and skips whatever it waits for. When the test calls a
service outside, that call gets the real time it needs.

</details>

<details>
<summary><b>It is not for you</b> if your computer never rests, or if you want the internet to be faster</summary>
<br>

- **A computer that never rests gains nothing.** A robot in a physics simulator took as long as before.
- **The world outside keeps its pace.** Timechamber waits for real websites and real people, as it should.
- **More machines may do the same job**, if only the number of results counts and not how soon each one is ready.

</details>

## What you save

<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/pictures/saved-dark.svg">
<img src="docs/pictures/saved-light.svg" width="100%" alt="OSWorld 106 s instead of 185 s, SentinelBench 156 s instead of 385 s, the lab robot 84 s instead of 61 min, 29 min instead of 25 h and 90 min instead of 97 h.">
</picture>

**Time**, measured on the same work:

| The same work | Normal speed | Timechamber | You save |
|---|---|---|---|
| 358 office tasks by a live AI | 18.4 hours | **10.6 hours** | **7.8 hours**, 43% |
| 99 website tasks by a live AI | 10.6 hours | **4.3 hours** | **6.3 hours**, 59% |
| a four-day experiment of a lab robot | 97 hours* | **1.5 hours** | **4 days**, 98% |

**Money**, which depends on what you pay for:

| What you pay for | Normal speed | Timechamber | You save |
|---|---|---|---|
| **A graphics card by the hour**, such as our H100 at $5.56: 1,000 website tasks, ten at a time | $60 | **$24** | **59%**, calculated |
| The same card: 1,000 office tasks, ten at a time | $29 | **$16** | **43%**, calculated |
| **What a server uses**, by boxd's own meter: a four-day lab experiment | $0.45 | **$0.15** | **68%**, measured |
| **An AI's tokens** | the same | the same | nothing: it thinks as much as before |

\* By the robot's own clock. Only its one-hour experiment was also run at normal speed.

<details>
<summary><b>Guess your own saving</b></summary>
<br>

You can save about the share of the time that your computer only waits. If it waits half of the time, it can get twice as fast at
most. If it waits nine tenths of the time, ten times.

</details>

<details>
<summary><b>When it saves time but no money</b></summary>
<br>

- **Your card is busy anyway.** If other runs use it while one waits, there is nothing to save on the card.
- **Your server is full.** Skipping takes about one processor for as long as it lasts, so fewer machines fit on a server. We ran 5
  office computers side by side instead of 11.
- **Waiting costs you next to nothing.** 121 waiting robots fit on one server at normal speed. With Timechamber that server got through
  2.5 times as much lab time, not 65 times. Filled like that, normal speed comes to about $0.34 instead of $0.45
  ([how this was measured](docs/benchmarks.md#does-it-save-money)).

</details>

## The results

<p align="center">
<a href="benchmarks/osworld.csv"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/osworld-dark.svg"><img src="docs/pictures/osworld-light.svg" width="49%" alt="OSWorld by app, seconds a task at both speeds. Ubuntu itself gains most, 2.8x, and Chrome least, 1.4x. The score is 72.0% at normal speed and 72.2% with Timechamber."></picture></a>
<a href="benchmarks/sentinelbench.csv"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/sentinelbench-dark.svg"><img src="docs/pictures/sentinelbench-light.svg" width="49%" alt="SentinelBench by website, seconds a task at both speeds. Email gains most, 6.9x, and music least, 1.5x. 55 tasks passed at normal speed and 58 with Timechamber."></picture></a>
<br><sub>Click a chart to look up every single task.</sub>
</p>

In both, a live AI ([Holo4-35B](https://huggingface.co/Hcompany), asked over the internet) decided every step, once at each speed.

> [!IMPORTANT]
> **78% of OSWorld's gain comes from two pauses that the benchmark itself makes**, 60 s before a task and 20 s after it. Without them
> it is 1.2x. In SentinelBench the waiting is the task. [What else to know before quoting these numbers](docs/benchmarks.md).

<details>
<summary><b>Where the time goes:</b> the AI thinks as long as before</summary>
<br>

<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/pictures/thinking-dark.svg">
<img src="docs/pictures/thinking-light.svg" width="100%" alt="Seconds a task. OSWorld: the AI thinks 37 s at normal speed and 39 s with Timechamber, everything else shrinks from 148 s to 68 s. SentinelBench: 124 s and 119 s of thinking, everything else shrinks from 261 s to 38 s.">
</picture>

Thinking happens outside the machine, so it is waited for in real time. On SentinelBench it is three quarters of what is left.

</details>

<details>
<summary><b>All results in one table</b></summary>
<br>

| | Normal speed | Timechamber | Faster | Result |
|---|---|---|---|---|
| [OSWorld](docs/benchmarks.md#osworld), 360 office tasks | 185 s a task | **106 s** | **1.7x** | score 72.0% and 72.2% |
| [SentinelBench](docs/benchmarks.md#sentinelbench), 99 tasks of watching websites | 385 s a task | **156 s** | **2.5x** | 55 and 58 passed |
| [Lab robot](docs/benchmarks.md#lab-robot), a one-hour experiment | 61 min | **84 s** | **44x** | all 532 steps done |
| [Lab robot](docs/benchmarks.md#lab-robot), a one-day experiment | 25 hours* | **29 min** | **53x** | all 322 steps done |
| [Lab robot](docs/benchmarks.md#lab-robot), a four-day experiment | 97 hours* | **90 min** | **65x** | all 510 steps done |

\* By the robot's own clock. There is no AI in the robot's rows: its own software follows a published experiment, with the
maker's simulator in place of the motors.

</details>

<details>
<summary><b>All other numbers</b></summary>
<br>

| What | Measured |
|---|---|
| An idle hour | 5.8 s, 626 times as fast |
| An hour's wait, by the robot's own clock | 3,600.003 s |
| A two-day wait, by its own clock | 172,800.001 s |
| Leaps in the four-day experiment | 26,262,004 |
| A nap ends too late by | 0.09 to 0.67 ms in the middle, 18.7 ms at most |
| How often it looks for rest | every 25 µs |
| Lab time that a full server gets through | 2.5 times as much |
| Tasks that took longer | 25 of 358 and 7 of 99. In 28 of these 32 the AI took more steps that time |
| The patch | 1,222 lines in four new files, 86 lines in six of virtax's own |
| Changes to the machine's programs, its kernel or KVM | none |
| Tests for every change | 14 in Rust, 18 in Python, 200,000 made-up situations, 348 random rounds on 12 servers |

</details>

## How it works

<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/pictures/fold-dark.svg">
<img src="docs/pictures/fold-light.svg" width="100%" alt="A sketch of a machine's time. Its own clock counts work, long waits and a question to the internet. On the world's clock the work and the wait for the answer are as long as before, and every other wait is gone.">
</picture>

For every machine, virtax starts one program on the server, the monitor. Timechamber is a patch to that program.

1. **Look.** When no processor of the machine does anything, all of them are held for a moment.
2. **Ask.** Does anything but time keep the machine? An interrupt on its way, a disk, an answer from the internet? Then it is let go.
3. **Leap.** If not, all of its clocks move to its next timer at once. The timer goes off, and the work goes on.

<details>
<summary><b>One leap, step by step</b></summary>
<br>

```mermaid
flowchart LR
    look("Look<br/>every 25 µs") -- "all processors rest" --> hold("Hold them all")
    hold --> ask{"Is anything<br/>but time<br/>awaited?"}
    ask -- "no" --> leap("Leap<br/>all clocks to<br/>the next timer")
    ask -- "yes: an interrupt, a disk,<br/>an answer from outside" --> go("Let go")
    leap --> go
    go --> look
    style leap fill:#257de0,stroke:#257de0,color:#ffffff
    style ask fill:#d9591a,stroke:#d9591a,color:#ffffff
```

</details>

<details>
<summary><b>What was hard about it</b></summary>
<br>

- **A machine has many clocks, and they must never disagree.** Each processor has a counter and a timer of its own, and KVM keeps one
  more clock for all of them. They move by the same step, while no processor runs
  ([`set`](virtax/chamber.rs#L230-L245)).
- **"Does nothing" is not "waits for nothing".** Before every leap, each processor's waiting interrupts and virtax's disk queues are
  looked at. If anything is on its way, nothing moves ([`halted`](virtax/chamber.rs#L107-L117), [`leap`](virtax/leap.rs#L20-L34)).
- **The internet answers in real time.** Skip a second while a question is out, and the machine gives up before the answer can come. So
  the ports and flags of every packet tell who owes whom an answer. What the packets carry is not looked at
  ([`hear`](virtax/wire.rs#L161-L198)).
- **It must never leave a machine standing.** If whoever controls the time crashes, or a clock cannot be set, the machine goes on by
  itself in ordinary time ([`free`](virtax/chamber.rs#L255-L263)).
- **virtax 0.1.26 has a processor that no machine knows of.** It brings memory back faster. Its counter has to move with the others, or
  KVM keeps the machine's clock less well.
- **Long waits broke the sums.** Beyond about two hours in one leap, 64 bits were not enough. Now spans of years are tested
  ([`cycles`](virtax/leap.rs#L37-L40)).

</details>

[How it works in full, with its limits](docs/how-it-works.md)

## Does it skip anything it must not?

<p align="center">
<a href="benchmarks/rounds.csv"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/rounds-dark.svg"><img src="docs/pictures/rounds-light.svg" width="100%" alt="300 of 300 rounds were right on 12 of GitHub's servers with every wait skipped, and 0 of 48 with the network rule switched off."></picture></a>
</p>

[`prove/`](prove) tries to catch it. In every round a machine naps, asks a server outside, writes files and does sums, all at random
and all at once, with every wait skipped. Then everything is checked by the machine's own clocks.

**The crosses matter as much as the squares.** With our network rule switched off, the test has to notice, and it did in every round.

| | Rounds right | Questions answered | A clock went back |
|---|---|---|---|
| GitHub's 12 servers, virtax 0.1.26 and 0.1.23 | **300 of 300** | 2,580 of 2,580 | 0 times in 312,859 looks |
| A rented server, virtax 0.1.23 | **120 of 120** | 1,001 of 1,001 | 0 times in 116,190 looks |
| Both, with the network rule switched off | **0 of 58** | 141 of 453 | 0 times in 51,473 looks |

Every change to the code [is tried again on 12 fresh servers](https://github.com/creative-coder-2006/timechamber/actions/workflows/prove.yml).

## Try it

**What it takes:** a server for experiments, not one that others rely on. x86-64, KVM, `sudo`, and Linux 6.17 or newer.

```sh
git clone https://github.com/creative-coder-2006/timechamber && cd timechamber
tools/virtax.sh && . ~/virtax/env      # only if virtax is not on the server yet; installs 0.1.26
tools/build.sh                         # needs git, gcc, make and rustup's cargo
sudo tools/install.sh                  # sudo tools/install.sh undo puts virtax's own monitor back
```

Then start a machine, and take its waits away:

```sh
disk=$(vx disk from-image docker.io/library/alpine:3.22 --name demo --json | jq -r .id) && vx disk wait $disk
net=$(vx network create --name demo --json | jq -r .id)
vx machine create $disk --name demo --cpus 1 --memory 256M --net eth0=$net --wait -- sleep 10000000

./timechamber.py run demo -- sleep 3600     # an hour, in a few seconds
./timechamber.py skip demo --for 1d         # a day in the machine's life
./timechamber.py --help
```

<details>
<summary><b>For virtax 0.1.23</b></summary>
<br>

There is a patch for each of the two releases. Write `VIRTAX=0.1.23` in front of `tools/virtax.sh` and `tools/build.sh`.

</details>

## What is new here

Everything in this repository was made for the virtax holiday hackathon by team "sudo make me win", from 27 December 2026 on. What sets
it apart:

- **A live AI goes on working while the machine's waits are skipped, with the internet on.** That is what the network rule is for.
- **One clock for the whole machine.** [AgentEnv](https://www.agentenvframework.com/docs/environments/virtual-clock) by Scale AI gives a set of
  apps for training agents a virtual clock too, but its app servers need code to follow it. Here programs need nothing.
- **It works from outside.** [libfaketime](https://github.com/wolfcw/libfaketime) tells single programs another time from inside, and programs
  that ask the kernel themselves, such as those written in Go, get past it.
- **Measured with a live AI**, on two public benchmarks, task by task at both speeds.

## Limits

- For virtax **0.1.26 and 0.1.23**, on x86-64. All benchmarks were run on 0.1.23.
- The machine's date runs ahead of the world's.
- Machines that work together do not share one time.
- What never rests gains nothing.
- Skipping costs about one processor for as long as it lasts.

## Find your way around

| Where | What |
|---|---|
| [`timechamber.py`](timechamber.py) | the command |
| [`virtax/`](virtax) | the patch for each release of virtax, and the four files it adds, to read |
| [`prove/`](prove) | the test that tries to catch it |
| [`benchmarks/`](benchmarks) | every record. The tables and pictures on this page are made from them, and GitHub checks that they agree |
| [`docs/`](docs) | [how it works](docs/how-it-works.md) and [the benchmarks](docs/benchmarks.md) in full |
| [`tools/`](tools) | build it, install it, take it off again |

**Licences.** Our own programs are under [Apache 2.0](LICENSE). Everything in [`virtax/`](virtax) is a change to boxd's virtax, so virtax's own
licence applies to it: [PolyForm Noncommercial, with the Virtax Small Company Exception](virtax/LICENSE.md).
