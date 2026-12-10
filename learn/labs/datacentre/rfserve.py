"""Serve tree.json as a small Redfish service on 127.0.0.1: NOT a BMC.

Standard library only. Read only: GET and HEAD; anything else is refused.
The service root and /redfish answer without a password, as the Redfish
specification requires; every other resource wants HTTP Basic
authentication with the fake user below. A real service must use HTTPS for
Basic authentication; this one speaks plain HTTP on the loopback interface
only.

    python3 -I rfserve.py [PORT] [TREE]

PORT 0 (the default) lets the kernel pick a free port; the first line
printed says which. TREE defaults to tree.json beside this file.
"""
import base64
import json
import os
import sys
from http.server import BaseHTTPRequestHandler, HTTPServer

USER, PASSWORD = "learner", "not-a-real-password"  # fake, for the lab only
OPEN = ("/redfish", "/redfish/v1/")  # no authentication for these


def load(path):
    with open(path, encoding="utf-8") as f:
        tree = json.load(f)
    # Look resources up without a trailing slash, except the root.
    return {key if key == "/redfish/v1/" else key.rstrip("/"): body for key, body in tree.items()}


class Handler(BaseHTTPRequestHandler):
    server_version = "rfserve/1"
    protocol_version = "HTTP/1.1"
    tree = {}

    def log_message(self, fmt, *args):
        pass  # quiet: the terminal is yours

    def reply(self, code, body=None, head=False):
        data = b"" if body is None else (json.dumps(body, indent=2) + "\n").encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("OData-Version", "4.0")
        self.send_header("Content-Length", str(len(data)))
        if code == 401:
            self.send_header("WWW-Authenticate", 'Basic realm="rfserve"')
        self.end_headers()
        if not head:
            self.wfile.write(data)

    def error(self, code, msg_id, message, head=False):
        self.reply(code, {"error": {"code": "Base.1.24.0." + msg_id, "message": message}}, head)

    def get(self, head):
        path = self.path.split("?")[0]
        if path in ("/redfish", "/redfish/"):
            return self.reply(200, {"v1": "/redfish/v1/"}, head)
        key = "/redfish/v1/" if path in ("/redfish/v1", "/redfish/v1/") else path.rstrip("/")
        if key not in self.tree:
            return self.error(404, "ResourceMissingAtURI",
                              f"The resource at the URI '{path}' was not found.", head)
        if key not in OPEN:
            want = base64.b64encode(f"{USER}:{PASSWORD}".encode()).decode()
            if self.headers.get("Authorization") != f"Basic {want}":
                return self.error(401, "NoValidSession",
                                  "There is no valid session established with the implementation.",
                                  head)
        return self.reply(200, self.tree[key], head)

    def do_GET(self):
        self.get(False)

    def do_HEAD(self):
        self.get(True)

    def refuse(self):
        self.error(405, "OperationNotAllowed", "The HTTP method is not allowed on this resource.")

    do_POST = do_PATCH = do_PUT = do_DELETE = refuse


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 0
    here = os.path.dirname(os.path.abspath(__file__))
    Handler.tree = load(sys.argv[2] if len(sys.argv) > 2 else os.path.join(here, "tree.json"))
    server = HTTPServer(("127.0.0.1", port), Handler)
    print(f"serving {len(Handler.tree)} resources on http://127.0.0.1:{server.server_port}/redfish/v1/",
          flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
