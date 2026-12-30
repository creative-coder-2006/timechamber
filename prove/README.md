# Trying to catch it

Timechamber may skip waits and nothing else. Everything here tries to catch it doing more, and each test has to prove that it would
notice.

| | What it does | Would it notice? |
|---|---|---|
| [Random rounds](#random-rounds) | machines live random stretches of a computer's life | a monitor with one fault in it at a time: [`faults.py`](faults.py) |
| [What virtax does meanwhile](#what-virtax-does-meanwhile) | pause, hibernate, capture, resize, plug, killed monitors, a server with too much to do | the same |
| [virtax's own clients](#virtaxs-own-clients) | skipping from a program, in Python, TypeScript and Rust | |
| [virtax's own checks](#virtaxs-own-checks) | its tests, and what it asks of whoever changes it, on ARM, macOS and Windows as well | |
| [What it guesses](#what-it-guesses-against-the-truth) | a real Chrome opens real websites, and its own keys show what was really said | the rule of version 1.0 let go of 41 questions there |
| [Real programs](#real-programs) | PostgreSQL, etcd, cron, Redis, and a machine that lives for a year | |
| [The rules by themselves](#the-rules-by-themselves) | every state that a small group of machines can get into | every rule changed in every small way there is: [`alter.py`](alter.py) |

[Every push runs it](https://github.com/creative-coder-2006/timechamber/actions/workflows/prove.yml) on fresh servers of GitHub's, all but
what was done on rented ones: moving a machine between two servers, asking 132 websites by curl, the first five sittings of Chrome's, and the
whole year. On GitHub's a machine lives for ten days. What each run said at its end is kept word for word in
[`benchmarks/said/`](../benchmarks/said), and what the tests said of version 1.0 in [`said/1.0/`](../benchmarks/said/1.0).

## Random rounds

[`prove.py`](prove.py) starts virtax machines and skips every wait of theirs. In each, four threads nap, ask, write files and do sums,
all at once and 36 steps in all, while a fifth looks at the clocks from every processor in turn ([`trip.py`](trip.py)). Another
machine, whose time nobody touches, plays the world outside ([`outside.py`](outside.py)). It answers after as many real seconds as it
is asked to, and calls the machines itself now and then. Whoever skips goes away in the middle of it, or makes the time stand still
for a while.

Then [`judge.py`](judge.py) looks at what each machine noted, by its own clocks:

- Every nap was as long as it should be: never more than 1 ms short, never a quarter of a second long.
- Every question got its answer, whole and at the right time: over connections, over HTTPS, by datagram, in parts, over a line that
  was hung up halfway, and by ping. Whoever skips the wait for one runs into its time limit.
- Whoever called the machine from outside was served.
- Every file and every sum is right, and a file took no longer than in ordinary time.
- No clock went back, on whatever processor it was read, and the date kept step with the stopwatch.
- The machine lived exactly as long as it was let live.

Machines that share one time ask each other as well, and compare their clocks: one number must do for how far they are apart, from
the first comparison to the last.

```sh
prove/prove.py --rounds 20 --processors 2
prove/prove.py --rounds 20 --machines 3               # with one time for all three
prove/prove.py --rounds 20 --far 150                  # the world outside is 150 ms away
prove/prove.py --rounds 20 --bad 1                    # of 100 packets one is lost, one comes twice, some out of order
prove/prove.py --rounds 20 --machines 2 --slow-net 5  # what they say to each other takes 5 ms longer
prove/prove.py --rounds 20 --system                   # a machine that boots a whole Debian through firmware
prove/prove.py --rounds 2 --normal                    # without Timechamber, to see that the test itself is fair
```

virtax has two kinds of machines. One runs a command from the files of an image, with virtax's own init. The other boots whatever
system is on its disk through firmware, as an AI's desktop computer does, and nothing of virtax's runs in it. `--system` tries that kind:
a Debian as Debian itself hands it out, with all of its own timers. It counts its time by the ACPI timer in some rounds, which the other
kind never does.

The world outside may stand still itself for a moment, because its server has other things to do. It notes that, and a round that went
wrong while it did is lived once more. How often that was is said at the end, too.

One round was called wrong at first and was not: a file took 0.387 s in it instead of 0.018 s, on one of GitHub's servers.
[`files.py`](files.py) then timed 40,000 files on five such servers with nothing skipped, and 40,000 with every wait skipped. The disks of
these servers have such moments by themselves: a file took 0.368 s at most with nothing skipped, and 0.226 s with every wait skipped. So
now the quickest of three files counts, and the run with that round in it is not in the records.

After some 19,000 commands in a machine, virtax's line to it breaks, and the command that is under way fails. That is so without
Timechamber too: [`lost.py`](lost.py) shows it on virtax as boxd makes it, and [here is why](../found/README.md). A round takes about 50
commands, so a long run gets there, and gives a lost one once more. How often that was is said at the end.

## What virtax does meanwhile

[`safe.py`](safe.py) has virtax pause, hibernate, capture and stop a machine in the middle of a skip, and starts it again from the
captured point: for both kinds of machines. It gives the machine processors, memory, a disk and a net, and takes them away again. It kills
the monitor of the machine that leads a group, and of one that follows. And it gives the server far too much to do. After each, the
machine's clocks have to say exactly what they should, and whoever skips has to know if it ended.

[`move.py`](move.py) moves a running machine from one server to another and back, in the middle of a skip. It needs a cluster of two
servers, so it does not run on GitHub. On two rented ones it moved a machine 60 times: all 422 checks were right, and the machine stood
still for 0.027 s in the middle and 0.067 s at most. In 40 moves without a skip it was 0.025 s and 0.063 s. In an earlier run the
cluster's control server once did not answer for five seconds, and virtax held the machine still until it did.

## virtax's own clients

[`client.py`](client.py) skips from Python, as a program does that trains or tests an AI: an hour of one machine's life, two machines for
as long as a command runs in one of them, and one that virtax pauses in the middle. The clocks inside have to agree with what the client
says. [`clients.sh`](clients.sh) runs virtax's own tests of its Python and TypeScript clients with the change in, and those of the Rust client
run along with the rest of virtax's.

## virtax's own checks

virtax's tests of all programs that are changed run with the change in. What fails then is run by itself, and once more without the change.
[`check.sh`](check.sh) takes the steps of virtax's own `./check` that look at what is changed: the format, the lints with every warning an
error, on x86-64 and for ARM, macOS and Windows, the clients' types, and whether what is under Apache 2.0 needs nothing of the rest.

## What it guesses, against the truth

Nobody outside sees what is asked and answered over HTTPS. So [`sealed.rs`](../virtax/sealed.rs) tells questions and answers from
housekeeping by how long each piece is, and when it comes. [`truth.py`](truth.py) checks these guesses: a real Chrome opens real websites,
three times each, and writes down its keys. All that goes by is recorded, opened with these keys, and played through the rule itself once
more ([`truth.rs`](truth.rs)). So it is known for every question whether the rule waited until its answer came, and whether it would have
gone on for its full 8 s if the answer had taken that long.

| | Version 1.0 | Now |
|---|---|---|
| 41,788 questions to 136 websites: waited for until the answer came | 41,747 | **41,788** |
| 5,096 of these were asked by themselves: would have been waited for in full | 4,973 | **5,093** |
| Of the time that the rule waited, for nothing | 43% | **17%** |

37 of these websites served to find the numbers in the rule. The other 99 then showed two things more that it lacked: that a packet may only
be said once more, and how to go on after one that got lost. And from GitHub's servers in America, where some websites are farther away, two
more showed: that a server's last set-up only comes once it has heard the end of the machine's, and that a browser may ask before the
handshake of the older TLS is over. Every push asks 60 websites anew from there.

The random rounds found one thing more, in one of 10,650 of them ([#36](https://github.com/creative-coder-2006/timechamber/actions/runs/52713170357)):
a server that has something else to do first is late with all of this, and what comes late was taken for the answer. Now the world outside
is late on purpose half of the time, and a monitor that makes this mistake is found out within minutes.

What is left is known: several questions at once on one line. Nobody outside can see to which of them an answer belongs, so the first one
ends the wait for all, but for 2 s after each part of an answer. That matters if one of them takes longer, and `--whole-calls` is for that.

## Real programs

[`real.py`](real.py) runs them unchanged, and says what must be true of them afterwards:

- **PostgreSQL**, whose machine is cut off at a random moment, again and again, while a shop in another machine writes orders into it.
  No order that was confirmed may be missing.
- **An etcd cluster** of three machines, whose leader is voted out if it is not heard for two and a half seconds. It has to stay the
  leader.
- **cron and Redis:** a job for every minute, and keys that run out on their day. No minute may be left out, and no key may go early
  or late.
- **A year:** a machine with a diary, a web server and a database, to which virtax does something else after every month.
- **132 well-known websites**, asked by curl over HTTP/2, HTTP/1.1 and, where they speak it, HTTP/3. It gives up after ten seconds by the
  machine's clock, and must not give up on any that answers in ordinary time. Some do not always answer then either, so all are asked
  twice in ordinary time, to compare.

## Faults on purpose

A test that never fails proves nothing. So [`faults.py`](faults.py) builds monitors with one fault in each, such as "one processor's
counter is not moved with the others" or "a ping is no question", and has real machines live with them. The tests have to notice each
one ([what came of each](../benchmarks/faults.csv)). The monitor that people get has none of this in it.

One of them can only be noticed on AMD's processors: on Intel's, KVM sets a machine's timers again by itself.

Some faults need a rare moment to show. Between a disk's answer and the interrupt that tells of it, for example, lie a few microseconds.
There the moment is made longer, and a second monitor with only the longer moment in it has to pass every test.

## The rules by themselves

What decides whether time may be skipped knows nothing of KVM or sockets ([`leap.rs`](../virtax/leap.rs),
[`talk.rs`](../virtax/talk.rs), [`sealed.rs`](../virtax/sealed.rs), [`pings.rs`](../virtax/pings.rs),
[`group.rs`](../virtax/group.rs)), so that it can be tested to the end:

- **Every order in which things can happen** in a group of two or three machines is walked through: processors, cards, frames,
  interrupts and the words of the time controls take turns in every way there is ([`group_tests.rs`](../virtax/group_tests.rs)). In
  each state it is checked that no time was skipped that somebody needed. Twenty rules are broken on purpose, one at a time, and the
  walk has to notice each.
- **The network rule is written down twice**, once as the monitor carries it along and once worked out anew from all that was ever said.
  Both have to agree in 79 million cases ([`talk_tests.rs`](../virtax/talk_tests.rs)). What 25 real websites said before their first
  answer is a test of its own ([`sealed_tests.rs`](../virtax/sealed_tests.rs)).
- **Every rule is changed in every small way** by [`alter.py`](alter.py): each comparison turned round, each number one more, each line
  left out. Each change has to make a test fail.

## What it has caught so far

All of these were ours, and all of them are mended. The ones that only cost time are the reason why the rounds check how fast a machine
lives, too.

| What was wrong | What found it | What came of it |
|---|---|---|
| After virtax's own pause, a machine's date fell back to the server's | [`safe.py`](safe.py) | a date that jumps back by days |
| Nobody noticed that whoever controlled the time was gone, as long as one leap followed the next | random rounds | a machine that nobody has in hand |
| A lost packet was written off by what the machines had said before it could arrive | the walk through all orders | time skipped while something was under way |
| Pings, lines that were hung up halfway, and the later parts of an answer from far away were not waited for | the world outside moved 150 ms away | time limits that ran out, in the very first round |
| What a server says over HTTPS before it answers was taken for the answer, and the top of a page for the page | [132 real websites](real.py) | 27 of 309 answers ran into the time limit |
| The next part of an answer was expected for half a second only | the same websites, asked from three other servers | Facebook pauses for up to 0.9 s in the middle of its page, and curl gave up on it |
| A server with too much to do seemed gone to the machine, because the answer to its own question came too late | a monitor starved on purpose | one of two commands inside machines broke off |
| Machines that talk without a break began to count at different moments, and never agreed | the etcd cluster | no time was skipped at all: safe, but slow |
| A packet that a server only sent once more was taken for its answer | [the truth](truth.py). And most likely the one question of 11,922 that ran into its time limit in a night of rounds | a question that is let go too early |
| The very short questions that a browser asks again and again over HTTP/3 were taken for confirmations | [the truth](truth.py) | 41 of 12,726 questions were not waited for |
| A server that had something else to do was late with the end of its handshake, and that was taken for its answer | random rounds, in one of 10,650 | a question that is let go too early |
| A browser's "go on", and lines that it opens before it needs them, were taken for questions, short answers for housekeeping, and each new try to reach a server that is not there for a new question | a desktop with a browser, and then [the truth](truth.py) | no harm, but 8 s each time |
| Whoever watched a machine come to rest did not sleep, even if others needed the processor | five desktops at once on one server | each took three to four times as long as by itself |
| What a machine waited for the world outside was counted four times too low | the same | only a number that `vx` says |
| Whoever skips is told every second how far the machines are, and the monitor waited until that was heard | a caller that never listened, on purpose, such as `vx` stopped with ctrl-z and left alone | one of two machines with one time stood still until the caller was gone. Now it only misses the news |
| A packet that came between two looks was counted wrongly, and every one after it then cost a tenth of a second | machines that tell each other ten times a second that they are still there | the same |
| virtax's monitor did not build for ARM any more, and three files were not formatted as virtax asks | [virtax's own checks](check.sh) | nothing on x86-64. On ARM there would have been no monitor |

## What this does not show

All servers were virtual machines themselves: nothing here ran on bare metal.
