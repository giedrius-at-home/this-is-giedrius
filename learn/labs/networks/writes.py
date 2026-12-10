"""Send 64 MiB over loopback in writes of one size, and count the system calls.

    python3 -I writes.py 64          writes of 64 bytes
    python3 -I writes.py 4096        writes of 4 KiB
    python3 -I writes.py 1048576     writes of 1 MiB

Each `send` and each `recv` below is one system call; the script counts
them on both sides, asks `ss` how many data segments TCP sent (Linux only;
on macOS that column says "-"), and times the whole transfer.
"""

import socket
import subprocess
import sys
import threading
import time

TOTAL = 64 << 20


def main(size):
    srv = socket.create_server(("127.0.0.1", 0))
    port = srv.getsockname()[1]
    reads = [0, 0]  # recv calls, bytes

    def receive():
        conn, _ = srv.accept()
        while b := conn.recv(1 << 20):
            reads[0] += 1
            reads[1] += len(b)
        conn.close()

    t = threading.Thread(target=receive)
    t.start()
    cli = socket.create_connection(("127.0.0.1", port))
    chunk, calls, sent = memoryview(b"x" * size), 0, 0
    start = time.monotonic()
    while sent < TOTAL:
        n = cli.send(chunk[: min(size, TOTAL - sent)])
        calls += 1
        sent += n
    while reads[1] < TOTAL:
        time.sleep(0.001)
    took = time.monotonic() - start
    try:
        info = subprocess.run(["ss", "-tniH", "state", "established", f"dport = :{port}"],
                              capture_output=True, text=True).stdout.split()
        segs = next(f for f in info if f.startswith("data_segs_out:")).split(":")[1]
    except (OSError, StopIteration):
        segs = "-"
    cli.close()
    t.join()
    print(f"{size:>7} B writes: {calls:>8} send calls, {reads[0]:>6} recv calls,"
          f" {segs:>6} data segments, {took:.2f} s, {TOTAL / took / 1e9:.2f} GB/s")


main(int(sys.argv[1]) if len(sys.argv) > 1 else sys.exit(__doc__))
