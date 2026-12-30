<p align="center">
<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/pictures/banner-dark.svg">
<img src="docs/pictures/banner-light.svg" width="100%" alt="Timechamber: skip the waiting, not the work. One real task of a live AI, second by second: 194 s at normal speed, 68 s with Timechamber. The waiting fell from 113 s to 12 s, while the computer worked about as long as before.">
</picture>
</p>

<p align="center">
<a href="https://github.com/creative-coder-2006/timechamber/actions/workflows/prove.yml"><img src="https://github.com/creative-coder-2006/timechamber/actions/workflows/prove.yml/badge.svg" alt="The tests"></a>
<a href="#does-it-skip-anything-it-must-not"><img src="https://img.shields.io/badge/random_rounds_right-8488_of_8488-257de0" alt="8,488 of 8,488 random rounds right"></a>
<a href="#try-it"><img src="https://img.shields.io/badge/virtax-0.1.26-59636e" alt="For virtax 0.1.26"></a>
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

**Computers spend much of their time waiting: for a timer, for a pause to end, for the next try.** Timechamber gives
[virtax](https://github.com/boxd-sh/virtax) one more command, `vx machine skip`. It lets machines skip that waiting and nothing else, even
while a live AI uses them over the internet. Their programs need no change, and they still see every second go by.

<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/pictures/tiles-dark.svg">
<img src="docs/pictures/tiles-light.svg" width="100%" alt="1.7x office tasks, a live AI, same score. 2.5x website tasks, a live AI, same score. 44x to 65x a lab robot, from an hour to four days. 8,488 random rounds, all right, 30 of 30 planted faults noticed.">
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
$ vx machine skip $machine -- sh -c 'date; sleep 3600; date'
Tue Dec 29 19:50:51 UTC 2026
Tue Dec 29 20:50:51 UTC 2026
│ The machine lived 60.0 minutes in 3.1 seconds: 1159.5 times as fast
```

> [!TIP]
> **Judging this?** One minute: the recording above. Three more: [how it works](#how-it-works), [what was hard](#what-was-hard-about-it)
> and [the proof](#does-it-skip-anything-it-must-not). Then the code: [`leap.rs`](virtax/leap.rs) decides, [`clocks.rs`](virtax/clocks.rs)
> moves the clocks, [`talk.rs`](virtax/talk.rs) and [`sealed.rs`](virtax/sealed.rs) follow the network, [`group.rs`](virtax/group.rs) keeps
> several machines together. To see it run: [one line](#try-it) on an empty server.

## Who it is for

**Anyone whose computers mostly wait.**

### You train or test AI agents on whole computers: 43% to 59% less time a run

Agents wait for pages, for fixed pauses, for a message to arrive, and every practice run waits for them again. On two public
benchmarks a live AI did the same tasks in 43% and 59% less time, with the same score. The websites, the browser and the agent
stayed as they were, because the whole machine has one clock.

### You build software that waits for hours or days: four days in 90 minutes

Robots, schedulers, backups, retries, sign-ins that expire. The software of a real lab robot went through a four-day experiment
in 90 minutes. It did all 510 steps, and by its own clock it took the full four days.

### Your tests are slow because they sleep: an idle hour in 3 seconds

`vx machine skip MACHINE -- YOUR-TEST` runs a test in a machine, skips whatever it waits for, and ends with what the test ends with.
When the test calls a service outside, that call gets the real time it needs. A client, a server and a database may be three machines:
they share one time.

### It is not for you if your computer never rests, or if you want the internet to be faster

- **A computer that never rests gains nothing.** A robot in a physics simulator took as long as before.
- **The world outside keeps its pace.** Timechamber waits for real websites and real people, as it should.
- **More machines may do the same job**, if only the number of results counts and not how soon each one is ready.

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

### Guess your own saving

You can save about the share of the time that your computer only waits. If it waits half of the time, it can get twice as fast at
most. If it waits nine tenths of the time, ten times.

### When it saves time but no money

- **Your card is busy anyway.** If other runs use it while one waits, there is nothing to save on the card.
- **Your server is full.** Skipping keeps processors busy for as long as it lasts, so fewer machines fit on a server. We ran 5
  office computers side by side instead of 11.
- **Waiting costs you next to nothing.** 121 waiting robots fit on one server at normal speed. With Timechamber that server got through
  2.5 times as much lab time, not 65 times. Filled like that, normal speed comes to about $0.34 instead of $0.45
  ([how this was measured](docs/benchmarks.md#does-it-save-money)).

## The results

<p align="center">
<a href="benchmarks/osworld.csv"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/osworld-dark.svg"><img src="docs/pictures/osworld-light.svg" width="49%" alt="OSWorld by app, seconds a task at both speeds. Ubuntu itself gains most, 2.8x, and Chrome least, 1.4x. The score is 72.0% at normal speed and 72.2% with Timechamber."></picture></a>
<a href="benchmarks/sentinelbench.csv"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/sentinelbench-dark.svg"><img src="docs/pictures/sentinelbench-light.svg" width="49%" alt="SentinelBench by website, seconds a task at both speeds. Email gains most, 6.9x, and music least, 1.5x. 55 tasks passed at normal speed and 58 with Timechamber."></picture></a>
<br><sub>Click a chart to look up every single task.</sub>
</p>

In both, a live AI ([Holo4-35B](https://huggingface.co/Hcompany), asked over the internet) decided every step, once at each speed. All
benchmarks here were run with Timechamber's first version, on virtax 0.1.23. A leap has become about twice as cheap since.

### Where the time goes: the AI thinks as long as before

<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/pictures/thinking-dark.svg">
<img src="docs/pictures/thinking-light.svg" width="100%" alt="Seconds a task. OSWorld: the AI thinks 37 s at normal speed and 39 s with Timechamber, everything else shrinks from 148 s to 68 s. SentinelBench: 124 s and 119 s of thinking, everything else shrinks from 261 s to 38 s.">
</picture>

Thinking happens outside the machine, so it is waited for in real time. On SentinelBench it is three quarters of what is left.

### All results in one table

| | Normal speed | Timechamber | Faster | Result |
|---|---|---|---|---|
| [OSWorld](docs/benchmarks.md#osworld), 360 office tasks | 185 s a task | **106 s** | **1.7x** | score 72.0% and 72.2% |
| [SentinelBench](docs/benchmarks.md#sentinelbench), 99 tasks of watching websites | 385 s a task | **156 s** | **2.5x** | 55 and 58 passed |
| [Lab robot](docs/benchmarks.md#lab-robot), a one-hour experiment | 61 min | **84 s** | **44x** | all 532 steps done |
| [Lab robot](docs/benchmarks.md#lab-robot), a one-day experiment | 25 hours* | **29 min** | **53x** | all 322 steps done |
| [Lab robot](docs/benchmarks.md#lab-robot), a four-day experiment | 97 hours* | **90 min** | **65x** | all 510 steps done |

\* By the robot's own clock. There is no AI in the robot's rows: its own software follows a published experiment, with the
maker's simulator in place of the motors.

### All other numbers

| What | Measured |
|---|---|
| A leap, from one timer to the next | 71 µs with one processor, 97 µs with two, 152 µs for two machines with one time |
| The same in our first version | 157 µs and 190 µs |
| An idle hour | 3.1 s, about 1,150 times as fast |
| A two-day wait, by the machine's own clock | 172,800.001 s |
| A question to a real website, and a minute's sleep after it that is skipped | 0.12 s longer than the question alone, in the middle of 128 websites |
| The change to virtax | 4,428 lines in 12 new files, 884 lines in 45 of virtax's own, and 4,051 lines of tests |
| Changes to the machine's programs, its kernel or KVM | none |
| Tests of the rules by themselves | 85. All 543 small changes to the rules make one of them fail |
| Tasks that took longer | 25 of 358 and 7 of 99. In 28 of these 32 the AI took more steps that time |

## How it works

<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/pictures/fold-dark.svg">
<img src="docs/pictures/fold-light.svg" width="100%" alt="A sketch of a machine's time. Its own clock counts work, long waits and a question to the internet. On the world's clock the work and the wait for the answer are as long as before, and every other wait is gone.">
</picture>

For every machine, virtax starts one program on the server, the monitor. Timechamber is a change to that program, and to those that
pass the command on to it.

1. **Look.** KVM counts what each processor does. When all of them seem to sleep, they are held for a moment.
2. **Ask.** Does anything but time keep the machine? An interrupt on its way, a disk, an answer from the internet, another machine?
   Then it is let go.
3. **Leap.** If not, all of its clocks move to its next timer at once. The timer goes off, and the work goes on.

[How it works in full, with its limits](docs/how-it-works.md)

### One leap, step by step

```mermaid
flowchart LR
    look("Look<br/>at KVM's counts") -- "all processors sleep" --> hold("Hold them all")
    hold --> ask{"Is anything<br/>but time<br/>awaited?"}
    ask -- "no" --> leap("Leap<br/>all clocks to<br/>the next timer")
    ask -- "yes: an interrupt, a disk,<br/>an answer from outside" --> go("Let go")
    leap --> go
    go --> look
    go ~~~ room["GitHub's buttons<br/>go here"]
    style leap fill:#257de0,stroke:#257de0,color:#ffffff
    style room fill:none,stroke:none,color:transparent
    style ask fill:#d9591a,stroke:#d9591a,color:#ffffff
```

### Several machines, one time

`vx machine skip ONE TWO THREE` lets machines that work together share one time. If a web server asks its database, or three
machines elect a leader, none of them may run ahead. They leap together, and only when all of them rest and nothing is under way
between them. A machine with nothing to do stays asleep through the others' leaps, so each leap costs only those that have work.

### What was hard about it

- **A machine has many clocks, and they must never disagree.** Each processor has a counter and a timer of its own, KVM keeps one more
  clock, and there are an ACPI timer, a battery clock and the date. All move by the same step while no processor runs, and each
  processor's own thread moves its processor ([`Clocks::shift`](virtax/clocks.rs#L814-L850), [`Errands`](virtax/clocks.rs#L64-L72)).
- **"Does nothing" is not "waits for nothing".** Between a disk's answer and the interrupt that tells of it lie a few microseconds in
  which the machine looks idle and nothing is open. We made that gap longer on purpose: without the rule for it, a file that takes
  0.15 s took 46 s by the machine's own clock ([`Control::stop`](virtax/chamber.rs#L256-L298), [`rests_until`](virtax/leap.rs#L23-L35)).
- **The internet answers in real time.** Skip a second while a question is out, and the machine gives up before the answer can come. So
  every conversation is followed by the ports, flags, numbers and lengths of its packets, never by what they say: answers in parts,
  from far away, over lines that were hung up halfway ([`Talk`](virtax/talk.rs#L281-L302)).
- **Over HTTPS nobody can read what is a question and what is an answer.** Servers and browsers say a lot that is neither: tickets for the
  next time, settings, "go on". As long as that was taken for the answer, 27 of 309 questions to real websites ran into their time limit.
  How long each piece is and when it comes gives it away ([`is_answer`](virtax/sealed.rs#L313-L338)).
- **Several machines cannot be stopped at the same instant.** While one is looked at, another may just be sending it something. So each
  says what it ever sent and got, and only if the sums agree is nothing under way. Every order in which this can happen was walked
  through ([`Leader`](virtax/group.rs#L107-L113)).
- **virtax has its own hands on the machine.** It may pause, save or move it in the middle of a skip, or give it another processor. It
  gets the machine at once, and the machine's date stays as far ahead as it was ([`Chamber::let_go`](virtax/chamber.rs#L905-L910)). A
  machine that was moved between two servers 60 times in the middle of a skip stood still for 28 ms, against 25 ms without one.
- **It must never leave a machine standing.** If whoever controls the time crashes, or a monitor is killed, every machine goes on by
  itself in ordinary time ([`Control::part`](virtax/chamber.rs#L481-L491)).
- **Speed is all in the leap.** A year has about 380 million of them. Processors are watched without being stopped, and read and moved by
  their own threads at the same time: 71 µs from timer to timer instead of 157 µs in our first version.

## Does it skip anything it must not?

<p align="center">
<a href="prove/README.md"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/rounds-dark.svg"><img src="docs/pictures/rounds-light.svg" width="100%" alt="6,112 of 6,112 random rounds were right with every wait skipped, and 30 of 30 faults built in on purpose were noticed."></picture></a>
</p>

[`prove/`](prove) tries to catch it. In every round, machines nap, ask servers outside and each other, write files and do sums, all at
random and all at once, with every wait skipped. Then everything is checked by the machines' own clocks.

| What lived | Rounds right | Questions answered | Callers served | A clock went back | Runs |
|---|---|---|---|---|---|
| One machine, with 1, 2 or 4 processors | **3,311 of 3,311** | 55,961 of 55,961 | 40,129 of 40,129 | 0 times in 46,032,282 looks | [#19](https://github.com/creative-coder-2006/timechamber/actions/runs/52635882741) [#20](https://github.com/creative-coder-2006/timechamber/actions/runs/52635980455) [#26](https://github.com/creative-coder-2006/timechamber/actions/runs/52655438371) [#28](https://github.com/creative-coder-2006/timechamber/actions/runs/52662245794) [#30](https://github.com/creative-coder-2006/timechamber/actions/runs/52671806438) |
| One machine, and the world is 150 ms away | **981 of 981** | 16,257 of 16,257 | 10,566 of 10,566 | 0 times in 12,175,096 looks | [#19](https://github.com/creative-coder-2006/timechamber/actions/runs/52635882741) [#20](https://github.com/creative-coder-2006/timechamber/actions/runs/52635980455) [#26](https://github.com/creative-coder-2006/timechamber/actions/runs/52655438371) [#28](https://github.com/creative-coder-2006/timechamber/actions/runs/52662245794) [#30](https://github.com/creative-coder-2006/timechamber/actions/runs/52671806438) |
| One machine that boots a whole Debian through firmware | **50 of 50** | 848 of 848 | 812 of 812 | 0 times in 748,384 looks | [#30](https://github.com/creative-coder-2006/timechamber/actions/runs/52671806438) |
| Three machines with one time | **779 of 779** | 54,521 of 54,521 | 13,887 of 13,887 | 0 times in 1,372,657 looks | [#19](https://github.com/creative-coder-2006/timechamber/actions/runs/52635882741) [#20](https://github.com/creative-coder-2006/timechamber/actions/runs/52635980455) [#26](https://github.com/creative-coder-2006/timechamber/actions/runs/52655438371) [#28](https://github.com/creative-coder-2006/timechamber/actions/runs/52662245794) [#30](https://github.com/creative-coder-2006/timechamber/actions/runs/52671806438) |
| Two machines with one time, on a slow net | **991 of 991** | 46,028 of 46,028 | 25,033 of 25,033 | 0 times in 2,295,464 looks | [#19](https://github.com/creative-coder-2006/timechamber/actions/runs/52635882741) [#20](https://github.com/creative-coder-2006/timechamber/actions/runs/52635980455) [#26](https://github.com/creative-coder-2006/timechamber/actions/runs/52655438371) [#28](https://github.com/creative-coder-2006/timechamber/actions/runs/52662245794) [#30](https://github.com/creative-coder-2006/timechamber/actions/runs/52671806438) |
| All of these for a night | **2,376 of 2,376** | 70,224 of 70,224 | 33,700 of 33,700 | 0 times in 15,412,548 looks | [rented](benchmarks/said/rented.txt) |

**Every number leads to its run.** What each run said at its end is in [`benchmarks/said/`](benchmarks/said), word for word, and the tables are
made from that. From run 33 on, the runs say it on their own pages too, for everybody to compare.

**The crosses matter as much as the squares.** Each stands for a fault that we built into the monitor on purpose, one at a time, such as
"one processor's counter is not moved with the others". Real machines lived with it, and the tests had to notice. **30 of 30 faults were noticed** ([#19](https://github.com/creative-coder-2006/timechamber/actions/runs/52635882741)).

### The internet, checked against the truth

To see whether it guesses right, a real Chrome opened 136 websites and wrote down its own keys. With these every conversation could be read
afterwards and compared. **All 41,788 questions were waited for until their answer came.** The comparison also showed three mistakes that no
other test had found, and all are mended ([how it works](prove/README.md#what-it-guesses-against-the-truth)).

### Real programs, unchanged

| Program | What it went through | How it went | Runs |
|---|---|---|---|
| **PostgreSQL**, and a shop on another machine | its machine was cut off 1,400 times at a random moment | of 17,036 confirmed orders **none is missing** | [#19](https://github.com/creative-coder-2006/timechamber/actions/runs/52635882741) [#20](https://github.com/creative-coder-2006/timechamber/actions/runs/52635980455) [#26](https://github.com/creative-coder-2006/timechamber/actions/runs/52655438371) [#28](https://github.com/creative-coder-2006/timechamber/actions/runs/52662245794) [#30](https://github.com/creative-coder-2006/timechamber/actions/runs/52671806438) |
| **etcd**, three machines | 60 minutes in 440 s | 0 elections: **the leader stayed the leader** | [#30](https://github.com/creative-coder-2006/timechamber/actions/runs/52671806438) |
| **cron**, and **Redis** on another machine | 1,440 minutes in 779 s | **1,440 runs, each on its minute**; of 300 keys 0 went early and 0 late | [#30](https://github.com/creative-coder-2006/timechamber/actions/runs/52671806438) |
| **curl**, and 132 well-known websites | 934 questions over HTTP/1.1, 2 and 3 from 3 servers, each with a limit of 10 s by the machine's own clock | **931 came in time**. Of the same questions in ordinary time, 932 did | [rented](benchmarks/said/rented.txt) |
| **A web server with a database**, and a diary | 30 days in 0.6 hours | **720 hours in the diary**; 4,320 questions over one connection, 0 answered wrong; the date is right to 1.1 s | [rented](benchmarks/said/rented.txt) |

### Every way that things can go

The rules that decide know nothing of KVM or sockets, so they can be tested to the end. For small groups of machines, every order in
which processors, network cards, packets and the monitors' own words can take turns was walked through: 45 million states, and in none
was time skipped that somebody needed. Twenty rules broken on purpose were noticed there too, and so was each of 543 small changes to
the code that decides.

virtax has tests of its own, too. Of those for all that is changed, its clients included, 2,078 pass on GitHub's servers with the change in ([#28](https://github.com/creative-coder-2006/timechamber/actions/runs/52662245794)). 1 fails there with it and without it, and 197 need more than such a server has.

[How all of this is tested, and what it does not show](prove/README.md)

### Found in virtax on the way

So many rounds also found something in virtax itself: after some 19,000 commands in one machine, one of them is lost. It comes from h2,
the HTTP/2 library that virtax's parts talk through, which keeps a count that only ever goes up. [How that happens, a program that shows
it in a second, and a small patch that mends it](found/README.md). Reported to virtax as [issue 3096](https://github.com/boxd-sh/virtax/issues/3096).

## Try it

**What it takes:** a server of your own to try things out on, not one that others rely on. x86-64, KVM, `sudo` without a password, and
Linux 6.17 or newer.

```sh
curl -fsSL https://github.com/creative-coder-2006/timechamber/releases/latest/download/try.sh | bash
```

That installs virtax 0.1.26 if it is not there, puts four of its programs in place with Timechamber in them, starts a machine and has it
sleep for an hour. On an empty server all of it took 73 seconds, the hour included. Then:

```sh
vx machine skip $machine --for 1d              # a day of its life
vx machine skip $machine -- sleep 3600         # as long as a command runs in it
vx machine skip $web $database $cache          # with one time for all three, until ctrl-c
vx machine skip --help
```

`sudo tools/install.sh undo` puts virtax's own programs back.

### From Python, TypeScript or Rust

What trains or tests an AI is a program, not a shell. So virtax's own clients can skip, too:

```sh
pip install "https://github.com/creative-coder-2006/timechamber/releases/latest/download/virtax-0.1.26+timechamber-py3-none-any.whl"
```

```python
from datetime import timedelta
import virtax

with virtax.Client() as client:
    client.machine.skip(machine, length=timedelta(days=1))     # a day of its life
    with client.machine.skipping(web, database, cache):        # for as long as the block lasts
        run_the_tests()
```

This is virtax's own package with these two calls more. Its TypeScript and Rust clients have them as well, in [the patch](virtax/0.1.26.patch).

### Build it yourself

```sh
git clone https://github.com/creative-coder-2006/timechamber && cd timechamber
tools/virtax.sh && . ~/virtax/env      # only if virtax is not on the server yet
tools/build.sh                         # needs git, curl, gcc, make and rustup's cargo; a quarter of an hour
sudo tools/install.sh
```

[`timechamber.py`](timechamber.py) does the same from Python, straight at the monitor, and can also hold a machine's time still.

## What is new here

Everything in this repository was made for the virtax holiday hackathon by team "sudo make me win", from 27 December 2026 on. What sets
it apart:

- **A live AI goes on working while the machine's waits are skipped, with the internet on.** That is what the network rule is for.
- **One clock for whole machines, and for several of them.** [AgentEnv](https://www.agentenvframework.com/docs/environments/virtual-clock) by
  Scale AI gives a set of apps for training agents a virtual clock too, but its app servers need code to follow it. Here programs need
  nothing.
- **It is a command of virtax's own**, and goes the way that every other one goes: from `vx`, or from virtax's clients for Python, TypeScript and
  Rust, through the control plane and the worker to the monitor.
- **It works from outside.** [libfaketime](https://github.com/wolfcw/libfaketime) tells single programs another time from inside, and programs
  that ask the kernel themselves, such as those written in Go, get past it.
- **Measured with a live AI**, on two public benchmarks, task by task at both speeds.

## Limits

- For virtax **0.1.26**, on x86-64. [For 0.1.27](https://github.com/creative-coder-2006/timechamber/tree/virtax-0.1.27), which came out on
  30 December, there is a branch that passes the same tests ([#29](https://github.com/creative-coder-2006/timechamber/actions/runs/52665666973)).
- The machine's date runs ahead of the world's.
- Machines that share one time have to be on one server.
- What never rests gains nothing.
- While a machine's waits are skipped, up to two of the server's processors are busy with it, and fewer once others need them.

[All limits](docs/how-it-works.md#limits)

## Find your way around

| Where | What |
|---|---|
| [`virtax/`](virtax) | the change to virtax: one patch, and the files it adds, to read |
| [`prove/`](prove) | the tests that try to catch it |
| [`found/`](found) | something in virtax that they found on the way, with its cause and a patch |
| [`benchmarks/`](benchmarks) | every record, and what each run said. The tables and pictures on this page are made from them, and GitHub checks that they agree |
| [`docs/`](docs) | [how it works](docs/how-it-works.md) and [the benchmarks](docs/benchmarks.md) in full |
| [`tools/`](tools) | build it, install it, take it off again |
| [`timechamber.py`](timechamber.py) | the same from Python |

**Licences.** Our own programs are under [Apache 2.0](LICENSE). Everything in [`virtax/`](virtax), and the patch in
[`found/`](found), is a change to boxd's virtax, so virtax's own licence applies to it: [PolyForm Noncommercial, with the Virtax Small
Company Exception](virtax/LICENSE.md).
