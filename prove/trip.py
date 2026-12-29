"""Runs inside the machine: a random stretch of a computer's life, made from a number. Four threads nap, ask a server
outside, write files and do sums, all at once, while a fifth looks at the clocks from every processor. Notes how long each
step took by the machine's own clocks. What it noted is judged outside, by judge.py.  trip.py SEED HOST:PORT"""
import hashlib, json, os, random, sys, threading, time, urllib.request

SEED, OUTSIDE = int(sys.argv[1]), sys.argv[2]
PROCESSORS = sorted(os.sched_getaffinity(0))
steps, lock, over, began = [], threading.Lock(), threading.Event(), time.monotonic()
clocks = dict(looks=0, back=0, apart=0)


def step(kind, asked, do):
    went, error = False, None
    a, c = time.monotonic(), time.time()
    try:
        went = do()
    except Exception as e:
        error = repr(e)[:160]
    b, d = time.monotonic(), time.time()
    with lock:
        steps.append(dict(kind=kind, asked=asked, took=b - a, date=d - c, at=a - began, ok=went, error=error))


def nap(seconds):
    time.sleep(seconds)
    return True


def ask(seconds, word):
    """The server answers after that many real seconds. Whoever skips the wait for it runs into the time limit."""
    with urllib.request.urlopen(f'http://{OUTSIDE}/{seconds:.4f}/{word}', timeout=seconds + 2) as answer:
        return answer.read().decode() == str(word)


def file(name, data):
    with open(name, 'wb') as f:
        f.write(data)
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
    for _ in range(9):
        kind = dice.choices(['nap', 'ask', 'file', 'sums'], [6, 3, 2, 2])[0]
        if kind == 'nap':
            seconds = dice.choice([dice.uniform(.001, .05), dice.uniform(.1, 3), dice.uniform(4, 40)])
            step(kind, seconds, lambda: nap(seconds))
        elif kind == 'ask':
            seconds, word = dice.choice([0., dice.uniform(.01, .3), dice.uniform(.4, 2.5)]), dice.getrandbits(40)
            step(kind, seconds, lambda: ask(seconds, word))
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
    json.dump(dict(seed=SEED, processors=len(PROCESSORS), lived=time.monotonic() - began, clocks=clocks, steps=steps), f)
os.rename('/tmp/trip.new', '/tmp/trip.json')
