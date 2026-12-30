# Found in virtax on the way: after some 19,000 commands, one is lost

Our tests give virtax machines far more commands than anybody would by hand. After some 19,000 in one machine, `vx machine exec` fails
once, and whatever else is open in that machine then breaks off with it, such as a shell:

```
error: the machine's worker, or init in the machine, does not answer
```

The next command works again. virtax 0.1.26 does this as boxd makes it, without Timechamber and with nothing skipped:

| 400,002 commands in one machine, three at a time | Lost |
|---|---|
| virtax 0.1.26 as it is | **54** |
| virtax 0.1.26 with [this small patch](newer-h2.patch) | **0** |

[`prove/lost.py`](../prove/lost.py) shows it in four minutes. It is
reported to virtax as [issue 3096](https://github.com/boxd-sh/virtax/issues/3096).

## Why

virtax's parts talk to each other through h2, a library for HTTP/2.

1. `vx` also tells a command that nothing more will be typed: 9 bytes. If the command is quick, they often get into the machine when it
   is over, and nobody reads them any more.
2. h2 throws them away, but goes on counting them among the small pieces that the connection holds, as 247 bytes each. A piece is only
   taken off that count when somebody reads it.
3. After 2,122 of them the count is over half a megabyte. h2, in the machine's init, takes the monitor for an attacker and hangs up:
   `too_many_data_frames`. Everything that is open on the connection breaks off.

[`late/`](late) shows the same without virtax, in a second:

```console
$ cargo run --release
after 2122 requests, each with one piece of 9 bytes too late, the server goes away: "too_many_data_frames"
```

## What helps

h2's authors mended this on 27 November 2026 ([hyperium/h2#1016](https://github.com/hyperium/h2/pull/1016)). No release has it yet: the
newest is 0.4.21, of 24 November, and virtax 0.1.26 and 0.1.27 are built with 0.4.20. The [patch](newer-h2.patch) has virtax take h2
from its authors' repository, as it was that day, and changes nothing else. The init that runs in the machines has to be built again with
it too, as virtax's own release build does.

## Another count, seen full once

h2 0.4.20 also counts what it refuses because the call is over, and hangs up at 1,024. After four and a half hours of our tests, virtax's
control plane did that to its worker (`locally-reset streams reached limit (1024)` in its log), and in that second a command broke off that
had been running in a machine. That connection carries the calls to all machines of the worker. h2 0.4.21 and the patch remember far more
of the calls that are over, so that there is much less to refuse ([#1011](https://github.com/hyperium/h2/pull/1011)).

## Not in Timechamber

Timechamber's download does not have this patch, because it changes virtax only where its own command needs it. The patch is a change to
virtax, so [virtax's licence](../virtax/LICENSE.md) applies to it.
