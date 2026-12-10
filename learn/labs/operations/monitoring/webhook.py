"""Print Alertmanager's webhook notifications, one block per POST.

    python3 -I webhook.py PORT

Listens on 127.0.0.1 only. Each notification is printed with the time it
arrived (UTC), its status, its group labels, and for each alert in it the
alert's status, name, node and when it started. It answers 200 and keeps
nothing. Stop it with kill and the PID that $! gave you.
"""
import json
import sys
import time
from http.server import BaseHTTPRequestHandler, HTTPServer


class Hook(BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        try:
            note = json.loads(self.rfile.read(length))
        except ValueError:
            self.send_error(400)
            return
        now = time.strftime("%H:%M:%S", time.gmtime())
        group = ", ".join(f"{k}={v}" for k, v in sorted(note.get("groupLabels", {}).items()))
        print(f"{now} UTC  {note.get('status')}  group {{{group}}}", flush=True)
        for a in note.get("alerts", []):
            labels = a.get("labels", {})
            print(
                f"    {a.get('status'):8} {labels.get('alertname')} on {labels.get('node', '?')}"
                f" since {a.get('startsAt', '')[11:19]}",
                flush=True,
            )
        self.send_response(200)
        self.send_header("Content-Length", "0")
        self.end_headers()

    def log_message(self, *args):
        pass


def main():
    if len(sys.argv) != 2 or not sys.argv[1].isdigit():
        sys.exit("usage: python3 -I webhook.py PORT")
    server = HTTPServer(("127.0.0.1", int(sys.argv[1])), Hook)
    print(f"listening on http://127.0.0.1:{server.server_port}/", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
