# reliable-udp

The build of the course *Networks and interconnects*: a reliable byte
stream over UDP, written from the RFCs, and then the same transfer over
RDMA.

- **A wire format** of your own, fixed to the byte, with the Internet
  checksum of RFC 1071, and a decoder that answers every malformed
  datagram with a reason and never panics.
- **A sliding window** with cumulative acknowledgements: go-back-N.
- **Selective acknowledgements**, up to three blocks as RFC 2018 says,
  so that a loss costs one segment, not a window.
- **The retransmission timer** of RFC 6298, with Karn's rule and the
  backoff that keeps a delay spike from turning into a storm.
- **Flow control**: the receiver's window, and the zero-window probe of
  RFC 9293.
- **Congestion control**: Reno by RFC 5681, then CUBIC by RFC 9438,
  behind one trait.
- **The real thing**: `rudp send` and `rudp recv` over a `UdpSocket`,
  with loss and delay injected in user space.
- **Part two, optional**: the same file over RDMA WRITE on a
  reliable-connected queue pair (`rdma/`).

When you have finished you have written, from the standards, what the
kernel's TCP does for every connection you open, and measured what each
piece buys.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body is a `todo!`. The tests in `tests/`
are the specification. There are no dependencies, and the crate forbids
`unsafe`.

## Start

1. Copy this folder into a new repository of your own:

   ```bash
   cp -r learn/builds/reliable-udp ~/code/reliable-udp
   cd ~/code/reliable-udp
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_wire
   ```

3. Open `src/wire.rs` and `tests/m1_wire.rs` side by side, and make the
   tests pass one at a time. To read the interface as pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.87 or later (`rustup update`).

Near the top of `src/lib.rs` an `#![allow(…)]` line is there because the
parameters and imports of a `todo!()` body are unused. Delete it when
the last `todo!` is gone. The structures whose fields are private
(`RtoEstimator`, `Fixed`, `Reno`, `Cubic`, `Sender`, `Receiver`,
`Injector`) come with no fields: a comment says what they need to hold,
and the fields are yours to choose. Private helpers, private types and
constants are yours to add.

Six modules come finished, marked GIVEN at their top: `time` (time as a
value), `rng` (a seeded generator), `config` (what both ends share),
`link` (a simulated link), `sim` (the driver that runs both ends over two
links in virtual time) and `digest` (FNV-1a, to compare files). So does
`src/main.rs`, the program. Read them; do not change them.

## The rules

- **Write it yourself.** No copying from a TCP stack (Linux's, smoltcp,
  quinn, lwIP or any other), and no asking an assistant to write the
  code. Ask it to explain an error message or a piece of Rust, the way
  you would ask a colleague. A build you did not write teaches you
  nothing and is worth nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the
  documentation again, then the test's comment, then the RFC.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass.
- **Predict, then measure, and write both down** in the app as you go.

## Sans I/O, and no clock

The sender and the receiver are state machines. They take the bytes to
send, the datagrams that arrive and the time (`now: Time`), and give
datagrams to send and the time their timer wants. They never read a
clock or touch a socket. That is what lets the tests run them over
`link.rs`, a simulated link that loses, duplicates, reorders, delays and
damages datagrams, with a queue and a rate, in virtual time: a test
runs a minute of a lossy link in a fraction of a second, and the same
run gives the same answer on every machine. The only threads and the
only real clock are in milestone 8 and `src/main.rs`.

## Where it is simpler than TCP

Each of these is said again where it applies in `src/`. They are good
paragraphs for the write-up.

- **Its own header.** 24 bytes with a version, flags (ACK and FIN only),
  a connection id, sequence and acknowledgement numbers, a 32-bit window
  in bytes (no scaling), the payload length, the checksum, and up to
  three SACK blocks of 8 bytes. No ports (UDP has them), no options, and
  the checksum covers only this header and payload, not a pseudo-header.
- **No handshake.** Both ends are given the same `Config`: the
  connection id, the initial sequence number, the MSS, whether SACK is
  on and the receive buffer. A real connection agrees these in its SYNs.
  The FIN still takes one sequence number, as in TCP, and there is no
  TIME-WAIT.
- **An ACK for every segment**, no delayed ACKs; so the Mathis constant
  is √(3/2), not √(3/4).
- **No limited transmit, no tail loss probe, no RACK, no HyStart++, no
  timestamps.**
- **One RTO floor.** `rto_min` is a floor on the whole RTO. RFC 6298's
  is 1 s, the library's default; the program uses Linux's 200 ms, but
  Linux floors only the variance term (lesson *TCP: reliability and
  congestion control*).

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. The wire format.** `cargo test --test m1_wire`

`Packet::encode` and `Packet::decode`, `ones_complement_sum`,
`checksum`, `seq_lt` and `seq_le`. RFC 1071's example, `00 01 f2 03 f4
f5 f6 f7`, sums to `ddf2`, so its checksum is `220d`. Every truncation,
every single-bit flip and every bad field comes back as its own
`DecodeError`, and 20 000 random datagrams never make the decoder
panic.

**2. A sliding window.** `cargo test --test m2_window`

`Sender`, `Receiver` and `cc::Fixed`, without SACK: go-back-N. The
sender needs its timer already, so write the simplest `RtoEstimator`
that works, one fixed RTO; milestone 4 makes it RFC 6298's. The
stream arrives intact over a link that loses 5%, duplicates 2% and
damages 1%, for every one of eight seeds, with the sequence numbers
wrapping past 2³², and the sender never has more than its window
outstanding.

**3. SACK.** `cargo test --test m3_sack`

The receiver keeps what arrives out of order and reports it in up to
three blocks; the sender resends only the holes. RFC 2018's section 7
examples come out block for block, and three segments lost from a
flight of twenty cost exactly three resends with SACK and at least
fifteen without.

**4. The retransmission timer.** `cargo test --test m4_rto`

`RtoEstimator` and the sender's timer: samples of 100 and then 120 ms
give SRTT 102.5 ms, RTTVAR 42.5 ms and an RTO of 272.5 ms; the backoff
doubles to 60 s; Karn's rule takes no sample from a resent segment; and
a delay spike of 1.5 s costs three resends, not a storm.

**5. Flow control.** `cargo test --test m5_flow`

The receiver's window is its buffer less what the application has not
read. A stalled reader closes the window; the sender probes it after an
RTO and then ever more slowly, never sends past it, and a lost window
update is repaired by the next probe.

**6. Reno.** `cargo test --test m6_reno`

`cc::Reno`, by RFC 5681: the initial window of equation 1, slow start,
congestion avoidance, fast retransmit and recovery after the third
duplicate ACK, one segment after a timeout. Then two flows share a
bottleneck and converge to a fair share.

**7. CUBIC.** `cargo test --test m7_cubic`

`Cubic`, by RFC 9438 section 4, behind the same trait: K, W_cubic,
the Reno-friendly estimate, the 1.5 × cwnd clamp, fast convergence and
the reset after a timeout, with the window at stated times checked to
a tolerance.

**8. Over a real socket.** `cargo test --test m8_udp`

`net::send_file`, `net::recv_file` and the `Injector`: a file crosses
127.0.0.1 with 2% of the datagrams dropped and 5 ms added each way, and
the digests match. Without a socket to bind (a sandbox), the test says
so in one line and passes.

Run everything at any time with `cargo test`. Before you commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

## How the tests are written

**A simulator, not a network.** `sim.rs` runs your sender and receiver
over two `Link`s, one each way, in virtual time. A link drops, duplicates
and damages datagrams by a seeded generator, can drop exactly the n-th
datagram a test names, can add a delay spike, and can have a rate and a
queue that overflows. The same seed gives the same run.

**The wire watched from outside.** The driver reads the header of every
datagram your sender sends at its fixed offsets, without your decoder,
and counts what it sees: the bytes sent again, the most bytes ever
outstanding, the bytes sent past the receiver's window, the probes. A
test asks the wire, not your own counters.

**Numbers worked out from the RFCs.** Every constant a test asserts has
its derivation beside it, from the RFC's text: equation 1's windows,
equation 4's ssthresh, rule 2.3's arithmetic, Figure 2's K.

## The program

`src/main.rs` comes with the starter and needs no changes: it works once
the milestones it uses pass. Build it with `--release` for every
measurement:

```bash
cargo build --release
alias rudp=target/release/rudp
```

**By hand, between two machines.** On the receiver (here 10.42.0.1, its
own address), then on the sender:

```bash
rudp recv 10.42.0.1:7000
rudp send big.bin 10.42.0.1:7000
```

Both print the digest of the bytes; they must match. `--out copy.bin` on
the receiver keeps the file. `--loss 0.01 --delay-ms 20` on either end
drops and delays what that end sends; `--cc cubic` and `--gbn` change
the algorithm, and both ends must be given the same options.

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why.

The numbers below are the course's, from the reference solution: the
simulator's on a 2-core Arm server (Neoverse-N1, Linux 7.0), the rest on
two x86 laptops joined by a 1 Gb/s cable. Yours will differ; the shapes
should not.

**1. Goodput against loss, beside Mathis.** In the simulator: 100 Mb/s,
RTT 40 ms, a queue of one bandwidth-delay product, random loss on the
data only, three seeds each.

```bash
rudp sim-goodput
```

```text
   loss        go-back-N + Reno             SACK + Reno            SACK + CUBIC        Mathis
 0.0005    20.9 Mb/s 34.90% rtx    32.7 Mb/s 15.12% rtx    47.0 Mb/s  7.60% rtx     13.1 Mb/s
  0.001    14.0 Mb/s 47.16% rtx    26.0 Mb/s 15.15% rtx    43.0 Mb/s  7.64% rtx      9.3 Mb/s
  0.002     5.1 Mb/s 20.12% rtx     7.8 Mb/s  0.23% rtx    11.7 Mb/s  0.23% rtx      6.6 Mb/s
  0.005     2.6 Mb/s 25.88% rtx     4.8 Mb/s  0.51% rtx     6.2 Mb/s  0.51% rtx      4.2 Mb/s
   0.01     1.5 Mb/s 25.08% rtx     3.2 Mb/s  0.92% rtx     3.8 Mb/s  0.92% rtx      2.9 Mb/s
   0.02     0.8 Mb/s 25.54% rtx     1.8 Mb/s  1.86% rtx     2.1 Mb/s  1.86% rtx      2.1 Mb/s
   0.05     0.4 Mb/s 30.50% rtx     0.7 Mb/s  5.06% rtx     0.8 Mb/s  5.06% rtx      1.3 Mb/s
```

The Mathis column is the model of Mathis, Semke, Mahdavi and Ott
(1997): rate ≈ (MSS / RTT) × √(3/2) / √p, with an ACK for every segment.
At 1% loss that is 1 200 × 8 / 0.040 × 1.2247 / 0.1 = 2.9 Mb/s, and SACK
with Reno made 3.2. Where the model and the measure part, say why: at
the lowest losses a 4 MiB file is mostly slow start, which the model
leaves out, and the first slow start overflows the queue (hence 15%
resent at 0.05% loss); at 5% the timer, which the model also leaves
out, takes over. `--mib 32` gives a steadier table (8.5 s here): SACK
with Reno then made 16.9, 10.9, 6.5, 4.0 and 2.7 Mb/s from 0.05% to 1%,
against Mathis's 13.1, 9.3, 6.6, 4.2 and 2.9.

**2. The bytes sent again.** The `rtx` columns of the same table: the
bytes resent as a share of the file. With SACK they track the loss rate
once slow start is over (0.92% at 1%); go-back-N resends a quarter of
the file or more at every loss rate from 0.5%.

**3. Over a real socket, against the kernel's TCP.** One process, both
ends over 127.0.0.1, with 5 ms added each way and loss injected in user
space:

```bash
for l in 0 0.001 0.01 0.05; do rudp loopback --mib 4 --loss $l --delay-ms 5; done
```

```text
loopback: 4 MiB, loss 0, delay 5 ms each way, Reno: 34.3 Mb/s in 0.977 s
  resent 25200 bytes (0.60% of the file), fast retransmits 1, timeouts 1, data datagrams dropped 0; digests match
loopback: 4 MiB, loss 0.001, delay 5 ms each way, Reno: 27.8 Mb/s in 1.207 s
loopback: 4 MiB, loss 0.01, delay 5 ms each way, Reno: 6.7 Mb/s in 5.003 s
loopback: 4 MiB, loss 0.05, delay 5 ms each way, Reno: 1.0 Mb/s in 33.346 s
  resent 244800 bytes (5.84% of the file), fast retransmits 86, timeouts 86, data datagrams dropped 196; digests match
```

Something was resent with no loss injected: the socket's receive buffer
overflowed, a loss the injector did not cause. A second run with no
loss resent 25.86% of the file, with three timeouts, and `RcvbufErrors`
in the `Udp:` lines of `/proc/net/snmp` (for the whole machine) rose by
806 during it. Look there in your own runs, and run each case more than
once.

Then the same between two machines over the cable, 64 MiB, nothing
injected: `rudp` made 635 Mb/s (one timeout, one fast retransmit),
where `iperf3` had measured 941 Mb/s of TCP on the same cable. With
20 ms and 1% injected on the sender's data, 16 MiB: Reno 4.3 Mb/s,
CUBIC 4.7 Mb/s; Mathis, with a 20 ms RTT, says 5.9. The kernel's TCP on
the same path (netem, 20 ms, 1%, in the lab *From a handshake to soft
RoCE*) made about 10 Mb/s with either. Each of these is one run. Run
`iperf3` on your own machines beside `rudp`, and explain the gap: the
kernel's TCP has delayed ACKs, RACK, tail loss probes, pacing and a
1 448-byte MSS, and it does not copy every datagram through a
user-space loop.

**4. Regaining the window after one loss.** In the simulator, one
datagram is dropped when the window first reaches 100 segments, RTT
100 ms, no rate limit:

```bash
rudp sim-recover
```

```text
 Reno: window 192 segments before the cut, 96 after; back to 192 after 10.40 s (from the cut); model 9.60 s
CUBIC: window 192 segments before the cut, 134 after; back to 192 after 5.40 s (from the cut); model 5.24 s
```

The window is 192, not 100, when the cut comes: the loss is seen one
round trip after the drop, and slow start doubled the window in that
round trip. Reno halves it and climbs one segment a round trip: 96
round trips, 9.6 s. CUBIC keeps 70% and returns to W_max at
K = ∛((192 − 134) / 0.4) ≈ 5.2 s, whatever the RTT. At a longer RTT
(`--rtt-ms 200`) the burst of slow start overflowed into a timeout
here, and the window fell to one segment: read the trace before you
trust a number.

**5. RDMA, part two (optional).** The checklist and the measure are in
`rdma/README.md`: the same file over RDMA WRITE, and the target's CPU
time beside `rudp`'s.

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **Delayed ACKs.** ACK every second segment or after 40 ms, and
  measure what it does to the Mathis constant.
- **Limited transmit** (RFC 3042) and **RACK-TLP** (RFC 8985): measure
  the tail loss again.
- **HyStart++** (RFC 9406), which RFC 9438 recommends: measure the loss
  at the end of the first slow start.
- **Pacing.** Spread a window over a round trip instead of sending it
  at once, and measure the queue.
- **A handshake.** Agree the initial sequence numbers and the options in
  SYNs, as RFC 9293 section 3.5 does.

## Publishing

Push the repository when the eight milestones pass, and write its README
for a stranger. Replace this file: it is the course's. What a reader
wants to find:

- what it is, in two sentences, and how to move a file with it;
- the header, byte by byte;
- the measurements, with your predictions beside them, the machine and
  the number of runs, and the explanation of each gap;
- what it does not do (no handshake, no delayed ACKs) and what you would
  do next.

Then enter the repository's address on the build's page in the app.
