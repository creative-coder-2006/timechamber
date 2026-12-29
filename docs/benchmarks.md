# The benchmarks

All runs: 28 and 29 December 2026, on rented servers with 8 virtual processors and 32 GB. The records are one line per task in
[`benchmarks/`](../benchmarks). [`numbers.py`](../benchmarks/numbers.py) works out the README's tables from them, and
[`draw.py`](pictures/draw.py) draws its pictures.

**They were run with Timechamber's first version**, on virtax 0.1.23
([its code](https://github.com/creative-coder-2006/timechamber/tree/1903f90/virtax)). Since then a leap has become about twice as cheap,
and the rule for the network waits for more than it did. Neither was measured on these benchmarks. The monitor used here could also rewind
machines, which nothing below uses. That part was taken out before publishing: it had no tests, and
[virtax-rewind](https://github.com/iamrobertmoore/virtax-rewind) does it better.

In the first two, a live AI decided every step: [Holo4-35B-A3B](https://huggingface.co/Hcompany) by H Company, on one rented
H100, asked over the internet. While it thinks, the machine's time runs normally.

## OSWorld

The 360 tasks of [OSWorld](https://github.com/xlang-ai/OSWorld) that need no Google account, on the benchmark's own Ubuntu
desktop, with its own set-up, waits and checkers. Each was done once at each speed.

| | Normal speed | Timechamber |
|---|---|---|
| Time per task, 358 tasks | 185 s | 106 s |
| Score, all 360 tasks | 72.0% | 72.2% |
| Steps per task | 15.6 | 16.2 |

<picture>
<source media="(prefers-color-scheme: dark)" srcset="pictures/osworld-dark.svg">
<img src="pictures/osworld-light.svg" width="62%" alt="Seconds a task for each app, at normal speed and with Timechamber">
</picture>

**What to know before quoting this:**

- **78% of the time saved comes from two pauses that the benchmark itself makes**, 60 s before a task and 20 s after it.
  Without them it is 1.2 times faster. Whoever runs OSWorld could take the pauses out.
- 25 of the 358 tasks took longer, mostly because the AI took more steps that time.
- Two tasks are left out of the times: at normal speed each of their screenshots took about 9 s.
- The AI's makers report 83% on the 353 tasks that they published, where it scored 72% here. The set-up differs somewhere;
  it is the same for both speeds.
- A server does not get through more of these tasks. We ran 5 computers side by side on a server with Timechamber and 11 at
  normal speed. What gets shorter is the single task.

### The film

The film in the README shows one of these tasks, in runs of its own on 29 December. The AI opens a picture in GIMP, copies it,
pastes it into a Writer document and saves that.

| | Normal speed | Timechamber |
|---|---|---|
| In the big run | 186 s, 19 steps | 81 s, 15 steps |
| Take a | 271 s, 33 steps | 73 s, 17 steps |
| **Take b, which is shown** | **194 s, 16 steps** | **68 s, 16 steps** |

- **Why take b:** the AI took as many steps at both speeds. Take a looks better, but there it needed twice as many at normal
  speed, and that is luck.
- **About 19 s of take b are luck too.** The AI thought for 33 s in all at normal speed and for 15 s with Timechamber, because
  its answers came sooner.
- Every take passed the benchmark's own check. The servers were warm. At normal speed two computers ran side by side, and with
  Timechamber one after the other.
- **Two earlier rounds were thrown away.** The servers had just been woken up, and several computers started at about the same
  time, so a start took up to 79 s. There this task took 188 and 195 s at normal speed, and 84 to 157 s with Timechamber. It passed every time.

What happened in take b, to the hundredth of a second, is in [`one-task.csv`](../benchmarks/one-task.csv). The benchmark's pauses
after each click count as waiting there. With Timechamber they cannot be told apart from the click, and count as work.

## SentinelBench

[SentinelBench](https://arxiv.org/abs/2606.05342) by Microsoft Research and the University of Florida: 100 tasks of watching
a website until something happens, such as a price or a message. In 20 of them nothing happens. The benchmark's server,
websites and grader ran unchanged in the machine. The AI had a tool that sleeps until the page changes, as in the paper.

| | Normal speed | Timechamber |
|---|---|---|
| Time per task, 99 tasks | 385 s | 156 s |
| Passed | 55 | 58 |

<picture>
<source media="(prefers-color-scheme: dark)" srcset="pictures/sentinelbench-dark.svg">
<img src="pictures/sentinelbench-light.svg" width="62%" alt="Seconds a task for each website, at normal speed and with Timechamber">
</picture>

**What to know before quoting this:**

- 76% of the time that is left is the AI thinking, which cannot be skipped.
- 7 of the 99 took longer. One task is missing at normal speed, by a mistake of ours.
- The paper's own agents complete 46% to 75%.

## Where the time goes

<picture>
<source media="(prefers-color-scheme: dark)" srcset="pictures/thinking-dark.svg">
<img src="pictures/thinking-light.svg" width="100%" alt="Seconds a task, split into the AI thinking and everything else, for both benchmarks at both speeds">
</picture>

The AI thinks outside the machine, on its graphics card. That is not skipped: it takes as long at both speeds. All that is
gained comes from the rest.

## Lab robot

The software of a real lab robot, the [Opentrons OT-2](https://github.com/Opentrons/opentrons) (version 8.8.2, unchanged), with
its maker's own simulator in place of the motors and the heater. It ran three experiments that the maker
[publishes](https://github.com/Opentrons/Protocols), with their default settings.

| Experiment | By the robot's own clock | In reality | Steps |
|---|---|---|---|
| Mass spec sample prep, normal speed | 61 min | 61 min | 532 of 532 |
| Mass spec sample prep, Timechamber | 61 min | 84 s | 532 of 532, the same in the same order |
| Protein labelling, one day | 25 h | 29 min | 322 of 322 |
| Protein labelling, four days | 97 h | 90 min | 510 of 510 |

By the robot's clock the one-hour wait took 3,600.003 s, and the two-day wait 172,800.001 s.

**What to know before quoting this:**

- **There is no AI in this one.** The robot follows a fixed list of steps.
- The simulated arm moves at once. A real robot would need more time for the pipetting, which would not be skipped.
- Only the one-hour experiment was also run at normal speed.

### Does it save money?

A robot that waits hardly costs anything: many of them fit on one server. So the fair question is what a full server gets
through, here one with 8 virtual processors and 32 GB
([records](../benchmarks/lab-robot-server.csv)):

| | Robots at once | Hours of lab time in an hour |
|---|---|---|
| Normal speed, as many as virtax had room for | 121 | 121 |
| Timechamber, one experiment after another | 8 | 308 |

**2.5 times as much, not 44 or 65 times.** In money, by the meter of [boxd](https://boxd.sh/pricing), where the server was
rented: 97 hours of lab time cost about $0.15 with Timechamber, and $0.45 with 60 robots at normal speed, which ran for the
whole hour. The 121 ran for 11 minutes only, so $0.34 for them is an estimate. All of that is little: what Timechamber saves
is the days until the answer, not the bill.
