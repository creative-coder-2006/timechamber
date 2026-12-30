"""Does what it is told inside a machine that boots a whole system, and so has nothing of virtax's in it.
  do.py                   in that machine: listens for orders
  do.py ADDRESS SCRIPT    in another one: has SCRIPT done there, says what it said and ends as it ended"""
import json, socket, socketserver, subprocess, sys

PORT = 7300


class Order(socketserver.StreamRequestHandler):
    def handle(self):
        done = subprocess.run(['sh', '-c', self.rfile.read().decode()], stdin=subprocess.DEVNULL, capture_output=True, text=True)
        self.wfile.write(json.dumps([done.returncode, done.stdout, done.stderr]).encode())


class Listener(socketserver.ThreadingTCPServer):
    allow_reuse_address = daemon_threads = True


if __name__ == '__main__' and sys.argv[1:]:
    with socket.create_connection((sys.argv[1], PORT), 10) as line:
        line.settimeout(None)
        line.sendall(sys.argv[2].encode())
        line.shutdown(socket.SHUT_WR)
        code, said, wrong = json.load(line.makefile())
    sys.stdout.write(said)
    sys.stderr.write(wrong)
    sys.exit(code)
elif __name__ == '__main__':
    Listener(('', PORT), Order).serve_forever(poll_interval=3600)
