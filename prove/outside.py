#!/usr/bin/env python3
"""The world outside: answers each question after as many real seconds as the question says. Runs in a second
machine, or on another server: a machine cannot reach the server that it runs on.  outside.py [PORT]"""
import sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class Outside(BaseHTTPRequestHandler):
    def do_GET(self):
        try:
            _, seconds, word = self.path.split('/')
            time.sleep(min(float(seconds), 30))
            self.send_response(200)
            self.send_header('Content-Length', str(len(word)))
            self.end_headers()
            self.wfile.write(word.encode())
        except (OSError, ValueError):
            self.close_connection = True

    def log_message(self, *_):
        pass


class Server(ThreadingHTTPServer):
    request_queue_size, daemon_threads = 256, True


if __name__ == '__main__':
    Server(('0.0.0.0', int(sys.argv[1]) if len(sys.argv) > 1 else 7100), Outside).serve_forever()
