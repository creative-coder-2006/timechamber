"""Runs inside a machine: a random stretch of a computer's life, made from a number. Four threads nap, ask a server outside,
write files and do sums, all at once, while a fifth looks at the clocks from every processor. Machines that share one time
ask each other too, and compare their clocks. Notes how long each step took by the machine's own clocks. What it noted is
judged outside, by judge.py.  trip.py SEED CLOCK LONG BAD OUTSIDE:PORT [FELLOW:PORT...]

CLOCK is what the machine counts its time by, tsc or kvm-clock. With LONG 1 there is a nap of hours in it: long enough for
numbers that are too small for long spans to run over. With BAD 1 the line to the world outside is a bad one: then only
what is sent again if it is lost is asked, and it is waited for longer."""
import hashlib, json, os, random, socket, ssl, struct, sys, threading, time, urllib.request

SEED, CLOCK, LONG, BAD, OUTSIDE, FELLOWS = int(sys.argv[1]), sys.argv[2], sys.argv[3] == '1', sys.argv[4] == '1', sys.argv[5], sys.argv[6:]
# How much longer than the server waits whoever asks it waits: a little, and more for what is long or not a question of HTTP.
LIMIT, MORE = (8, 10) if BAD else (2, 5)
PROCESSORS = sorted(os.sched_getaffinity(0))
ANYBODY = ssl.create_default_context()
ANYBODY.check_hostname, ANYBODY.verify_mode = False, ssl.CERT_NONE
with open('/sys/devices/system/clocksource/clocksource0/current_clocksource', 'w') as source:
    source.write(CLOCK)
steps, lock, over, began = [], threading.Lock(), threading.Event(), time.monotonic()
clocks = dict(looks=0, back=0, apart=0)
compared = []


def step(kind, asked, do, word=None):
    went, error = False, None
    a, c, e = time.monotonic(), time.time(), time.thread_time()
    try:
        went = do()
    except Exception as problem:
        error = repr(problem)[:160]
    b, d, f = time.monotonic(), time.time(), time.thread_time()
    with lock:
        steps.append(dict(kind=kind, asked=asked, took=b - a, date=d - c, worked=f - e, at=a - began, ok=went, error=error, word=word))


def nap(seconds):
    time.sleep(seconds)
    return True


def ask(whom, seconds, word, parts=1):
    """The server answers after that many seconds. Whoever skips the wait for one outside runs into the time limit."""
    with urllib.request.urlopen(f'http://{whom}/{seconds:.4f}/{word}/{parts}', timeout=seconds + LIMIT) as answer:
        return answer.read().decode() == str(word)


def send(seconds, word, patience):
    """The same by datagram, as names are asked for. A negative number of seconds is a question that gets no answer."""
    host, port = OUTSIDE.split(':')
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as line:
        line.settimeout(patience)
        line.sendto(f'{seconds:.4f} {word}'.encode(), (host, int(port)))
        try:
            return line.recvfrom(100)[0].decode() == str(word)
        except TimeoutError:
            return seconds < 0


def load(seconds, word, length=300_000):
    """An answer that is too long for a server to send without hearing that its first parts came."""
    with urllib.request.urlopen(f'http://{OUTSIDE}/{seconds:.4f}/{word}/1/{length}', timeout=seconds + MORE) as answer:
        return answer.read().decode() == (str(word) * length)[:length]


def sealed(seconds, word):
    """Over HTTPS. As soon as the line stands a server hands out tickets for the next time, and answers only later."""
    with urllib.request.urlopen(f'https://{OUTSIDE.split(":")[0]}/{seconds:.4f}/{word}', timeout=seconds + LIMIT, context=ANYBODY) as answer:
        return answer.read().decode() == str(word)


def shut(seconds, word):
    """Whoever has said all that it has to say may hang up its own end, and still waits for the answer."""
    host, port = OUTSIDE.split(':')
    with socket.create_connection((host, int(port)), timeout=seconds + MORE) as line:
        line.sendall(f'GET /{seconds:.4f}/{word} HTTP/1.0\r\n\r\n'.encode())
        line.shutdown(socket.SHUT_WR)
        said = b''
        while part := line.recv(4096):
            said += part
    return said.decode().endswith(f'\r\n\r\n{word}')


def ping(number):
    """Not even a server answers that, but its kernel."""
    with socket.socket(socket.AF_INET, socket.SOCK_RAW, socket.IPPROTO_ICMP) as line:
        line.settimeout(5)
        asks = struct.pack('!BBHHH', 8, 0, 0, number, 1)
        total = sum(struct.unpack('!4H', asks))
        line.sendto(struct.pack('!BBHHH', 8, 0, ~(total + (total >> 16)) & 0xffff, number, 1), (OUTSIDE.split(':')[0], 0))
        while True:
            said = line.recv(200)[20:28]
            if struct.unpack('!BBHHH', said)[::3] == (0, number):
                return True


def compare(whom):
    """What a machine's stopwatch says, between two looks at our own."""
    a = time.monotonic()
    with urllib.request.urlopen(f'http://{whom}/clock/1', timeout=5) as answer:
        theirs = float(answer.read())
    with lock:
        compared.append(dict(whom=whom, before=a, theirs=theirs, after=time.monotonic()))
    return True


def file(name, data):
    """Written in pieces, each brought to the disk before the next, as a database does it."""
    with open(name, 'wb') as f:
        for at in range(0, len(data), len(data) // 20 + 1):
            f.write(data[at:at + len(data) // 20 + 1])
            f.flush()
            os.fsync(f.fileno())
    with open(name, 'rb', buffering=0) as f:
        os.posix_fadvise(f.fileno(), 0, 0, os.POSIX_FADV_DONTNEED)
        same = f.read(len(data) + 1) == data
    os.unlink(name)
    return same


def sums(data, rounds):
    return hashlib.pbkdf2_hmac('sha256', data, b'salt', rounds) == hashlib.pbkdf2_hmac('sha256', data, b'salt', rounds)


def life(number):
    dice = random.Random(SEED * 100 + number)
    kinds = dict(nap=6, ask=2, sealed=2, parts=1, word=1, load=1, shut=1, ping=1, silence=.4, file=2, sums=2, **(dict(fellow=6, compare=4) if FELLOWS else {}))
    for lost in ('word', 'ping', 'silence') if BAD else ():
        del kinds[lost]
    if LONG and number == 0:
        step('nap', 9000, lambda: nap(9000))
    for _ in range(9):
        kind, word = dice.choices(list(kinds), list(kinds.values()))[0], dice.getrandbits(40)
        soon = dice.choice([0., dice.uniform(.01, .3), dice.uniform(.4, 2.5)]) if not BAD else dice.uniform(.4, 2.5)
        if kind == 'nap':
            seconds = dice.choice([dice.uniform(.001, .05), dice.uniform(.1, 3), dice.uniform(4, 40)])
            step(kind, seconds, lambda: nap(seconds))
        elif kind == 'ask':
            step(kind, soon, lambda: ask(OUTSIDE, soon, word), word)
        elif kind == 'sealed':
            step(kind, soon, lambda: sealed(soon, word), word)
        elif kind == 'parts':
            step(kind, soon, lambda: ask(OUTSIDE, soon, word, 5), word)
        elif kind == 'word':
            step(kind, soon, lambda: send(soon, word, soon + 2))
        elif kind == 'load':
            step(kind, soon, lambda: load(soon, word), word)
        elif kind == 'shut':
            step(kind, soon, lambda: shut(soon, word), word)
        elif kind == 'ping':
            step(kind, 0, lambda: ping(word & 0xffff))
        elif kind == 'silence':
            step(kind, 15, lambda: send(-1, word, 15))
        elif kind == 'fellow':
            whom, seconds = dice.choice(FELLOWS), dice.choice([soon, dice.uniform(3, 60)])
            step(kind, seconds, lambda: ask(whom, seconds, word))
        elif kind == 'compare':
            step(kind, 0, lambda: compare(dice.choice(FELLOWS)))
        elif kind == 'file':
            data = dice.randbytes(dice.randrange(1000, 400_000))
            step(kind, 0, lambda: file(f'/trip-{number}', data))
        else:
            data, rounds = dice.randbytes(64), dice.randrange(2000, 60_000)
            step(kind, 0, lambda: sums(data, rounds))


def watch():
    """No clock may ever go back, on whatever processor it is read, and the date must keep step with the stopwatch."""
    last, gap = time.monotonic(), time.time() - time.monotonic()
    while not over.wait(.15):
        for processor in PROCESSORS:
            os.sched_setaffinity(0, {processor})
            now = time.monotonic()
            clocks['looks'] += 1
            clocks['back'] += now < last
            clocks['apart'] += abs(time.time() - time.monotonic() - gap) > .02
            last = now


watcher = threading.Thread(target=watch)
lives = [threading.Thread(target=life, args=(number,)) for number in range(4)]
watcher.start()
for one in lives:
    one.start()
for one in lives:
    one.join()
over.set()
watcher.join()
with open('/tmp/trip.new', 'w') as f:
    json.dump(dict(seed=SEED, clock=CLOCK, processors=len(PROCESSORS), lived=time.monotonic() - began, clocks=clocks, steps=steps, compared=compared), f)
os.rename('/tmp/trip.new', '/tmp/trip.json')
