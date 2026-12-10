# reliable-udp

The build of the course *Networks and interconnects*: a reliable byte
stream over UDP, written from the RFCs, and then the same transfer over
RDMA.

- **A wire format** of your own, fixed to the byte, with the Internet
  checksum of RFC 1071, and a decoder that answers every malformed
  datagram with a reason and never panics.
- **A sliding window** with cumulative acknowledgements: go-back-N.
- **Selective acknowledgements**, up to three blocks, as RFC 2018
  allows beside timestamps,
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

It was built and tested with Rust 1.99.1; the let chains in the given
code need 1.88 or later (`rustup update`).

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
  FIN-WAIT or TIME-WAIT. Instead the sender sends its FIN alone, once
  every byte is acknowledged, so that it knows the receiver has the whole
  file, and stops waiting for the FIN's ACK after four expiries of its
  timer (`net::FIN_TRIES`). The receiver stays until nothing has come for
  `net::linger`, the longer of a second and two and a half times the
  least RTO, long enough to answer the FIN's first two resends.
- **An ACK for every segment**, no delayed ACKs; so the Mathis constant
  is √(3/2), not √(3/4).
- **SACK recovery inside Reno's window.** With SACK on, the holes are
  resent as Reno's inflated window allows, not by RFC 6675's count of
  the bytes in the pipe.
- **A simpler receive window.** Every ACK advertises the buffer less
  what is unread. RFC 9293 section 3.8.6.2.2 keeps the right edge
  fixed until it can move by min(buffer / 2, MSS); the build uses that
  amount only to decide when to send a window update of its own. The
  sender takes the window of any ACK not older than the last: RFC 9293
  section 3.10.7.4's SND.WL1 and SND.WL2 rule with the sequence number
  left out, since the receiver sends no data.
- **Its own choice where an RFC leaves one.** At cwnd = ssthresh, Reno
  takes congestion avoidance (RFC 5681 section 3.1 allows either) and
  CUBIC slow start (RFC 9438 section 4.10 requires it). After the first
  SACK block, which RFC 2018 section 4 fixes, the receiver lists the
  recently reported blocks newest first; the RFC allows any order.
  Without SACK, the timer restarts on the first partial ACK of a fast
  recovery only, the variant of NewReno that RFC 3782 called
  "Impatient"; with SACK, on every one.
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
three blocks; the sender resends only the holes, and forgets the blocks
after a timeout (RFC 2018 section 5). RFC 2018's section 7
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
update is repaired by the next probe. Nothing is held out of order
beyond the window, and ACKs of a zero window are not duplicates.

**6. Reno.** `cargo test --test m6_reno`

`cc::Reno`, by RFC 5681: the initial window of equation 1, slow start,
congestion avoidance, fast retransmit and recovery after the third
duplicate ACK, one segment after a timeout. Recovery is NewReno's (RFC
6582 section 3.2 step 3): a partial ACK deflates the window, resends the
next hole at once and keeps the sender in fast recovery; only the full
ACK ends it. Then two flows share a bottleneck and converge to a fair
share.

**7. CUBIC.** `cargo test --test m7_cubic`

`Cubic`, by RFC 9438 section 4, behind the same trait: K, W_cubic,
the Reno-friendly estimate, the 1.5 × cwnd clamp, fast convergence and
the reset after a timeout, with the window at stated times checked to
a tolerance. Slow start goes on while cwnd is no more than ssthresh, as
section 4.10 says it MUST.

**8. Over a real socket.** `cargo test --test m8_udp`

`net::send_file`, `net::recv_file` and the `Injector`: a file crosses
127.0.0.1 with 2% of the datagrams dropped and 5 ms added each way, and
the digests match. Then the end: with the ACK of the FIN dropped once,
twice and every time (`Injector::dropping`), the resent FIN is answered,
by a receiver whose linger counts from the last datagram, and a sender
that never hears stops after `FIN_TRIES` expiries. Without a socket to
bind (a sandbox), each test says so in one line and passes.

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

The numbers below are the course's, from the reference solution. The
simulator's and the loopback's are from a 2-core Arm server (Neoverse-N1,
Linux 7.0); the ones over a cable are from two x86 laptops joined by a
1 Gb/s cable, and say so. Yours will differ; the shapes should not.

**1. Goodput against loss, beside Mathis.** In the simulator: 100 Mb/s,
RTT 40 ms, a queue of one bandwidth-delay product, random loss on the
data only, three seeds each.

```bash
rudp sim-goodput
```

```text
   loss        go-back-N + Reno             SACK + Reno            SACK + CUBIC        Mathis
 0.0005    16.9 Mb/s 70.91% rtx    35.5 Mb/s  7.60% rtx    48.5 Mb/s  7.60% rtx     13.1 Mb/s
  0.001     9.3 Mb/s 87.49% rtx    28.8 Mb/s  7.64% rtx    45.3 Mb/s  8.27% rtx      9.3 Mb/s
  0.002     3.4 Mb/s 99.94% rtx     7.8 Mb/s  0.23% rtx    11.8 Mb/s  0.23% rtx      6.6 Mb/s
  0.005     0.9 Mb/s 116.59% rtx     4.8 Mb/s  0.51% rtx     6.5 Mb/s  1.01% rtx      4.2 Mb/s
   0.01     0.6 Mb/s 83.09% rtx     3.2 Mb/s  0.92% rtx     3.7 Mb/s  0.92% rtx      2.9 Mb/s
   0.02     0.3 Mb/s 82.19% rtx     1.9 Mb/s  1.86% rtx     2.1 Mb/s  1.86% rtx      2.1 Mb/s
   0.05     0.4 Mb/s 45.67% rtx     0.8 Mb/s  5.06% rtx     0.8 Mb/s  5.06% rtx      1.3 Mb/s
```

The Mathis column is the model of Mathis, Semke, Mahdavi and Ott
(1997): rate ≈ (MSS / RTT) × √(3/2) / √p, with an ACK for every segment.
At 1% loss that is 1 200 × 8 / 0.040 × 1.2247 / 0.1 = 2.9 Mb/s, and SACK
with Reno made 3.2. Where the model and the measure part, say why: at
the lowest losses a 4 MiB file is mostly slow start, which the model
leaves out, and the first slow start overflows the queue (hence 7.6%
resent at 0.05% loss); at 5% the timer, which the model also leaves
out, takes over. `--mib 32` gives a steadier table (10.3 s of wall
time here, 5.6 s of CPU, on a loaded machine): SACK with Reno then
made 17.1, 11.1, 6.6, 4.0 and 2.7 Mb/s from 0.05% to 1%, against
Mathis's 13.1, 9.3, 6.6, 4.2 and 2.9.

**2. The bytes sent again.** The `rtx` columns of the same table: the
bytes resent as a share of the file. With SACK they track the loss rate
once slow start is over (0.92% at 1%). Go-back-N resends most of the
file, and more than all of it at 0.5%: its receiver throws away
everything after a hole, the duplicate ACKs inflate NewReno's window so
that new segments go out only to be thrown away, partial ACKs repair one
segment a round trip, and then the timer sends the rest again. That is
why every receiver worth the name holds what arrives out of order.

**3. Over a real socket, against the kernel's TCP.** One process, both
ends over 127.0.0.1, with 5 ms added each way and loss injected in user
space:

```bash
for l in 0 0.001 0.01 0.05; do rudp loopback --mib 4 --loss $l --delay-ms 5; done
```

```text
loopback: 4 MiB, loss 0, delay 5 ms each way, Reno: 40.7 Mb/s in 0.825 s
  resent 118800 bytes (2.83% of the file), fast retransmits 2, timeouts 0, data datagrams dropped 0; digests match
loopback: 4 MiB, loss 0.001, delay 5 ms each way, Reno: 28.8 Mb/s in 1.167 s
loopback: 4 MiB, loss 0.01, delay 5 ms each way, Reno: 7.5 Mb/s in 4.451 s
loopback: 4 MiB, loss 0.05, delay 5 ms each way, Reno: 1.1 Mb/s in 29.697 s
  resent 244800 bytes (5.84% of the file), fast retransmits 87, timeouts 73, data datagrams dropped 196; digests match
```

These four are from the Arm server, with the reference before its FIN
went alone (now it waits for the ACK of the last byte, one round trip
more at the end of each run, 10 ms here). Something was resent with no loss
injected: the socket's receive buffer overflowed, a loss the injector
did not cause. `RcvbufErrors` in the `Udp:` lines of `/proc/net/snmp`
(for the whole machine) rose by 102 over the four runs; in an earlier
run with no loss, before this version of the reference, 25.86% of the
file was resent and the counter rose by 806. Look there in your own
runs, and run each case more than once.

The course has no `iperf3` number on loopback to set beside these: the
Arm server has no `iperf3`. Take that one yourself, on your own machine,
with the same 5 ms each way (`tc qdisc ... netem`, which needs root).

Between two machines the course has one run of each, on the two
laptops over the 1 Gb/s cable, with the reference as it was before its
last corrections: 64 MiB with nothing injected, `rudp` made 635 Mb/s
(one timeout, one fast retransmit), where `iperf3` had measured 941 Mb/s
of TCP on the same cable. With 20 ms and 1% injected on the sender's
data, 16 MiB: Reno 4.3 Mb/s, CUBIC 4.7 Mb/s; Mathis, with a 20 ms RTT,
says 5.9. The kernel's TCP with netem set to 20 ms and 1% on the same
cable (in the lab *From a handshake to soft RoCE*) made about 10 Mb/s
with either; but netem dropped about 0.55% of packets in that run (Run
21: 140 of 25 582), so the two are not at the same loss rate. Explain the rest
of the gap too: the kernel's TCP has delayed ACKs, RACK, tail loss
probes, pacing and a 1 448-byte MSS, and it does not copy every datagram
through a user-space loop.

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
K = ∛((192 − 134.4) / 0.4) = ∛144 ≈ 5.24 s, whatever the RTT.

At a longer RTT (`--rtt-ms 200`) both windows fell to one segment, and
a trace of the sender shows why. With no rate limit every RTT sample
was exactly 200 ms, so the variance term had shrunk to almost nothing
and the RTO was 200.001 ms: one round trip. The lost datagram went out
at 1.2 s with the window it belonged to, which restarted the timer; the
third duplicate ACK started the fast retransmit at 1.4 s, and the timer
expired a microsecond later, a round trip before the resent datagram
could be acknowledged. At 100 ms the 200 ms floor gives the RTO two
round trips, and recovery ends first. Read the trace before you trust a
number.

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
