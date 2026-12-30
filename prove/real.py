#!/usr/bin/env python3
"""Real programs, unchanged, whose waits are skipped with `vx machine skip`, and what must be true of them afterwards.

  prove/real.py database [--rounds 100]   A shop takes orders for days and writes them into PostgreSQL in another machine. The
                                          database's machine is cut off at a random moment, again and again, while time is
                                          skipped. No order that was confirmed may ever be missing.
  prove/real.py cluster [--hours 1]       Three machines are an etcd cluster, whose leader is voted out if it is not heard for
                                          two and a half seconds. It must stay the leader for all of their time.
  prove/real.py calendar [--days 7]       A cron job for every minute, and keys in a Redis on another machine that run out on
                                          their day. Every minute has to come once, and no key may go early or late.
  prove/real.py year [--days 365]         A machine lives for a year: with a diary that cron writes into every hour, a web
                                          server with a database, and one connection to it that is never closed. After every
                                          month virtax does something else with it. No hour and no answer may be missing, the
                                          date has to be right, and nothing may have grown.
  prove/real.py web [--sites 132]         curl asks the front pages of well-known websites, and two services that take three
                                          seconds for their answer, and gives up after ten seconds by the machine's clock. While
                                          waits are skipped it must not give up on any that answers in ordinary time.
"""
import argparse, itertools, json, pathlib, random, subprocess, sys, time

HERE = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent)]
import prove
from prove import IMAGES, fetch, inside, vx
from safe import Clocks, runs



def machine(name, disk, net, *more, memory='1G', cpus='1'):
    return json.loads(vx('machine', 'create', disk, '--name', name, '--cpus', cpus, '--memory', memory, '--net', f'eth0={net}', *more[:more.index('--')] if '--' in more else more, '--wait', '--json', *more[more.index('--'):] if '--' in more else ()))


def address(made):
    return next(device['address'] for device in made['shape']['devices'] if device['kind'] == 'net')


class Skipping:
    """`vx machine skip` for these machines, until it is ended or ends by itself."""

    def __init__(self, *machines, span=None):
        self.asked = subprocess.Popen(['vx', 'machine', 'skip', *machines, *(['--for', span] if span else []), '--json'], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

    def end(self, patience=600):
        """What it says in the end: how long they lived, or why it ended."""
        try:
            said, problem = self.asked.communicate(timeout=patience)
        except subprocess.TimeoutExpired:
            self.asked.kill()
            raise prove.Broken('vx machine skip does not end') from None
        return json.loads(said) if self.asked.returncode == 0 else problem.strip()


def lived(answer):
    return int(answer['lived']) / 1e9, int(answer['took']) / 1e9


# A shop does not wait for an answer for more than a minute. Without that limit it would wait two hours by its own clock, until
# its system asks whether anybody is there, if the database loses its power in the middle of an answer: in ordinary time too.
SHOP = r'''
n=0
while true; do
    n=$((n + 1))
    if timeout 60 psql -h {db} -U postgres -qAt -v ON_ERROR_STOP=1 -c "insert into orders values ($n, now())" 2> /dev/null; then echo $n >> /confirmed; fi
    sleep $(awk -v s=$n 'BEGIN {{ srand(s); print rand() * 40 }}')
done
'''


def database(given, network, keep):
    disk = fetch(IMAGES + 'postgres:17-alpine', 'real-postgres')
    keep(disk=disk)
    second = json.loads(vx('disk', 'copy', disk, '--name', 'real-shop', '--json'))['id']
    vx('disk', 'wait', second)
    db = keep(machine('real-db', disk, network, '--env', 'POSTGRES_HOST_AUTH_METHOD=trust', cpus='2'))
    shop = keep(machine('real-shop', second, network, '--command', 'sleep', '--', '1000000000'))
    ask = lambda query: inside(shop['id'], f'psql -h {address(db)} -U postgres -qAtc "{query}"')

    def answers():
        since = time.monotonic()
        while time.monotonic() - since < 180:
            try:
                return ask('select 1')
            except prove.Broken as error:
                problem = error
                time.sleep(.1)
        # What there is to see of it from outside, for whoever has to find out why.
        seen = [subprocess.run(['timeout', '20', 'vx', 'machine', *words], capture_output=True, text=True) for words in (
            ('list',), ('logs', db['id']), ('exec', db['id'], '--', 'sh', '-c', 'date; ps; df /; cat /proc/net/arp; ls -l /var/lib/postgresql/data | tail -5'), ('exec', shop['id'], '--', 'sh', '-c', 'date; cat /proc/net/arp; ps'))]
        raise prove.Broken(f'the database does not come back: {problem}\n' + '\n'.join((one.stdout + one.stderr)[-1500:] for one in seen))

    answers()
    ask('create table orders (id bigint primary key, at timestamptz)')
    # What the image's own start script has written, such as who may connect, it did not bring to the disk itself.
    inside(db['id'], 'sync')
    inside(shop['id'], f"cat > /shop.sh <<'X'\n{SHOP.format(db=address(db))}\nX\nnohup sh /shop.sh > /dev/null 2>&1 &")
    dice, cuts, told, began = random.Random(given.seed), 0, 0, time.monotonic()
    # By the shop's clock: a machine that is started anew has the server's date again.
    born = int(inside(shop['id'], 'date +%s'))
    for number in range(given.rounds):
        skipping = Skipping(db['id'], shop['id'])
        time.sleep(dice.uniform(.2, 2.5))
        # As if somebody pulled the plug.
        print(f'cut {number + 1}', file=sys.stderr, flush=True)
        vx('machine', 'stop', db['id'], '--force')
        said = skipping.end(10)
        told += isinstance(said, str)
        vx('machine', 'wait', db['id'], 'stopped')
        vx('machine', 'start', db['id'])
        vx('machine', 'wait', db['id'], 'running')
        answers()
        cuts += 1
        missing = inside(shop['id'], f"sort -n /confirmed > /tmp/a; psql -h {address(db)} -U postgres -qAtc 'select id from orders order by id' > /tmp/b; grep -vxFf /tmp/b /tmp/a | head -5 | tr '\\n' ' '")
        if missing.strip():
            return False, f'after cut {cuts} these confirmed orders are missing: {missing}'
    confirmed = int(inside(shop['id'], 'wc -l < /confirmed'))
    hours = (int(inside(shop['id'], 'date +%s')) - born) / 3600
    right = told == cuts and confirmed > given.rounds
    return right, f'{cuts} times cut off in the middle, {confirmed} orders confirmed in {hours:.1f} hours of the shop, none missing; whoever skipped was told {told} times; {time.monotonic() - began:.0f} s here'


def cluster(given, network, keep):
    base = keep(disk=fetch(given.etcd, 'real-etcd'))
    disks = []
    for at in range(3):
        disk = json.loads(vx('disk', 'copy', base, '--name', f'real-etcd-{at}', '--json'))['id']
        vx('disk', 'wait', disk)
        disks.append(disk)
    hosts = [f'{given.addresses}.{120 + at}' for at in range(3)]
    everybody = ','.join(f'n{at}=http://{host}:2380' for at, host in enumerate(hosts))
    made = []
    for at, host in enumerate(hosts):
        made.append(keep(machine(f'real-etcd-{at}', disks[at], f'{network}:{host}', '--command', '/usr/local/bin/etcd', '--',
                                 '--name', f'n{at}', '--data-dir', '/data', '--heartbeat-interval', '500', '--election-timeout', '2500', '--listen-peer-urls', 'http://0.0.0.0:2380', '--listen-client-urls', 'http://0.0.0.0:2379',
                                 '--advertise-client-urls', f'http://{host}:2379', '--initial-advertise-peer-urls', f'http://{host}:2380', '--initial-cluster', everybody)))
    ids = [one['id'] for one in made]
    ctl = lambda at, *words: vx('machine', 'exec', ids[at], '--', '/usr/local/bin/etcdctl', *words)

    def state():
        """Who leads, and how many elections there were."""
        for _ in range(100):
            try:
                said = [json.loads(ctl(at, 'endpoint', 'status', '-w', 'json'))[0]['Status'] for at in range(3)]
                if len({one['leader'] for one in said}) == 1 and said[0]['leader']:
                    return said[0]['leader'], max(int(one['raftTerm']) for one in said)
            except (prove.Broken, ValueError, KeyError):
                pass
            time.sleep(.2)
        raise prove.Broken('the cluster has no leader')

    before = state()
    ctl(0, 'put', 'before', 'x')
    answer = Skipping(*ids, span=f'{given.hours * 60:.0f}m').end(given.hours * 3600)
    if isinstance(answer, str):
        return False, answer
    after = state()
    ctl(1, 'put', 'after', 'x')
    whole = ctl(2, 'get', 'before', '--print-value-only').strip() == 'x' == ctl(0, 'get', 'after', '--print-value-only').strip()
    # One of them by itself: it always waits for the others, who live in ordinary time, and so does it.
    alone = Skipping(ids[0], span='10s').end()
    span, took = lived(answer)
    right = before == after and whole and not isinstance(alone, str)
    return right, (f'{span / 60:.0f} minutes with one time in {took:.0f} s, {span / took:.0f} times as fast: {after[1] - before[1]} elections, the leader {"is still the same" if before[0] == after[0] else "changed"}, '
                   f'{"everything written is there" if whole else "something is missing"}; one of them by itself: {lived(alone)[0] / lived(alone)[1]:.1f} times as fast')


KEYS = r'''
import random, socket, time
line = socket.create_connection(('{redis}', 6379))
def ask(*words):
    line.sendall(b'*%d\r\n' % len(words) + b''.join(b'$%d\r\n%s\r\n' % (len(w), w) for w in (str(w).encode() for w in words)))
    return line.recv(100)
dice, now = random.Random(1), time.time()
due = sorted(now + dice.uniform(60, {span}) for _ in range({keys}))
for at, when in enumerate(due):
    ask('SET', f'key{{at}}', 'x'); ask('PEXPIREAT', f'key{{at}}', int(when * 1000))
early = late = 0
for at, when in enumerate(due):
    time.sleep(max(0, when - .5 - time.time()))
    early += ask('EXISTS', f'key{{at}}') != b':1\r\n'
    time.sleep(max(0, when + .5 - time.time()))
    late += ask('EXISTS', f'key{{at}}') != b':0\r\n'
print(early, late, len(due))
'''


def calendar(given, network, keep):
    disk = keep(disk=fetch(IMAGES + 'python:3.12-alpine', 'real-calendar'))
    made = keep(machine('real-calendar', disk, network, '--', 'sleep', '1000000000'))['id']
    redis = keep(machine('real-redis', keep(disk=fetch(IMAGES + 'redis:7-alpine', 'real-redis')), network, '--', 'redis-server', '--save', '', '--protected-mode', 'no'))
    inside(made, '(echo "* * * * * date +%s >> /minutes" | crontab -; SHELL=/bin/sh crond) > /dev/null 2>&1 < /dev/null')
    code = KEYS.replace('{{', '{').replace('}}', '}').replace('{redis}', address(redis)).replace('{span}', str(given.days * 86400 - 120)).replace('{keys}', '300')
    inside(made, f"cat > /keys.py <<'X'\n{code}\nX\nnohup sh -c 'python3 /keys.py > /keys 2>&1' > /dev/null 2>&1 &")
    answer = Skipping(made, redis['id'], span=f'{given.days}d').end(3000)
    if isinstance(answer, str):
        return False, answer
    time.sleep(1)
    early, late, keys = (int(word) for word in inside(made, 'cat /keys').split())
    minutes = [int(word) for word in inside(made, 'cat /minutes').split()]
    wrong = sum(not 59 <= b - a <= 61 for a, b in zip(minutes, minutes[1:]))
    span, took = lived(answer)
    right = not early and not late and not wrong and abs(len(minutes) - given.days * 1440) <= 2
    return right, f'{span / 86400:.0f} days in {took:.0f} s: cron ran {len(minutes)} times in {given.days * 1440} minutes, {wrong} times not a minute after the time before; of {keys} keys {early} went early and {late} late'


SERVICE = r'''
import http.client, json, os, sqlite3, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
base = sqlite3.connect('/base.db', check_same_thread=False, isolation_level=None)
base.execute('create table if not exists asked (id integer primary key, at real)')
class Answers(BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'
    def do_GET(self):
        base.execute('insert into asked values (?, ?)', (int(self.path[1:]), time.time()))
        said = str(base.execute('select count(*) from asked').fetchone()[0]).encode()
        self.send_response(200); self.send_header('Content-Length', str(len(said))); self.end_headers(); self.wfile.write(said)
    def log_message(self, *_): pass
server = ThreadingHTTPServer(('127.0.0.1', 8000), Answers)
threading.Thread(target=server.serve_forever, kwargs=dict(poll_interval=3600), daemon=True).start()
line = http.client.HTTPConnection('127.0.0.1', 8000); line.connect(); mine = line.sock.getsockname()
noted = dict(asked=0, wrong=0, back=0, apart=0, connections=1)
last, gap = time.monotonic(), time.time() - time.monotonic()
while True:
    time.sleep(600 - time.time() % 600)
    now = time.monotonic(); noted['back'] += now < last; last = now
    noted['apart'] = max(noted['apart'], round(abs(time.time() - time.monotonic() - gap), 3))
    noted['asked'] += 1
    line.request('GET', f'/{noted["asked"]}'); said = line.getresponse().read()
    noted['wrong'] += said != str(noted['asked']).encode()
    if line.sock is None or line.sock.getsockname() != mine: noted['connections'] += 1; line.connect(); mine = line.sock.getsockname()
    with open('/noted.new', 'w') as f: json.dump(noted, f)
    os.rename('/noted.new', '/noted')
'''


def year(given, network, keep):
    disk = keep(disk=fetch(IMAGES + 'python:3.12-alpine', 'real-year'))
    made = keep(machine('real-year', disk, network, '--most-cpus', '4', '--', 'sleep', '1000000000'))
    at, began = made['id'], time.monotonic()
    inside(at, '(echo "0 * * * * date +%s >> /diary" | crontab -; SHELL=/bin/sh crond) > /dev/null 2>&1 < /dev/null')
    inside(at, f"cat > /service.py <<'X'\n{SERVICE}\nX\nnohup python3 /service.py > /service.log 2>&1 &")
    size = lambda: int(inside(at, "awk '/VmRSS/ {print $2}' /proc/1/status"))
    points, broken = [], []

    def off_and_on(off, is_off, on):
        vx('machine', off, at, patience=300)
        vx('machine', 'wait', at, is_off, patience=300)
        vx('machine', on, at, patience=300)
        vx('machine', 'wait', at, 'running', patience=300)

    def pause():
        off_and_on('pause', 'paused', 'resume')

    def hibernate():
        off_and_on('hibernate', 'hibernated', 'wake')

    def capture():
        points.append(json.loads(vx('machine', 'capture', at, '--json'))['id'])
        vx('point', 'wait', points[-1])
        vx('point', 'remove', points[-1])

    def resize():
        vx('machine', 'resize', at, '--cpus', '3')
        vx('machine', 'resize', at, '--cpus', '1')

    lived, first, month, off, jumps, start = 0., None, 0, 0., [], Clocks(at)
    does, last = itertools.cycle((pause, hibernate, capture, resize)), start
    while lived < given.days * 86400 - 1:
        answer = Skipping(at, span=f'{min(given.days, 30 * (month + 1)) * 86400 - lived:.0f}s').end(20000)
        now = Clocks(at)
        lived = now.since(start)[0]
        if isinstance(answer, str):
            # virtax hangs up on whoever is not heard for a while, as on a server with too much to do. The machine lives on.
            broken.append(answer)
            print(f'after {lived / 86400:.1f} days: {answer}', flush=True)
            if len(broken) > 5:
                return False, f'broken off {len(broken)} times: {answer}'
            time.sleep(5)
            continue
        month, noted, first, what = month + 1, json.loads(inside(at, 'cat /noted')), first or size(), next(does)
        print(f'{lived / 86400:.0f} days in {(time.monotonic() - began) / 60:.0f} minutes: {inside(at, "date")}; {noted}; init has {size()} KB; next: {what.__name__}', flush=True)
        # While its waits are skipped its date and its stopwatch go on by the same. Only while it stands still the date goes on
        # by itself: virtax sets it then. A machine knows its clock's speed to a thousand cycles a second, so that both have
        # parted by less than a millionth until then.
        alone, parted, since = now.since(last)[0], now.since(last)[2], time.monotonic()
        what()
        runs(at)
        last, most, exact = Clocks(at), time.monotonic() - since, .1 + alone / 1e6
        off, stood = off + parted, last.since(now)[2]
        if not -exact < stood < (0 if what is resize else most) + exact:
            jumps.append(f'; {what.__name__} took {most:.3f} s, and its date went on by {stood:.3f} s')
    off += Clocks(at).since(last)[2]
    noted, diary = json.loads(inside(at, 'cat /noted')), [int(word) for word in inside(at, 'cat /diary').split()]
    hours = sum(abs(b - a - 3600) <= 1 for a, b in zip(diary, diary[1:]))
    grown = size() - first
    whole = inside(at, "python3 -c \"import sqlite3; b = sqlite3.connect('/base.db'); print(b.execute('pragma integrity_check').fetchone()[0], b.execute('select count(*) from asked').fetchone()[0])\"").split()
    right = (abs(len(diary) - lived / 3600) <= 2 and hours >= len(diary) - 1 - month and abs(off) < .5 and not jumps and not noted['wrong'] and not noted['back']
             and noted['connections'] == 1 and whole[0] == 'ok' and abs(int(whole[1]) - noted['asked']) <= 1 and abs(noted['asked'] - lived / 600) <= 2 and grown < 4096)
    return right, (f'{lived / 86400:.0f} days in {(time.monotonic() - began) / 3600:.1f} hours: {len(diary)} hours in the diary, {hours} of them a full one after the one before; {noted["asked"]} questions, '
                   f'{noted["wrong"]} answered wrong, all over {noted["connections"]} connection; the date is off by {off:.1f} s; the machine\'s init has grown by {grown} KB; broken off {len(broken)} times' + ''.join(jumps))


# One question after the other, with a rest after each that is long enough to notice.
ASK = r'''
while read -r how where rest; do
    curl -4 -s -o /dev/null $how -m 10 -A Mozilla/5.0 -w "$how $where %{exitcode} %{time_total}\n" "https://$where"
    sleep $rest
done
'''
SLOW = ('httpbin.org/delay/3', 'postman-echo.com/delay/3')


def web(given, network, keep):
    disk = keep(disk=fetch(IMAGES + 'buildpack-deps:curl', 'real-web'))
    box = keep(machine('real-web', disk, network, '--command', 'sleep', '--', '1000000000'))['id']
    inside(box, f"cat > /ask.sh <<'X'{ASK}X")
    sites = [line.split() for line in (HERE / 'websites.txt').read_text().splitlines() if line[0] != '#'][:given.sites]
    asks = [(how, f'{site}/') for how in ('--http2', '--http1.1') for site, *_ in sites] + [('--http3-only', f'{site}/') for site, *three in sites if three] + [(how, slow) for how in ('--http2', '--http1.1') for slow in SLOW]

    def said(asks, skipping):
        """How each ended, by curl, and after how long."""
        inside(box, f"cat > /asks <<'X'\n" + ''.join(f'{how} {where} {60 * skipping}\n' for how, where in asks) + 'X')
        # In ordinary time eight at once: nothing is skipped that others could hide.
        does = 'sh /ask.sh < /asks' if skipping else 'for n in 0 1 2 3 4 5 6 7; do awk "NR % 8 == $n" /asks | sh /ask.sh & done; wait'
        ran = subprocess.run(['vx', 'machine', 'skip' if skipping else 'exec', box, '--', 'sh', '-c', does], capture_output=True, text=True, timeout=3000)
        if ran.returncode:
            raise prove.Broken(ran.stderr.strip()[-300:])
        return {(how, where): (int(code), float(took)) for how, where, code, took in map(str.split, ran.stdout.splitlines())}

    # In ordinary time twice, since some of them do not always answer then either.
    ordinary, usual, skipped = said(asks, False), said(asks, False), said(asks, True)
    answer = [ask for ask in asks if ordinary[ask][0] == 0]
    late = [ask for ask in answer if skipped[ask][0]]
    # Whoever did not answer is asked again.
    wrong = late
    for _ in range(4):
        wrong = [ask for ask, (code, _) in said(wrong, True).items() if code] if wrong else []
    again = said(wrong, False) if wrong else {}
    wrong = [ask for ask in wrong if not again[ask][0]]
    count = lambda how: sum(ask[0] == how and ask[1] not in SLOW for ask in answer)
    for how, where in late:
        print(f'{how} {where}: {skipped[how, where]} while waits were skipped, {ordinary[how, where]} and {usual[how, where]} in ordinary time', flush=True)
    return not wrong and len(answer) > len(asks) * .8, (
        f'{len(sites)} websites and 2 slow services, each with a limit of 10 s: over HTTP/2 {count("--http2")}, over HTTP/1.1 {count("--http1.1")} and over HTTP/3 {count("--http3-only")} websites answer in ordinary time; '
        f'while waits were skipped {len(answer) - len(late)} of these {len(answer)} answers came at once, {len(late) - len(wrong)} when asked again and {len(wrong)} not; in ordinary time {sum(usual[ask][0] == 0 for ask in answer)} came when all were asked a second time' + ''.join(f'; {how} {where}' for how, where in wrong[:9]))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('what', choices=('database', 'cluster', 'calendar', 'year', 'web'))
    parser.add_argument('--rounds', type=int, default=100)
    parser.add_argument('--hours', type=float, default=1)
    parser.add_argument('--days', type=int)
    parser.add_argument('--sites', type=int, default=1000)
    parser.add_argument('--seed', type=int, default=1)
    parser.add_argument('--etcd', default='quay.io/coreos/etcd:v3.5.17')
    parser.add_argument('--addresses', default='10.64.0', help='how the addresses of the network begin')
    parser.add_argument('--network', help='a virtax network to use, instead of a new one')
    given = parser.parse_args()
    given.days = given.days or (365 if given.what == 'year' else 7)
    network = given.network or json.loads(vx('network', 'create', '--name', f'real-{given.what}', '--json'))['id']
    machines, disks = [], []

    def keep(made=None, disk=None):
        (machines if made else disks).append(made['id'] if made else disk)
        return made or disk

    try:
        right, said = dict(database=database, cluster=cluster, calendar=calendar, year=year, web=web)[given.what](given, network, keep)
    except (prove.Broken, ValueError) as error:
        right, said = False, str(error)
    finally:
        for one in machines:
            prove.remove(one)
        for one in disks:
            subprocess.run(['vx', 'disk', 'remove', one], capture_output=True)
        if given.network is None:
            subprocess.run(['vx', 'network', 'remove', network], capture_output=True)
    print(f'{given.what}: {"right" if right else "WRONG"}: {said}', flush=True)
    return int(not right)


if __name__ == '__main__':
    sys.exit(main())
