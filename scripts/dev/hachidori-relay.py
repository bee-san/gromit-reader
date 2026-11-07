#!/usr/bin/env python3
"""Runs Gromit's relay (src-tauri/src/relayserver.rs) in place of the Hachidori
Relay add-on's server.py, for Hachidori's two-Chrome sharing test:

    cargo build --features devserver --bin gromit-relay   (in src-tauri)
    HACHIDORI_RELAY_SERVER=/path/to/gromit-reader/scripts/dev/hachidori-relay.py \\
      node test/chrome-sharing.mjs                         (in Hachidori)

Gromit's relay only links browsers; the add-on's Yomitan-compatible HTTP API is
not part of it, so --api-port gets a stand-in that answers 404 (the test's API
checks fail by design) instead of leaving the test waiting for the port.
"""
import http.server
import os
import signal
import subprocess
import sys
import threading

args = sys.argv[1:]
def arg(name):
    return args[args.index(name) + 1] if name in args else None

root = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
relay = subprocess.Popen(
    [os.path.join(root, "src-tauri", "target", "debug", "gromit-relay"), "--port", arg("--port") or "8771"],
    stdout=subprocess.PIPE, text=True)
line = relay.stdout.readline().strip()
if not line.startswith("listening "):
    sys.exit(f"gromit-relay didn't start: {line!r}")
print(line, flush=True)
# The test stops this script with SIGTERM: take the relay down with it.
signal.signal(signal.SIGTERM, lambda *_: (relay.kill(), sys.exit(0)))

if arg("--api-port") is not None:
    class NotHere(http.server.BaseHTTPRequestHandler):
        def answer(self):
            body = b'{"error":"Gromit\'s relay has no Yomitan API"}'
            self.send_response(404)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        do_GET = do_POST = answer
        def log_message(self, *_):
            pass
    api = http.server.ThreadingHTTPServer(("127.0.0.1", int(arg("--api-port"))), NotHere)
    print(f"api {api.server_address[1]}", flush=True)
    threading.Thread(target=api.serve_forever, daemon=True).start()

try:
    relay.wait()
except KeyboardInterrupt:
    pass
finally:
    relay.kill()
