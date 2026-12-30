#!/usr/bin/env python3
"""Answers questions after as many seconds as each question says. As the world outside, in a machine whose time nobody
touches or on another server, those seconds are real. In a machine that shares its time with whoever asks, they are
theirs.  outside.py [PORT [CERTIFICATE]]

  GET /SECONDS/WORD               answers with the word after that long
  GET /SECONDS/WORD/PARTS         answers with the word in so many parts, each a little later than the one before
  GET /SECONDS/WORD/PARTS/BYTES   answers with the word again and again, so many bytes of it
  GET /clock/WORD                 answers at once with what this machine's stopwatch says
  a datagram SECONDS WORD         is answered with the word after that long, or never if SECONDS is negative

With a CERTIFICATE, a file that has the key in it too, it answers the same over HTTPS, at that one's own port. Then it also
notes in /tmp/stood whenever it stood still itself, and in /tmp/answered after how long it answered each question.

outside.py --call HOST:PORT...    calls these again and again, as anybody may, and writes a line for each call: what was
                                  wrong with it, and how long it took
outside.py --chat HOST...         says something to each of these ten times a second, as machines do that belong together
                                  and tell each other that they are still there
outside.py --ping HOST            asks this one's kernel three times whether it is there, and says how often it answered
"""
import itertools, random, socket, ssl, struct, sys, threading, time, urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# How long after a part of an answer the next one comes, in seconds. Timechamber expects it within a quarter of its patience,
# which is 4 s for the machines of prove.py.
BETWEEN = .25
# How much it writes at a time: as much as goes out before anybody has to say that some of it came. Whoever is far away gets
# the next of it only after one more way there and back.
WRITE = 10 * 1448
# Where the world outside notes whenever it stood still itself for so many seconds: its server may have other things to do.
STOOD, AWHILE, ANSWERED = '/tmp/stood', .3, '/tmp/answered'


def long(word, length):
    return (word * (length // len(word) + 1))[:length]


notes = len(sys.argv) > 2 and sys.argv[1].isdigit()


class Outside(BaseHTTPRequestHandler):
    def do_GET(self):
        came = time.monotonic()
        try:
            _, seconds, word, *parts = self.path.split('/')
            asked = word
            if seconds == 'clock':
                word = repr(time.monotonic())
            else:
                time.sleep(float(seconds))
            count = int(parts[0]) if parts else 1
            if parts[1:]:
                word = long(word, int(parts[1]))
            if notes:
                with open(ANSWERED, 'a') as f:
                    print(asked, f'{time.monotonic() - came:.3f}', file=f)
            self.send_response(200)
            self.send_header('Content-Length', str(len(word)))
            self.end_headers()
            for at in range(count):
                if at:
                    time.sleep(BETWEEN)
                part = word[len(word) * at // count:len(word) * (at + 1) // count].encode()
                for some in range(0, len(part), WRITE):
                    self.wfile.write(part[some:some + WRITE])
        except (OSError, ValueError):
            self.close_connection = True

    def log_message(self, *_):
        pass


class Server(ThreadingHTTPServer):
    request_queue_size, daemon_threads = 256, True


def sealed(certificate):
    server, context = Server(('0.0.0.0', 443), Outside), ssl.create_default_context(ssl.Purpose.CLIENT_AUTH)
    context.load_cert_chain(certificate)
    # Each caller's own thread shakes hands with it.
    server.socket = context.wrap_socket(server.socket, server_side=True, do_handshake_on_connect=False)
    server.serve_forever()


def datagrams(port):
    line = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    line.bind(('0.0.0.0', port))

    def answer(seconds, word, to):
        time.sleep(seconds)
        line.sendto(word, to)

    while True:
        try:
            said, to = line.recvfrom(2000)
            seconds, word = said.split()
            if float(seconds) >= 0:
                threading.Thread(target=answer, args=(float(seconds), word, to), daemon=True).start()
        except (OSError, ValueError):
            pass


def beats():
    last = time.monotonic()
    while True:
        time.sleep(.05)
        now = time.monotonic()
        if now - last > AWHILE:
            with open(STOOD, 'a') as f:
                print(f'{now - last:.3f}', file=f)
        last = now


def call(whom):
    for count, one in enumerate(itertools.cycle(whom)):
        time.sleep(random.uniform(.3, 3))
        began, wrong = time.monotonic(), '-'
        try:
            with urllib.request.urlopen(f'http://{one}/0/{count}x/1/200000', timeout=10) as answer:
                if answer.read().decode() != long(f'{count}x', 200000):
                    wrong = 'not-whole'
        except Exception as error:
            wrong = repr(error).replace(' ', '-')[:90]
        print(wrong, f'{time.monotonic() - began:.3f}', flush=True)


def ping(whom, times=3):
    came = 0
    for number in range(1, times + 1):
        with socket.socket(socket.AF_INET, socket.SOCK_RAW, socket.IPPROTO_ICMP) as line:
            line.settimeout(5)
            asks = struct.pack('!BBHHH', 8, 0, 0, 7999, number)
            total = sum(struct.unpack('!4H', asks))
            line.sendto(struct.pack('!BBHHH', 8, 0, ~(total + (total >> 16)) & 0xffff, 7999, number), (whom, 0))
            try:
                while True:
                    # Whatever else comes by ping goes by here too.
                    kind, _, _, whose, which = struct.unpack('!BBHHH', line.recv(200)[20:28])
                    if (kind, whose, which) == (0, 7999, number):
                        came += 1
                        break
            except TimeoutError:
                pass
        time.sleep(1)
    print(came)


def chat(whom):
    line = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    while True:
        for one in whom:
            # To a port that nobody listens at: the answer to that is a word too.
            line.sendto(b'still here', (one, 7999))
        time.sleep(.1)


if __name__ == '__main__' and sys.argv[1:2] == ['--call']:
    call(sys.argv[2:])
elif __name__ == '__main__' and sys.argv[1:2] == ['--chat']:
    chat(sys.argv[2:])
elif __name__ == '__main__' and sys.argv[1:2] == ['--ping']:
    ping(sys.argv[2])
elif __name__ == '__main__':
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 7100
    threading.Thread(target=datagrams, args=(port,), daemon=True).start()
    if len(sys.argv) > 2:
        threading.Thread(target=sealed, args=(sys.argv[2],), daemon=True).start()
        threading.Thread(target=beats, daemon=True).start()
    Server(('0.0.0.0', port), Outside).serve_forever()
