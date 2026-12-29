# How it works

virtax runs each machine in a process of its own, the monitor `virtax-vmm`. Timechamber is a patch to that program: four new
files of 1,200 lines in all, tests included, and about 85 lines of hooks in six of virtax's own. Nothing changes in the machine, in its kernel or in KVM.

## One leap

A computer that waits does nothing until its next timer goes off. So that wait can be left out, if every clock in the
machine moves by the same amount. While a machine is let live a span of its time ([`chamber.rs`](../virtax/chamber.rs)):

1. **Look.** Every 25 µs: did any processor use processor time since the last look? If so, let it work.
2. **Hold.** None did, so all processors are stopped for a moment.
3. **Ask.** Does every processor really sleep, with no interrupt on its way? Has every disk answered? Has the world
   outside? When do the timers go off?
4. **Leap.** If nothing but time is awaited, the time stamp counter of every processor and KVM's clock move to the next
   timer together, and each timer is set again. If not, nothing moves.
5. **Let go.** The timer goes off at once, and the machine gets on with its work.

Step 4 is decided in [`leap.rs`](../virtax/leap.rs), which knows nothing of KVM and is tested by itself: 200,000 made-up
situations, in none of which a timer is passed over or time goes back.

Work takes as long as it takes: processors run at their usual speed, and only the gaps between their work go.

## The world outside

Somebody outside answers in real time, whatever the machine's clocks say. A machine that has asked a question and is taken
to its next timer meets the question's own time limit, and gives up before the answer can come. So
[`wire.rs`](../virtax/wire.rs) listens to the ports and flags of every packet of the machine, and to nothing it carries:

- While the machine has asked something and no answer has come, **its time runs as everybody's does**.
- Only what the machine itself asks counts. Whoever connects to it waits for it, not it for them.
- After each part of an answer, the next is awaited for 120 ms.
- A question without an answer for 8 s is taken for a connection that is kept open for news, and held up no longer.
  `--patience` sets another limit.
- `--whole-calls` counts a connection as one question until somebody hangs up. That is for a program that calls an AI: the
  server says a few words of its own long before it answers.

This rule is the reason why an AI can work in the machine over the internet while the machine's waits are skipped. The
[tests](../prove) switch it off to see that they notice: then every round fails.

## What happens when something goes wrong

- **Whoever controls the time goes away**, however it ends: the machine goes on by itself, in ordinary time.
- **A clock cannot be read or set:** the machine goes on, and the caller is told.
- **The machine is stopped or stops itself** in the middle: the control ends with it.
- **The control cannot be opened** at the start: the machine runs without one.

## Limits

- **For virtax 0.1.26 and 0.1.23.** Each release needs its own hooks, because the code around them changes. The four files
  are the same for both. From 0.1.26 on, virtax gives each machine one more processor, which the machine is not told of,
  to bring its memory back faster. Its counter has to move with the others, or KVM keeps the machine's clock less well.
- **x86-64 only**, tried on rented AMD servers that are virtual machines themselves. Not tried on bare metal.
- **The machine's clock runs ahead of the world's.** Its internet time service has to be off, or it sets the clock back.
  Whatever compares the machine's date with the world's will notice, such as a certificate that is new or about to expire.
- **Machines that work together do not share one time.** Each counts as the world outside for the others.
- **It costs processor time.** Getting through quiet time takes about one processor. A server gets through more work of
  the waiting kind this way, but not through more work of any other kind.
- **A machine that never rests gains nothing.** A robot's physics simulation kept a processor busy all the time, and took
  as long as before.
- **A connection that is kept busy keeps the machine at normal speed**, as it should. Chromium does this to fetch its own
  updates, so for SentinelBench it was kept from calling outside.
- **Not to be paused, captured or moved by virtax while its time is skipped.** That was not tried.
