#!/usr/bin/env python3
"""What the rule for the internet guesses, against what was really said.

Nobody outside sees what is asked and answered over HTTPS, so sealed.rs tells questions and answers from housekeeping by how
long each piece is. Here a real Chrome opens real websites several times, and writes down its keys. All that goes by is
recorded, opened with these keys, and played through the rule once more. So it is known for every question

  - whether the rule waited until its answer came,
  - whether it would have gone on for its full eight seconds, if the answer had taken that long,
  - and how long it waited although nothing was asked any more.

  prove/truth.py [--folder FOLDER] [--websites 40] [--seed 1] [--rounds 3] [--chrome COMMAND] [--rule virtax] [--again]

Needs a Chrome, tcpdump with sudo, tshark and rustc. --again judges what is in FOLDER from before. What Chrome is recorded is
only what it says to websites here: nobody is signed in anywhere.
"""
import argparse, collections, json, os, pathlib, random, re, shlex, shutil, struct, subprocess, sys, time, urllib.request

HERE = pathlib.Path(__file__).resolve().parent
PORT = 9333
# What tshark tells of each packet: when it came, between whom, and what was in it once it is opened.
FIELDS = ('frame.time_epoch', 'ip.src', 'ip.dst', 'tcp.srcport', 'tcp.dstport', 'udp.srcport', 'udp.dstport', 'tls.handshake.type', 'http2.type',
          'http2.streamid', 'http.request.method', 'http.response.code', 'quic.long.packet_type', 'quic.frame_type', 'quic.stream.stream_id',
          'frame.number', 'tcp.segment')
FINISHED, DATA, HEADERS = '20', '0', '1'
# So much of what is asked may be let go before its answer comes: questions so short that nobody can tell them from a
# confirmation. And so many of those that are asked by themselves have to be waited for in full.
LET_GO, IN_FULL = .001, .97


def record(folder, sites, rounds, chrome):
    """Opens every one of the `sites` so many times, a new one every 1.2 seconds, and records what is said on port 443."""
    ask = lambda path, method='GET': urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{PORT}/json/{path}', method=method), timeout=20).read()
    card = re.search(r' dev (\S+)', subprocess.run(['ip', '-4', 'route', 'get', '1.1.1.1'], capture_output=True, text=True).stdout)[1]
    listens = subprocess.Popen(['sudo', 'tcpdump', '-i', card, '-w', str(folder / 'all.pcap'), '-B', '65536', 'port', '443'], stderr=subprocess.DEVNULL)
    time.sleep(1)
    browser = subprocess.Popen([*chrome, '--headless=new', '--no-sandbox', '--disable-gpu', '--no-first-run', f'--user-data-dir={folder}/profile',
                                f'--ssl-key-log-file={folder}/keys.txt', f'--remote-debugging-port={PORT}', 'about:blank'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        for _ in range(100):
            try:
                ask('version')
                break
            except OSError:
                time.sleep(.2)
        for _ in range(rounds):
            tabs = []
            for site in sites:
                tabs.append(json.loads(ask(f'new?https://{site}/', 'PUT'))['id'])
                time.sleep(1.2)
            time.sleep(4)
            for tab in tabs:
                ask(f'close/{tab}')
    finally:
        browser.terminate()
        browser.wait()
        subprocess.run(['sudo', 'kill', '-INT', str(listens.pid)])
        listens.wait()
        # Newer systems let tshark read only what belongs to whoever starts it.
        subprocess.run(['sudo', 'chown', str(os.getuid()), str(folder / 'all.pcap'), str(folder / 'keys.txt')])


def opened(folder):
    """What was really asked: for each conversation that could be opened its questions, each with the times when it was asked, when
    its answer began and when that ended."""
    order = ['tshark', '-r', str(folder / 'all.pcap'), '-o', f'tls.keylog_file:{folder}/keys.txt', '-o', 'tcp.reassemble_out_of_order:TRUE', '-o', 'http.desegment_body:FALSE',
             '-Y', 'tcp || quic', '-T', 'fields', '-E', 'separator=|', *(part for field in FIELDS for part in ('-e', field))]
    known, calls, times = collections.defaultdict(dict), collections.Counter(), {}
    ran = subprocess.run(order, capture_output=True, text=True)
    if ran.returncode or not ran.stdout:
        sys.exit(f'tshark ended with {ran.returncode} and said: {ran.stderr[-1000:]}')
    for line in ran.stdout.splitlines():
        at, source, target, *ports, shakes, kinds, streams, asks, answers, early, frames, pieces, number, parts = line.split('|')
        times[number] = at
        ours = '443' in (ports[1], ports[3])
        with_ = ('tcp' if ports[0] else 'udp', target if ours else source, (ports[0] or ports[2]) if ours else (ports[1] or ports[3]))
        # The end of the handshake is sealed already: whoever can read that has the right key.
        if not (FINISHED in shakes.split(',') or (frames and not early) or pieces or kinds or asks or answers):
            continue
        # A record that takes several packets is told with the last of them, but began with the first.
        began = min((times.get(part, at) for part in parts.split(',')), key=float)
        questions = known[with_]
        two = [(kind, stream) for kind, stream in zip(kinds.split(','), streams.split(',')) if stream not in ('', '0')]
        # Over HTTP/3 the client's own streams are every fourth one: one for each question.
        three = [stream for stream in pieces.split(',') if stream and int(stream, 0) % 4 == 0]
        if asks:
            calls[with_] += 1
        one = [f'call {calls[with_]}'] if asks or answers else []
        if ours:
            for stream in [stream for kind, stream in two if kind == HEADERS] + three + one:
                questions.setdefault(stream, [at])
        else:
            for stream in {stream for kind, stream in two if kind in (HEADERS, DATA)}.union(three, one):
                if stream in questions:
                    questions[stream][1:] = [questions[stream][1] if questions[stream][1:] else max(began, questions[stream][0], key=float), at]
    return known


def packets(folder):
    """Writes down every packet of the recording for the judge: its time, whether the machine sent it, its length, and itself."""
    raw = memoryview((folder / 'all.pcap').read_bytes())
    assert raw[:4] == b'\xd4\xc3\xb2\xa1', 'a recording of another kind'
    at, count = 24, 0
    with open(folder / 'packets.bin', 'wb') as out:
        while at + 16 <= len(raw):
            seconds, micros, here, _ = struct.unpack('<IIII', raw[at:at + 16])
            frame = raw[at + 16:at + 16 + here]
            at += 16 + here
            if frame[12:14] == b'\x08\0' and frame[23] in (6, 17):
                ports = 14 + (frame[14] & 15) * 4
                out.write(struct.pack('<dBI', seconds * 1e3 + micros / 1e3, frame[ports + 2:ports + 4] == b'\x01\xbb', here))
                out.write(frame)
                count += 1
    return count


def judge(folder, rule):
    """Builds the rule and truth.rs as one program, and plays the recording through it."""
    place = folder / 'judge'
    shutil.rmtree(place, ignore_errors=True)
    place.mkdir()
    plain = lambda name: re.sub(r'^//!.*\n', '', (rule / name).read_text().split('#[cfg(test)]')[0], flags=re.M)
    (place / 'sealed.rs').write_text(plain('sealed.rs'))
    (place / 'judge.rs').write_text(plain('talk.rs') + (HERE / 'truth.rs').read_text())
    subprocess.run(['rustc', '--edition', '2024', '-O', '-A', 'warnings', 'judge.rs', '-o', 'judge'], cwd=place, check=True)
    ran = subprocess.run([place / 'judge', folder], capture_output=True, text=True, check=True)
    return ran.stderr, {kind: [int(number) for number in numbers] for kind, *numbers in map(str.split, ran.stdout.splitlines())}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--folder', type=pathlib.Path, default=pathlib.Path('/tmp/truth'))
    parser.add_argument('--websites', type=int, default=40)
    parser.add_argument('--seed', type=int, default=1, help='which ones, of websites.txt')
    parser.add_argument('--rounds', type=int, default=3, help='how often each one is opened: the second time mostly over HTTP/3')
    parser.add_argument('--chrome', type=shlex.split, default=[shutil.which('google-chrome') or 'chromium'])
    parser.add_argument('--rule', type=pathlib.Path, default=HERE.parent / 'virtax')
    parser.add_argument('--again', action='store_true')
    given = parser.parse_args()
    if not given.again:
        shutil.rmtree(given.folder, ignore_errors=True)
        given.folder.mkdir(parents=True)
        sites = [line.split()[0] for line in (HERE / 'websites.txt').read_text().splitlines() if line and line[0] != '#']
        record(given.folder, random.Random(given.seed).sample(sites, given.websites), given.rounds, given.chrome)
    known = opened(given.folder)
    with open(given.folder / 'questions.txt', 'w') as out:
        for with_, questions in known.items():
            print(*with_, file=out)
            for times in questions.values():
                print(*with_, *(float(time) * 1e3 for time in times), file=out)
    count = packets(given.folder)
    said, counts = judge(given.folder, given.rule)
    print(said, end='', file=sys.stderr)
    wrong = False
    for kind, name in dict(tls='HTTP/2 and older', quic='HTTP/3').items():
        conversations, questions, gone, alone, full, held, nothing = counts[kind]
        print(f'over {name}: {questions} questions in {conversations} conversations, {questions - gone} waited for until the answer came; '
              f'of {alone} asked by themselves {full} would have been for 8 s; of {held} s waited {nothing} for nothing')
        wrong |= gone > questions * LET_GO or full < alone * IN_FULL
    wrong |= not any(numbers[1] for numbers in counts.values())
    print(f'{count} packets', 'WRONG' if wrong else 'right')
    return wrong


if __name__ == '__main__':
    sys.exit(main())
