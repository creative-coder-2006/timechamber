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

A test that always says yes proves nothing. So the same rounds are run with the rule for the network switched off
(`--deaf`), and **the test only passes if it notices that in every round**.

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

Since then every change is tried on fresh servers of GitHub's: [the runs](../../../actions/workflows/prove.yml).

## Run it

On a server where Timechamber is installed (see [the README](../README.md#try-it)):

```sh
sudo -E env "PATH=$PATH" prove/prove.py --rounds 20
sudo -E env "PATH=$PATH" prove/prove.py --rounds 4 --deaf
```

It makes a network and two machines, one of which plays the world outside, and removes them afterwards.

## What this does not show

The programs are small and random. The live AI in [the benchmarks](../docs/benchmarks.md) is the test with real ones. No
round pauses, captures or moves the machine, and all of them ran on servers that are virtual machines themselves.
