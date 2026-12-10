"""Send bytes over TCP for a few seconds and read the sender's `ss -ti` twice a second.

    python3 -I transfer.py loop [--seconds 3] [--cc reno]      both ends on 127.0.0.1
    python3 -I transfer.py serve ADDR PORT                       a receiver (Ctrl-C ends it)
    python3 -I transfer.py send ADDR PORT [--seconds 10] [--cc reno]

Every half second it prints, from the kernel's view of the sending socket,
the congestion control, rto, rtt, cwnd, ssthresh, bytes_acked and
retransmissions; at the end, how the whole machine's TCP counters in
/proc/net/snmp moved meanwhile. --cc picks the congestion control for this
socket alone (TCP_CONGESTION), as any user may among those listed in
/proc/sys/net/ipv4/tcp_allowed_congestion_control. Linux only: macOS has
no `ss` and no /proc.
"""

import socket
import subprocess
import sys
import threading
import time

FIELDS = ("rto", "rtt", "cwnd", "ssthresh", "bytes_acked", "retrans")


def snmp():
    """The Tcp: line of /proc/net/snmp as a dict."""
    rows = [l.split() for l in open("/proc/net/snmp") if l.startswith("Tcp:")]
    return dict(zip(rows[0][1:], map(int, rows[1][1:])))


def sink(conn):
    while conn.recv(1 << 16):
        pass
    conn.close()


def ss(port):
    out = subprocess.run(["ss", "-tniH", "state", "established", f"dport = :{port}"],
                         capture_output=True, text=True).stdout.split()
    got = {"cc": next((w for w in out if w in ("cubic", "reno", "bbr", "dctcp")), "?")}
    for w in out:
        k, _, v = w.partition(":")
        if k in FIELDS and v:
            got[k] = v
    return got


def send(host, port, seconds, cc):
    c = socket.socket()
    if cc:
        c.setsockopt(socket.IPPROTO_TCP, socket.TCP_CONGESTION, cc.encode())
    c.connect((host, port))
    before, chunk, sent, start, tick = snmp(), b"x" * (1 << 16), 0, time.monotonic(), 0.0
    print(f"{'t':>4}  {'cc':<5} " + " ".join(f"{f:>12}" for f in FIELDS))
    while (now := time.monotonic() - start) < seconds:
        sent += c.send(chunk)
        if now >= tick:
            row = ss(port)
            print(f"{tick:4.1f}  {row['cc']:<5} " + " ".join(f"{row.get(f, '-'):>12}" for f in FIELDS))
            tick += 0.5
    c.shutdown(socket.SHUT_WR)
    c.recv(1)  # wait for the receiver to close: everything was delivered
    c.close()
    after = snmp()
    print(f"sent {sent} bytes in {seconds} s, {sent * 8 / seconds / 1e6:.0f} Mb/s")
    print("whole machine, /proc/net/snmp: " + ", ".join(
        f"{k} +{after[k] - before[k]}" for k in ("OutSegs", "InSegs", "RetransSegs")))


def main(argv):
    opt = lambda name, default: argv[argv.index(name) + 1] if name in argv else default
    seconds, cc = float(opt("--seconds", 3)), opt("--cc", None)
    if argv[0] == "loop":
        srv = socket.create_server(("127.0.0.1", 0))
        threading.Thread(target=lambda: sink(srv.accept()[0]), daemon=True).start()
        send("127.0.0.1", srv.getsockname()[1], seconds, cc)
    elif argv[0] == "serve":
        srv = socket.create_server((argv[1], int(argv[2])))
        print(f"receiving on {argv[1]} port {argv[2]}")
        while True:
            conn, peer = srv.accept()
            sink(conn)
            print(f"done with {peer[0]}")
    elif argv[0] == "send":
        send(argv[1], int(argv[2]), seconds, cc)
    else:
        sys.exit(__doc__)


main(sys.argv[1:] or ["help"])
