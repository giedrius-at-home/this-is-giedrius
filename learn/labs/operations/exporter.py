"""A small Prometheus exporter, standard library only, on 127.0.0.1.

    python3 -I exporter.py PORT

It serves /metrics in the text format (version 0.0.4) with three metrics:

- lab_requests_total, a counter: the GET requests for /metrics this
  process has answered, this one included. It starts at 0 in every new
  process, as any counter does after a restart.
- lab_cpu_pressure_some_ratio, a gauge: avg10 of the "some" line of
  /proc/pressure/cpu, as a share (0 to 1) instead of a percentage.
- lab_request_seconds, a histogram: how long this process took to build
  each answer to /metrics. An answer's own time is known only once it is
  built, so it is observed after the body is written: each answer holds
  the requests before it.

HEAD /metrics answers with the same headers and no body, and is not
counted. Anything else is 404. Stop it with kill and the PID that $!
gave you.
"""
import sys
import time
from http.server import BaseHTTPRequestHandler, HTTPServer

BOUNDS = [0.0005, 0.001, 0.0025, 0.005, 0.01]
requests = 0
buckets = [0] * len(BOUNDS)
seconds = 0.0
observed = 0


def pressure():
    """avg10 of the "some" line of /proc/pressure/cpu, as a share."""
    try:
        with open("/proc/pressure/cpu") as f:
            for line in f:
                if line.startswith("some "):
                    fields = dict(kv.split("=") for kv in line.split()[1:])
                    return float(fields["avg10"]) / 100
    except OSError:
        pass
    return float("nan")


def body():
    lines = [
        "# HELP lab_requests_total GET requests for /metrics this process has answered.",
        "# TYPE lab_requests_total counter",
        f"lab_requests_total {requests}",
        "# HELP lab_cpu_pressure_some_ratio Share of the last 10 s in which some task waited for a CPU.",
        "# TYPE lab_cpu_pressure_some_ratio gauge",
        f"lab_cpu_pressure_some_ratio {pressure()}",
        "# HELP lab_request_seconds Time this process took to build an answer to /metrics.",
        "# TYPE lab_request_seconds histogram",
    ]
    for bound, count in zip(BOUNDS, buckets):
        lines.append(f'lab_request_seconds_bucket{{le="{bound}"}} {count}')
    lines.append(f'lab_request_seconds_bucket{{le="+Inf"}} {observed}')
    lines.append(f"lab_request_seconds_sum {seconds:.6f}")
    lines.append(f"lab_request_seconds_count {observed}")
    return ("\n".join(lines) + "\n").encode()


class Metrics(BaseHTTPRequestHandler):
    def answer(self, with_body):
        global requests, seconds, observed
        if self.path != "/metrics":
            self.send_error(404)
            return
        start = time.perf_counter()
        if with_body:
            requests += 1
        data = body()
        self.send_response(200)
        self.send_header("Content-Type", "text/plain; version=0.0.4; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        if with_body:
            self.wfile.write(data)
            took = time.perf_counter() - start
            for i, bound in enumerate(BOUNDS):
                if took <= bound:
                    buckets[i] += 1
            seconds += took
            observed += 1

    def do_GET(self):
        self.answer(True)

    def do_HEAD(self):
        self.answer(False)

    def log_message(self, *args):
        pass


def main():
    if len(sys.argv) != 2 or not sys.argv[1].isdigit():
        sys.exit("usage: python3 -I exporter.py PORT")
    server = HTTPServer(("127.0.0.1", int(sys.argv[1])), Metrics)
    print(f"serving http://127.0.0.1:{server.server_port}/metrics", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
