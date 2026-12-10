import socket, sys, threading, time

N = 1000
MSG = b"x" * 64

def echo(srv):
    conn, _ = srv.accept()
    conn.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    while data := conn.recv(64):
        conn.sendall(data)

def client(host, port):
    c = socket.create_connection((host, port))
    c.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    for _ in range(100):  # warm-up, not recorded
        c.sendall(MSG)
        c.recv(64)
    rtts = []
    for _ in range(N):
        t0 = time.monotonic_ns()
        c.sendall(MSG)
        got = 0
        while got < len(MSG):
            got += len(c.recv(64))
        rtts.append(time.monotonic_ns() - t0)
    c.close()
    return sorted(rtts)

def pct(v, per_mille):  # nearest rank
    return v[max(0, -(-len(v) * per_mille // 1000) - 1)]

if sys.argv[1] == "serve":  # serve ADDR PORT
    echo(socket.create_server((sys.argv[2], int(sys.argv[3]))))
    sys.exit()
if sys.argv[1] == "loop":
    srv = socket.create_server(("127.0.0.1", 0))
    threading.Thread(target=echo, args=(srv,), daemon=True).start()
    host, port = srv.getsockname()
else:  # ADDR PORT
    host, port = sys.argv[1], int(sys.argv[2])
v = client(host, port)
us = lambda ns: f"{ns / 1000:.1f}"
print(f"{N} round trips of 64 bytes, in µs:")
print(f"min {us(v[0])}  p50 {us(pct(v, 500))}  p90 {us(pct(v, 900))}  "
      f"p99 {us(pct(v, 990))}  p99.9 {us(pct(v, 999))}  max {us(v[-1])}  "
      f"mean {us(sum(v) / N)}")
