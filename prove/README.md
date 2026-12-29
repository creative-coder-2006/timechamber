# Trying to catch it

Timechamber may skip waits and nothing else. `prove.py` tries to catch it doing more.

A virtax machine lives random stretches of a computer's life. In each round, four threads nap, ask a server outside, write
files and do sums, all at once and 36 steps in all, while a fifth looks at the clocks from every processor in turn
([`trip.py`](trip.py)). Its waits are skipped meanwhile. Then [`judge.py`](judge.py) looks at what the machine noted:

- Every nap was as long as it should be by the machine's own clocks: never more than 1 ms short, never half a second long.
- Every question to the server outside got its answer, at the right time. The server ([`outside.py`](outside.py)) waits in
  real time, and the machine gives up 2 s later than that. A wait that is skipped wrongly ends in "timed out".
- Every file and every sum is right.
- No clock went back, on whatever processor it was read, and the date kept step with the stopwatch.

Would it notice a mistake? To find out, the rule for the network is switched off (`--deaf`) and the same kind of rounds are
run again. **The test only passes if it finds fault with every one of them.**

<picture>
<source media="(prefers-color-scheme: dark)" srcset="../docs/pictures/rounds-dark.svg">
<img src="../docs/pictures/rounds-light.svg" width="100%" alt="300 of 300 rounds were right with every wait skipped, and 0 of 48 with the network rule switched off">
</picture>

Every round that is counted here is in [`rounds.csv`](../benchmarks/rounds.csv), server by server.

## The first rounds of this version

29 December 2026, on one rented server (8 virtual processors, AMD EPYC), several machines side by side. The server outside
was another one.

| Machine | Rounds right | Questions answered | A clock went back | Lived | Took | Naps late, middle and most |
|---|---|---|---|---|---|---|
| 1 processor | **40 of 40** | 328 of 328 | 0 times in 15,030 looks | 2,261 s | 201 s | 0.12 ms, 5.3 ms |
| 2 processors | **40 of 40** | 355 of 355 | 0 times in 33,780 looks | 2,547 s | 224 s | 0.14 ms, 7.9 ms |
| 4 processors | **40 of 40** | 318 of 318 | 0 times in 67,380 looks | 2,547 s | 236 s | 0.16 ms, 18.7 ms |
| 2 processors, network rule off | **0 of 10** | 23 of 77 | 0 times in 9,312 looks | 701 s | 10 s | 0.13 ms, 65.7 ms |
| 2 processors, without Timechamber | 2 of 2 | 14 of 14 | 0 times in 2,202 looks | 167 s | 168 s | 0.20 ms, 5.3 ms |

## On GitHub's servers

Every change is tried on 12 fresh servers, with virtax 0.1.26 and 0.1.23, on 1, 2 and 4 processors: 25 rounds on each with
every wait skipped, and 4 with the network rule switched off. Here a second virtax machine plays the server outside. A
server only passes with 25 of 25 and 0 of 4. [The first run of both releases](https://github.com/creative-coder-2006/timechamber/actions/runs/52507789253): **300 of 300, and 0 of 48**.
In the 300 rounds, 2,580 of 2,580 questions were answered, and no clock went back in 312,859 looks.
[All runs](https://github.com/creative-coder-2006/timechamber/actions/workflows/prove.yml).

## Run it

On a server where Timechamber is installed (see [the README](../README.md#try-it)):

```sh
prove/prove.py --rounds 20
prove/prove.py --rounds 4 --deaf
```

It makes a network and two machines, one of which plays the world outside, and removes them afterwards.

## What this does not show

The programs are small and random. The live AI in [the benchmarks](../docs/benchmarks.md) is the test with real ones. No
round pauses, captures or moves the machine, and all of them ran on servers that are virtual machines themselves.
