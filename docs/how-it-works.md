# How it works

<picture>
<source media="(prefers-color-scheme: dark)" srcset="pictures/fold-dark.svg">
<img src="pictures/fold-light.svg" width="100%" alt="A sketch of a machine's time: work and answers from outside keep their length, every other wait is skipped">
</picture>

For every machine, virtax starts one program on the server: the monitor, `virtax-vmm`. Timechamber is a change to it, and a
smaller one to the worker, the control plane and `vx`, so that it can be asked for like anything else: `vx machine skip`. The
machine, its kernel and KVM stay as they are.

## One leap

A machine at rest has one thing ahead of it: the moment for which it set its next timer. Timechamber takes the machine to that
moment, by turning all of its clocks forward together.

1. **Look.** KVM counts what each processor does, and those counts can be read while the processor runs. As long as they show
   work, nothing is touched ([`Beside::look`](../virtax/clocks.rs#L417-L434)).
2. **Hold.** Once all processors seem to sleep, they are held for a moment ([`Clocks::hold`](../virtax/clocks.rs#L671-L699)).
3. **Ask.** Is there anything but time that the machine waits for? The next section lists all that is asked
   ([`Control::stop`](../virtax/chamber.rs#L256-L298), [`rests_until`](../virtax/leap.rs#L23-L35)).
4. **Leap.** If there is nothing, every clock moves to the next timer: the counter of each processor and its armed timer, KVM's
   own clock, the ACPI timer, the battery clock and the date ([`Clocks::shift`](../virtax/clocks.rs#L816-L852)). Each processor's own
   thread moves its processor, all at the same time.
5. **Let go.** The timer goes off at once, and the machine gets on with its work.

Work takes as long as it takes: processors run at their usual speed, and only the gaps between their work go.

## What a machine may wait for besides time

Each of these keeps a machine in ordinary time until it is over. Each has a test that fails when the rule is taken out.

| It waits for | How that is known |
|---|---|
| an interrupt that is on its way | it stands in the processor's interrupt controller, or in KVM's own notes |
| a disk, or any other device | the machine has laid more requests on the device's ring than it got back |
| itself, to notice an answer | the device's ring has an answer behind the point up to which the machine has looked |
| its network card | the card has not sent all that it was given, or not handed over all that came |
| an answer from outside | see [the world outside](#the-world-outside) |
| another machine of its group | see [several machines with one time](#several-machines-with-one-time) |
| virtax itself | every ten seconds the machine asks the server whether it is still there, and hangs up if no answer comes ([`pings.rs`](../virtax/pings.rs)) |
| a timer that cannot be read exactly | an old kind of timer is armed: then it is waited for |

The order matters, since everything else goes on while a machine is looked at. First whether the card has sent all, then what was
sent and what came, then whether all of that was handed over, and last whether it woke a processor. Asked the other way round,
something could slip through between two questions.

## The world outside

Somebody outside answers in real time, whatever the machine's clocks say. A machine that has asked a question and is taken to its
next timer meets the question's own time limit, and gives up before the answer can come. So every packet is followed by its ports,
flags, numbers and lengths ([`talk.rs`](../virtax/talk.rs), [`wire.rs`](../virtax/wire.rs)). What is said is never looked at:

- **A question keeps the time ordinary until its answer has come.** Questions are connections that the machine opens, what it says
  on them, datagrams, pings, and the search for the card that has an address.
- **An answer may come in parts.** A far server sends a few, and waits to hear that they came before it sends more. TCP marks the
  last of what a sender has to say: as long as that mark is missing, more is on its way. After the mark, a next part is still
  expected for 2 s, plus twice the way there and back, since many websites send the top of a page before they have made the rest. At
  the front pages of 132 of them, asked from four servers, none of 70,650 later parts came more than 0.88 s after the one before.
- **Over HTTPS much of what is said is no question and no answer.** A server hands out tickets for the next time and settles how to speak
  HTTP/2 before it answers, however long that takes, and may be late with that as well. A browser says "go on", and opens lines before it
  needs them. Nobody else can read any of it, but how long each piece is can be seen, and when it comes. That tells nearly all of it from
  questions and answers ([`sealed.rs`](../virtax/sealed.rs)). Only Chrome's housekeeping is known that well, and Chrome is known by its
  first words. What any other program says counts as a question.
- **These guesses are checked against the truth.** A real Chrome opened 136 websites and wrote down its keys, so that all of it could be
  read afterwards. The rule waited for each of its 41,788 questions until the answer came
  ([how that is tested](../prove/README.md#what-it-guesses-against-the-truth)).
- **What is only said once more is no answer.** A packet that seems lost is sent again, and may arrive while the next question is open.
- **Whoever hangs up its own end after a question still waits.** The answer ends when the other side hangs up too.
- **Whoever calls the machine waits for it, not it for them.** But what it sends them has to be confirmed, or it takes the line for
  dead. So that is waited for, and so is a caller that takes no more for now.
- **Names are counted.** Each is asked for by one packet and answered by one, so nothing more is expected once every one has its answer.
- **Nothing is waited for longer than 8 s**, such as a connection that is kept open for news. `--patience` sets another limit. With a
  shorter one the next part of an answer is expected for a quarter of it. A server that is not there at all is tried again and again:
  after the first 8 s each new try is waited for 1 s.
- **`--whole-calls` counts a connection as one question** until somebody hangs up. That is for a program that calls an AI, which may
  begin its answer at once and go on with it seconds later.

This is why a live AI can work in the machine over the internet while the machine's waits are skipped.

## Several machines with one time

`vx machine skip ONE TWO THREE` gives machines one time ([`group.rs`](../virtax/group.rs)). They are only ever moved together, by the
same number of cycles, and only while all of them rest and nothing is under way between them.

- The monitor of the first machine leads. A machine that comes to rest is stopped, and says until when it rests, what it ever sent
  the others and what it got from them.
- If all are stopped, and what was sent is what came, all of them leap to the first timer of any of them.
- A machine goes on when its time has come or something came for it. The others stay stopped, so a leap costs only those that have
  something to do.
- What was sent and what came may differ for good, because a packet was lost. To find out, all are kept stopped for a tenth of a
  second, in which their time stands still, and are asked once more.

The machines have to be on one server, and every one of them needs virtax with Timechamber.

## While virtax does something else with the machine

Pause, hibernate, capture, stop, move: virtax may do any of it in the middle of a skip. It gets the machine at once, whoever skips is
told, and the machine goes on in ordinary time afterwards, or is skipped again, on the other server too. Its date stays as far ahead as
it was, also when it is started again from a captured point. Processors, memory, disks and nets may come and go while the skipping goes on.

## What happens when something goes wrong

- **Whoever controls the time goes away**, however it ends: the machine goes on by itself, in ordinary time.
- **A monitor is killed:** the other machines of its group go on by themselves, and the caller is told.
- **A clock cannot be read or set:** the machine goes on, and the caller is told.
- **The control cannot be opened** at the start: the machine runs without one.

## What a leap costs

Measured on a rented server with an AMD EPYC processor, from one timer to the next, with the machine's own work in between:

| | First version | Now |
|---|---|---|
| a machine with one processor | 157 µs | **71 µs** |
| with two | 190 µs | **97 µs** |
| with four | not measured | **116 µs** |
| two machines with one time | not possible | **152 µs** |
| three machines with one time | not possible | **156 to 187 µs** |

A machine that does nothing still wakes about twelve times a second, for its kernel's housekeeping. That makes an idle day about 80 s.
While time is skipped, a machine with one processor keeps about two of the server's processors busy, because whoever watches it does not
sleep in between. It does as soon as the server has none to spare: the kernel tells if its threads had to wait for a processor. Then a
leap costs about 300 µs, and all machines together get more done. Five Ubuntu desktops at once on a server with eight processors each lived a
minute in 1.7 s, against 2.7 to 3.5 s when whoever watched them never slept.

## Limits

- **For virtax 0.1.26 and 0.1.27 on x86-64.** On ARM virtax builds and works as before, and says that a machine's time cannot be
  controlled. Another release needs its hooks looked at. Tried on servers that are virtual machines themselves,
  rented ones and GitHub's, not on bare metal.
- **Tried with Linux inside:** machines that run a command from an image, and a whole Debian and Ubuntu that boot through firmware. Windows
  has clocks of its own that nobody has tried this with.
- **The machine's date runs ahead of the world's.** Whatever compares the two will notice, such as a certificate that has run out by
  then. A program that sets the clock by the internet has to be off, or it sets the date back.
- **Machines with one time have to be on one server.** Machines elsewhere count as the world outside.
- **It costs processor time.** A server gets through more work of the waiting kind this way, but not through more work of any other
  kind.
- **A machine that never rests gains nothing.** A robot's physics simulation kept a processor busy all the time, and took as long as
  before.
- **A connection that is kept busy keeps the machine at normal speed**, as it should. Chromium does this to fetch its own updates, so
  for SentinelBench it was kept from calling outside.
- **An answer that a server writes in pieces more than 2 s apart** counts as complete too early. `--whole-calls` is for that.
- **What is sealed can only be guessed.** Of 5,096 questions that a browser asked by themselves, 3 would have been waited for no longer than
  about 2 s, because their server had something else to say in between.
- **Of several questions at once on one line** the first answer ends the wait for all, but for 2 s after each part of an answer. A browser
  asks like that, and in one run 6 of 51,203 questions to websites, whose answers took about five seconds, were let go too early for that
  reason. `--whole-calls` is for that, too.
- **Other ways to ask are not known**, such as tunnels that are neither TCP nor UDP.
- **On a server that is overloaded beyond measure** a packet may lie on a machine's net for more than a tenth of a second. Then the
  machine's time may go on before it gets that packet.
- **Memory that virtax has put away on a disk** comes back in real time. A machine that waits for it may see that wait longer than it is.
