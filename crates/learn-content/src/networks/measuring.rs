//! Lesson 7: measuring a network: latency, bandwidth, jitter.
//!
//! Its figures: a synchronous step that waits for the slowest of N
//! messages, against one message's latency distribution; a service that
//! stalls, probed by a closed-loop tester and by an open-loop one, with
//! the histograms and percentiles each reports; a run of packets whose
//! delays the reader draws, with RFC 3550's interarrival jitter beside the
//! range, the standard deviation and RFC 3393's delay variation; and
//! parallel TCP streams over a lossy link, as an `iperf3` run would report
//! them under the Mathis model of lesson 2.
//!
//! Sources, read on 9 December 2026: RFC 3550 section 6.4.1 and RFC 3393
//! (rfc-editor.org); iperf 3.20's `src/iperf3.1` and `src/iperf_udp.c`
//! (github.com/esnet/iperf, tag 3.20); perftest's README (the master
//! branch of github.com/linux-rdma/perftest: no tagged README for
//! 25.01.0-0.80 was found); the README of github.com/giltene/wrk2 and of
//! github.com/HdrHistogram/HdrHistogram; nccl-tests' `doc/PERFORMANCE.md`;
//! the OSU Micro-Benchmarks page (mvapich.cse.ohio-state.edu/benchmarks);
//! Linux v7.0's `drivers/infiniband/sw/rxe/rxe_comp.c` and `rxe_resp.c`
//! for the soft RoCE counters. The package versions of sockperf and qperf
//! are from the Ubuntu 26.04 index on laptopone.
//!
//! Run for real: the loopback round trips, `ip -s link` and `nstat` on
//! this server (Ubuntu 26.04.1, kernel 7.0, AArch64, two shared cores);
//! `ping`, `iperf3`, `ss -ti`, `ethtool -S`, `nstat`, `tc netem`,
//! `ib_send_lat`, `ib_write_lat` and `ib_write_bw` on the learner's
//! laptopone and laptoptwo over their 1 Gb/s cable on 9 December 2026
//! (iperf 3.20, perftest 25.01.0+0.80, kernel 7.0.0-48). The OSU
//! benchmarks, nccl-tests, sockperf and qperf were not run. Every rate,
//! delay and size inside a figure is the model's choice.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![measuring()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "lat-tail" => Box::new(Tail::new(spec)),
        "lat-hist" => Box::new(Omission::new(spec)),
        "lat-jitter" => Box::new(Jitter::new(spec)),
        "lat-iperf" => Box::new(Streams::new(spec)),
        _ => return None,
    })
}

// The numbers of the text and the questions.

/// The round trips of the percentile question, in µs, as listed.
const RTTS_US: [u32; 20] = [
    55, 53, 61, 950, 54, 57, 52, 56, 72, 54, 58, 55, 140, 53, 60, 57, 63, 55, 56, 54,
];

/// The nearest-rank percentile: the smallest value with at least
/// `per_mille` thousandths of the values at or below it. `sorted` must be
/// sorted and not empty.
fn nearest<T: Copy>(sorted: &[T], per_mille: usize) -> T {
    let rank = (sorted.len() * per_mille).div_ceil(1000);
    sorted[rank.max(1) - 1]
}

/// The quantile of one message at which the median of the slowest of `n`
/// independent messages sits: P(max ≤ x) = F(x)ⁿ = ½.
fn step_median_quantile(n: u32) -> f64 {
    0.5_f64.powf(1.0 / f64::from(n))
}

/// RFC 3550 section 6.4.1: J(i) = J(i−1) + (|D(i−1, i)| − J(i−1))/16, over
/// transit times in order; the value after each packet, starting at 0.
fn rfc3550(transits: &[f64]) -> Vec<f64> {
    let mut j = 0.0;
    let mut out = vec![0.0];
    for pair in transits.windows(2) {
        let d = (pair[1] - pair[0]).abs();
        j += (d - j) / 16.0;
        out.push(j);
    }
    out
}

/// Bytes of payload in a full TCP segment with timestamps at an MTU of
/// 1 500, and the bytes of line time its frame takes (lesson 1).
const MSS: f64 = 1448.0;
const FRAME: f64 = 1538.0;

/// The Mathis model of lesson 2: bits a second for one Reno flow.
fn mathis_bps(rtt_s: f64, loss: f64) -> f64 {
    MSS * 8.0 / rtt_s * 1.5_f64.sqrt() / loss.sqrt()
}

/// netem's drops in the later single-stream run: 57 of 17 031 sent and 57.
const NETEM_P: f64 = 57.0 / 17_088.0;

/// The laptops' `ss -ti` line during one `iperf3` stream.
const SS_DELIVERY_BPS: f64 = 940_277_488.0;
const SS_RTT_MS: f64 = 2.194;
const SS_CWND: f64 = 264.0;
const SS_UNACKED: f64 = 171.0;

#[allow(clippy::too_many_lines)]
fn measuring() -> Lesson {
    let mut sorted = RTTS_US;
    sorted.sort_unstable();
    let p95 = nearest(&sorted, 950);
    let p50 = nearest(&sorted, 500);
    let p90 = nearest(&sorted, 900);
    let mean = f64::from(RTTS_US.iter().sum::<u32>()) / 20.0;
    let q1000 = step_median_quantile(1000) * 100.0;
    let worked = Omission::worked();
    let (closed, open) = (worked.closed_stats(), worked.open_stats());
    let goodput = 1000.0 * MSS / FRAME;
    let little = SS_DELIVERY_BPS * SS_RTT_MS / 1000.0 / 8.0;
    let five = rfc3550(&[10.0, 12.0, 11.0, 15.0, 15.0]);
    let last_j = five[4];
    let iperf_d = 16.0 * 313.221 - 15.0 * 0.011;
    let lap1 = mathis_bps(0.006_075, 0.01);
    let slow_ratio = Dist::SLOW.quantile(step_median_quantile(69)) / Dist::SLOW.quantile(0.5);
    Lesson::new("networks", "measuring", "Measuring a network: latency, bandwidth, jitter", 35)
        .summary("Measure a link's latency, bandwidth and jitter so that the numbers mean something: report a distribution with its tail, catch coordinated omission, predict what a synchronous step waits for, compute RFC 3550 jitter, read iperf3, perftest and the kernel's counters, and check a result with Little's law.")
        .text(
            r#"
*Topologies* ended on bisection bandwidth and placement: numbers on paper. This lesson is about getting numbers from a real network without fooling yourself. Three of them describe a path, and each hides a trap.

**Latency** is how long a message takes. **One-way** latency, from one host to the other, needs the two hosts' clocks to agree to better than the delay itself. On the learner's two laptops, joined by a 1 Gb/s cable, `timedatectl timesync-status` said on 9 December 2026:

```
laptopone:   Offset: -6.327ms    Jitter: 10.081ms
laptoptwo:   Offset: -21.077ms   Jitter: 9.358ms
```

Each was last found 6 and 21 ms off its time server, over Wi-Fi, with ten milliseconds of jitter; a message crosses the cable in some tens of microseconds. A one-way delay taken from these clocks would be wrong by a thousand times its size. Clusters that need one-way delays synchronise their clocks in hardware with PTP, IEEE 1588. The **round trip**, RTT, sends and receives on one host and reads one clock, so its clock needs no agreement with anyone: that is why almost every tool measures a round trip and many report half of it. perftest's README says it outright: "The latency benchmarks measure round-trip time but report half of that as one-way latency." (`ib_read_lat` and `ib_atomic_lat` excepted: a read is a round trip, and they report all of it; `print_report_lat` sets `rtt_factor` to 1 for them and 2 otherwise.)

Latency is also taken at a **layer**, and the layer decides what is in it. `ping` sends ICMP echo requests that the other host's kernel answers: no program on the far side, no socket, no copy. A TCP echo between two programs adds both sockets, both copies and two wake-ups. An RDMA ping-pong in `ib_send_lat` on a hardware RDMA NIC runs between two user-space programs that never enter the kernel on the way; on soft RoCE every post is a system call (rdma-core 61.0's `rxe_post_send` ends in a `write` to the device's command file) and the kernel does the NIC's work. Say which one you took.
"#,
        )
        .text(
            r#"
**Latency is a distribution**, not a number. This Python 3.14 script times 1 000 round trips of 64 bytes over a TCP connection with `time.monotonic_ns` (the monotonic clock of *Measuring without fooling yourself*), after 100 that it throws away, and prints nearest-rank percentiles:

```python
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
```

`python3 rtt.py loop` on this server (loopback, whose MTU is 65 536; two cores shared with other work, load average 3.0), twice:

```
min 18.4  p50 21.2  p90 22.1  p99 52.2  p99.9 298.0  max 1556.8  mean 23.9
min 16.9  p50 20.0  p90 22.9  p99 51.0  p99.9 314.9  max 422.9  mean 22.3
```

The same script across the laptops' cable, served on laptoptwo and run on laptopone, twice:

```
min 58.2  p50 71.9  p90 132.6  p99 144.9  p99.9 153.0  max 153.5  mean 87.3
min 50.1  p50 53.3  p90 55.4  p99 63.2  p99.9 72.4  max 72.8  mean 53.8
```

These are shapes, not benchmarks. Within each run the median sits near the minimum and the tail stretches far above it: on this server the p99.9 is some fifteen times the median. Between runs the tail is what moves: one loopback maximum was 1 557 µs, the next 423 µs. The mean says nothing of this; on the first loopback run it is 23.9 µs, less than half the p99. Report the minimum, p50, p99, p99.9 and the maximum, the number of samples, and the conditions.

A **percentile** by **nearest rank**: sort the n values; the p-th percentile is the value at rank ⌈p × n / 100⌉, counted from 1. With 1 000 samples the p99 is the 990th, and the p99.9 the 999th: one value above it, so a p99.9 from 1 000 samples rests on two values.
"#,
        )
        .number(
            "pctl",
            &format!(
                "Twenty round trips, in µs, in the order they came: {}. What is their p95 by nearest rank?",
                RTTS_US
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            f64::from(p95),
            "µs",
            &format!(
                "{p95} µs. Sorted, the values run 52, 53, 53, 54, … up to 72, 140 and 950. The rank is ⌈95 × 20 / 100⌉ = 19, and the 19th smallest is {p95}. The p50 is the 10th, {p50} µs, and the p90 the 18th, {p90} µs.
\nThe mean is {} µs, above the p90: one sample of 950 µs pulls it up by 44 µs, from 61.3, while 18 of the 20 round trips took under 75. The mean describes no round trip that happened. The tempting 950 is the maximum, the p100; the p95 of 20 values leaves exactly one above it.",
                tidy(mean, 2)
            ),
        )
        .hint("Sort the twenty values. Rank ⌈0.95 × 20⌉ counted from the smallest.")
        .text(&format!(
            r#"
**Why the tail decides a cluster's speed.** *Measuring without fooling yourself* showed a request that fans out to many backends and waits for the slowest. A training step is the same: an all-reduce, or one layer's all-to-all, finishes when its last message arrives, and every GPU waits for it. With N independent messages whose latency has distribution F, the step's time is the maximum of N draws, and

P(step ≤ x) = F(x)ᴺ.

So the step's median is the latency x at which F(x) = 0.5^(1/N): the {} quantile of one message for N = 1 000, about its p99.93. The rough rule says the step sees the (1 − 1/N) quantile of one message, p99.9 for 1 000; that is the latency the step stays under with probability (1 − 1/N)ᴺ ≈ 1/e, 37%. Either way, with a thousand messages a step the typical step runs at one message's p99.9, and a tail you would ignore on a dashboard is the step time. The running example's ring all-reduce over 16 nodes sends 2 × 15 = 30 rounds of messages from each node; an all-to-all over 64 GPUs, thousands.
"#,
            tidy(step_median_quantile(1000), 5),
        ))
        .figure(
            fig("lat-tail"),
            "One message's latency, and the time of a step that waits for the slowest of N independent messages, on a logarithmic time axis. A message takes 20 µs plus a random wait with a mean of 10 µs; with the slow path on, 1 in 50 messages waits with a mean of 1 ms instead (a retransmission, a busy core): the model's choices. The dashed line is one message's p99; below, the step's median and mean. Slide N or step it by one; pick the tail.",
        )
        .goal(
            "p99n",
            "Find the smallest number of messages for which the step's median reaches one message's p99.",
            fig("lat-tail"),
            "first_past=p99",
            &format!(
                "69 messages. The step's median is at one message's 0.5^(1/N) quantile, which reaches 0.99 when N ≥ ln 0.5 / ln 0.99 = 68.97: 0.5^(1/68) = 0.98986 and 0.5^(1/69) = 0.99000. The same 69 as the fan-out of *Measuring without fooling yourself*, and for the same reason: 0.99⁶⁹ < 0.5 means more than half of all steps contain at least one message beyond the p99.
\nPick the slow path and try again: the answer does not change. The median's quantile depends only on N, never on the distribution, which is why the rule is worth remembering. What the shape changes is how far the p99 is from the median: with the slow path on, one message's p99 is {} while its median is {}, so a step of 69 messages takes some {} times a typical message.",
                us_label(Dist::SLOW.quantile(0.99)),
                us_label(Dist::SLOW.quantile(0.5)),
                tidy(slow_ratio, 0),
            ),
        )
        .hint("P(step ≤ p99) = 0.99ᴺ. When does that fall to one half?")
        .about(
            "stepq",
            "A step waits for 1 000 independent messages. At which percentile of one message's latency does the step's median sit?",
            q1000,
            0.005,
            "th percentile",
            &format!(
                "About the {}th: 0.5^(1/1000) = e^(ln 0.5 / 1000) = e^(−0.000693) = {}. Half of all steps are slower than one message's p99.93.
\nThe rough (1 − 1/N) rule gives the p99.9, close but a little low: P(step ≤ p99.9) = 0.999¹⁰⁰⁰ = 0.368, so the p99.9 is about the step's 37th percentile, below its median. Either way, the p50 or the mean of one message tells you nothing about the step.",
                tidy(q1000, 2),
                tidy(q1000 / 100.0, 6),
            ),
        )
        .hint("P(step ≤ x) = F(x)¹⁰⁰⁰. Set it to one half and solve for F(x).")
        .text(&format!(
            r#"
**Coordinated omission.** Most testers are **closed loop**: send a request, wait for the answer, record the time, send the next. When the system stalls, the tester waits with it, and it sends nothing during the stall. The one request caught in the stall is recorded as slow; the hundreds the tester would have sent meanwhile are never sent and never recorded. The wrk2 README says of such a tester that it "exhibits a strong Coordinated Omission effect": the load generator coordinates with the server and leaves out exactly the bad moments.

Work an example. A service answers in 1 ms, and once every 10 s it stalls for 1 s and answers nothing (a garbage collection, a full queue, a link that flaps). A tester probes it every 10 ms for 100 s.

- **Closed loop**: it sends at a tick, waits for the answer, and sends again at the first tick after the answer. Over 100 s it records {} answers. In each stall exactly one probe waits, about 1 s: 10 slow samples out of {}, 0.11%.
- **Open loop**: it sends at every tick whatever happened, {} probes. The probe sent at the start of a stall waits 1 001 ms, the one 10 ms later 991 ms, and so on: 100 slow probes in each stall, {} in all, 10%.

Before the figure: what p99 does each report?
"#,
            grouped(closed.count as u128),
            grouped(closed.count as u128),
            grouped(open.count as u128),
            grouped(1000),
        ))
        .number(
            "co99",
            "In this example, what p99 does the open-loop tester report, in ms?",
            open.p99 as f64 / 1000.0,
            "ms",
            &format!(
                "{} ms. The 10 000 open-loop samples are 9 000 answers of 1 ms and, from each of the 10 stalls, one each of 1 001, 991, 981, … 11 ms. The p99 is at rank 9 900, the 101st largest. Every slow value occurs 10 times, once per stall, so the 101st largest is the 11th value down from 1 001: 1 001 − 10 × 10 = {} ms.
\nThe closed-loop tester reports a p99 of {} ms and a p99.9 of {} ms: 10 slow values out of 9 001 are fewer than 1% but more than 0.1%. Its mean is {} ms, the open loop's {} ms. The tempting answer, 1 ms, is what the closed-loop tester prints, and it is wrong by a factor of {}: a user arriving at a random moment is stuck in a stall one time in ten.",
                grouped((open.p99 / 1000) as u128),
                grouped((open.p99 / 1000) as u128),
                grouped((closed.p99 / 1000) as u128),
                grouped((closed.p999 / 1000) as u128),
                tidy(closed.mean / 1000.0, 2),
                tidy(open.mean / 1000.0, 1),
                grouped((open.p99 / closed.p99) as u128),
            ),
        )
        .hint("In each 1 s stall the open-loop tester has sent 100 probes. Which of the 1 000 slow values is the 101st largest?")
        .figure(
            fig("lat-hist"),
            "A service that answers every request in exactly 1 ms, except during a stall at the end of every period, when it answers nothing until the stall is over (the model's choices). It is probed for 100 s by a closed-loop tester, which waits for each answer and sends at the first tick after it, and by an open-loop one, which sends at every tick. Each histogram has bars on a logarithmic scale of counts; below each, its percentiles, maximum and mean. Slide the stall and the period; pick the probe interval.",
        )
        .goal(
            "hundred",
            "Make a stall that leaves the closed-loop tester's p99 at 1 ms while the open-loop p99 is at least a hundred times larger.",
            fig("lat-hist"),
            "closed_p99_ms=1&ratio_at_least=100",
            "Any stall of 200 ms or more every 10 s with a probe every 10 ms does it: a stall of S ms catches S/10 open-loop probes of each 1 000, S/100 per cent of them, and once that share passes 1% the open p99 is a stall value: 101 ms at S = 200, 901 ms at S = 1 000. The closed loop still records one slow sample per stall, about 0.11% of its samples, below 1%, so its p99 stays at 1 ms.
\nNow pick a probe every 100 ms: the closed loop sends only about 90 probes a period, one of them slow, more than 1%, and its p99 jumps to the stall. A slower tester is not a better one; it is right here by accident. The open-loop numbers hardly depend on the probe interval: they describe the service, at the moments chosen by the clock and not by the service.",
        )
        .hint("Start from the worked example, a 1 s stall every 10 s probed every 10 ms. What share of each tester's samples are slow?")
        .text(
            r#"
**How to measure without the omission.**

- **Open loop**: send on a schedule fixed in advance, whatever happens to earlier requests, from enough threads or connections that a stall never holds the sender back. wrk2 does this: it sends at a constant rate set with `-R`, and "measures response latency from the time the transmission should have occurred", so a stall shows in every request that should have been sent during it. Its README's example injects a 1.4 s pause into a server: the corrected p99 is 1.27 s, the uncorrected one 6.04 ms.
- **Correct afterwards**: HdrHistogram's `recordValueWithExpectedInterval()` takes the interval at which samples were expected, and for one long sample adds "an appropriate number of additional values", "linearly decreasing in steps of expectedIntervalBetweenValueSamples": exactly the 1 001, 991, 981, … of the example. Gil Tene wrote HdrHistogram, and finished wrk2, which Mike Barker had started from Will Glozer's wrk (the wrk2 README).
- **Warm up** first, as the script above does with 100 round trips: the first ones pay for the connection, the ARP lookup and cold caches. iperf3 has `-O`: "Perform pre-test for n seconds and omit the pre-test statistics, to skip past the TCP slow-start period."
- **Know the clock.** A monotonic clock, never the wall clock, as *Measuring without fooling yourself* showed; its step was 40 ns on this server (clock source `arch_sys_counter`). laptoptwo's kernel uses `tsc` and laptopone's `hpet`, which is slower to read: at microsecond latencies the clock itself is part of what you measure.
- **The rate of probing is a condition.** `ping` from laptopone to laptoptwo, at four rates (`-f`, flooding, needs root):

```
$ ping -c 1000 -i 0.01 10.42.0.1 | tail -1
rtt min/avg/max/mdev = 0.156/0.775/1.232/0.190 ms
$ ping -c 1000 -i 0.2 -w 25 -q 10.42.0.1 | tail -1
rtt min/avg/max/mdev = 0.254/0.912/1.103/0.146 ms
$ ping -c 1000 -i 0.002 -w 25 -q 10.42.0.1 | tail -1
rtt min/avg/max/mdev = 0.125/0.635/1.090/0.165 ms
$ sudo ping -f -c 2000 -q 10.42.0.1 | tail -1
rtt min/avg/max/mdev = 0.026/0.061/11.981/0.373 ms, pipe 2, ipg/ewma 0.073/0.035 ms
```

The second stopped at its 25 s deadline after 125 probes; the others ran all theirs. From the 1 000 `time=` values of the first: p50 0.736 ms, p99 1.16, p99.9 1.22. The closer the probes, the shorter the round trip: 0.912 ms on average at five a second, 0.061 ms flooding, while the Python echo above, sending back to back, had a median of 53 µs. Neither NIC coalesces in hardware (`ethtool -c`: `rx-usecs 0`, `rx-frames 1` on both), and the driver's software deferral, `gro_flush_timeout` 20000 ns with `napi_defer_hard_irqs` 1 in `/sys/class/net/enp3s0/`, is 20 µs, far too little to explain it. The cause is the cores' **idle states**. Between probes a core sleeps in a C-state, and the deeper the state, the longer it takes to wake: cpu0 on laptopone offers C1, C2 and C3 with exit latencies of 1, 18 and 350 µs, laptoptwo C1 to C10 up to 890 µs (`/sys/devices/system/cpu/cpu0/cpuidle/state*/latency`). During 200 probes at five a second, cpu0 entered C3 1 831 times on laptopone and C10 765 times on laptoptwo. Then the same 200 probes with a process on each laptop holding `/dev/cpu_dma_latency` at 0, which keeps every core out of its C-states while the file is open:

```
$ ping -c 200 -i 0.2 -q 10.42.0.1 | tail -1
rtt min/avg/max/mdev = 0.225/0.745/1.162/0.186 ms
$ ping -c 200 -i 0.2 -q 10.42.0.1 | tail -1      # deep states held off on both
rtt min/avg/max/mdev = 0.038/0.044/0.095/0.005 ms
```

Seventeen times faster, and the cores entered nothing but `POLL`. A round trip measured at a low probe rate includes waking a sleeping CPU at each end; under steady traffic they never sleep. Measure at the rate your traffic has, and say how the machines' idle states were set.
"#,
        )
        .text(&format!(
            r#"
**Bandwidth** has three numbers. The **line rate** is what the link signals: 1 000 Mb/s on the laptops' cable (`ethtool enp3s0`: `Speed: 1000Mb/s`). What a tool reports is the data it moved, its **goodput**: at an MTU of 1 500 with TCP timestamps, a full frame takes 1 538 bytes of line time for 1 448 bytes of data (*Frames, packets, segments*), so TCP can deliver at most 1 000 × 1 448 / 1 538 = {} Mb/s. And what a program gets is less again if it reads slowly.

`iperf3` 3.20 runs a server (`iperf3 -s`) and a client that sends to it for 10 s by default (`-t`). Over the cable, on 9 December 2026:

```
$ iperf3 -c 10.42.0.1 -t 5
[ ID] Interval           Transfer     Bitrate         Retr  Cwnd
[  5]   0.00-1.00   sec   114 MBytes   957 Mbits/sec    0    373 KBytes
[  5]   1.00-2.00   sec   112 MBytes   941 Mbits/sec    0    373 KBytes
...
[  5]   0.00-5.00   sec   563 MBytes   944 Mbits/sec    0            sender
[  5]   0.00-5.00   sec   561 MBytes   941 Mbits/sec                  receiver
```

941 Mb/s at the receiver: the cable's goodput, to the megabit. The sender's line counts what it wrote into its socket, some of which was still in flight when it stopped; read the receiver's. `-P 4` ran four streams at 235 Mb/s each, 941 in sum; `-R`, "Reverse the direction of a test, so that the server sends data to the client", 941 again; `--json` gives the same as fields, `end.sum_received.bits_per_second` 940 908 913 on a 2 s run. With no loss, one stream fills this link, and more streams only share it.

During the single-stream run, `ss -tni` on laptopone showed the connection's own view:

```
cubic wscale:10,10 rto:203 rtt:2.194/0.087 mss:1448 pmtu:1500 rcvmss:536 advmss:1448 cwnd:264 ssthresh:55 bytes_sent:296339405 bytes_acked:296091798 segs_out:204658 segs_in:6752 data_segs_out:204656 send 1393881495bps lastrcv:2520 pacing_rate 1672181440bps delivery_rate 940277488bps delivered:204486 busy:2517ms unacked:171 rcv_space:14480 rcv_ssthresh:64088 notsent:1741568 minrtt:0.148 snd_wnd:824320 rcv_wnd:64512
```

The smoothed RTT is 2.194 ms under load against a `minrtt` of 0.148 ms: about 2 ms of queue in front of the link. A `ping` during another such run averaged 1.969 ms, against 0.775 ms idle. A link's latency is a function of its load. `send` is not a measurement: it is cwnd × mss × 8 / rtt, 264 × 1 448 × 8 / 2.194 ms = 1 393 881 495 b/s, what the window would allow. `delivery_rate` is measured.

**Little's law** ties the three: the number of things in a system is their arrival rate times the time each spends in it, L = λW. For a network path, the bytes in flight are the rate times the round trip: the bandwidth-delay product of *TCP*.
"#,
            tidy(goodput, 1),
        ))
        .about(
            "little",
            "From that `ss` line: delivery_rate 940 277 488 b/s and rtt 2.194 ms. By Little's law, how many bytes are in flight?",
            little,
            2_000.0,
            "bytes",
            &format!(
                "About {} bytes: 940 277 488 / 8 = 117 534 686 bytes a second, times 0.002194 s. The same `ss` line counts them another way: `unacked:171` segments of 1 448 bytes are {} bytes sent and not yet acknowledged, within 4%. Two readings agreeing like this is the check: if they had disagreed, one of the numbers would not mean what you thought.
\nThe tempting answer uses `minrtt`, 0.148 ms: 17 395 bytes, what the path holds without a queue. The other {} or so bytes sit in queues in front of the link, and they are why the RTT under load is fifteen times the idle one. The window, `cwnd:264` segments = {} bytes, is larger still: it allows more than is in flight.",
                whole(little),
                whole(SS_UNACKED * MSS),
                whole(little - 17_395.0),
                whole(SS_CWND * MSS),
            ),
        )
        .hint("Bytes a second times seconds. Mind the bits.")
        .figure(
            fig("lat-iperf"),
            "What an `iperf3` TCP run would report over a link with the loss and round trip you set, under lesson 2's Mathis model: each stream averages (MSS/RTT) × C/√p, with Mathis's C = √(3/2) ≈ 1.22 (periodic loss, every segment ACKed; lower with delayed ACKs: Mathis, Semke, Mahdavi and Ott, 1997), at most what a 4 MiB send buffer allows a round trip, and the streams together at most the link's goodput, 1 448 of every 1 538 bytes. The model's choices: Reno's model, an MSS of 1 448, loss events at the rate you pick. Top: the streams filling the link; below, the total for 1 to 32 streams. Pick the link and the loss; slide the round trip and the streams.",
        )
        .goal(
            "streams",
            "On 10 Gb/s with a 1 ms round trip and 1 loss in 10 000 packets, find the fewest streams that fill the link.",
            fig("lat-iperf"),
            "link=10&rtt=1&loss=0.0001&fills=1&fewest=1",
            "7 streams. One stream averages 1 448 × 8 / 0.001 × √1.5 / √0.0001 = 1.42 Gb/s whatever the link, while the link's goodput is 10 × 1 448 / 1 538 = 9.41 Gb/s: 9.41 / 1.42 = 6.6, so 6 streams make 8.5 Gb/s and 7 fill it.
\nThat is what `-P` hides. A run with `-P 8` reports the link full, and says nothing of the loss: each stream backs off on its own losses and the others take up the slack. A single TCP connection would get 1.42 Gb/s. So measure with as many streams as the job uses, and when one stream is short of the link and many are not, look for loss (`Retr` in iperf3, `retrans` in `ss -ti`) before blaming the link.",
        )
        .hint("Compute one stream's Mathis rate, and the link's goodput. Divide.")
        .text(&format!(
            r#"
**The same on the laptops.** `sudo tc qdisc add dev enp3s0 root netem delay 5ms loss 1%` on laptopone made the round trip 6.075 ms on average and was set to drop 1 of every 100 packets it was handed; then 5 s runs, and `sudo tc qdisc del dev enp3s0 root` to remove it:

```
-P 1:   67.6 and 97.8 Mbits/sec receiver (two runs), 434 and 492 Retr
-P 4:   348 Mbits/sec receiver, 1355 Retr
-P 16:  794 Mbits/sec receiver, 3566 Retr
```

The model gives {} Mb/s a stream, so {} for 4 and {} for 16. The shape held: one stream is far below the link and sixteen nearly fill it. The rates did not: the single streams got 67.6 and 97.8 Mb/s, and an hour later, under the same netem, 39.2 Mb/s, 1.7 to 4.2 times the model. CUBIC is not the reason: at this round trip and window it runs in RFC 9438's Reno-friendly region, much like Reno. Nor is TSO: after `sudo ethtool -K enp3s0 tso off gso off` the next run made 37.9 Mb/s. What that later pair of runs did show is the p that Mathis's model needs, the rate of loss events, beside the 1% set: `tc -s qdisc show dev enp3s0` counted `Sent 25766643 bytes 17031 pkt (dropped 57, ...)`, 57 drops in 17 088 packets, {}%, while iperf3 counted 195 retransmissions. With p = {} the model gives {} Mb/s, close to that run's 39.2. Why netem dropped a third of what it was set to, and why the earlier runs did better, these runs do not show. A possible reason, read from the source at Linux 7.0 and not tested here: TCP hands netem packets of several segments each, netem draws one loss for each packet it is given and counts it in `dropped`, while `Sent ... pkt` counts segments as they leave, so the two numbers are in different units and each drop loses several segments, which would fit 195 retransmissions for 57 drops. The first two single-stream runs differ by 45%: random losses make a noisy measurement, and one run is not a result.

**Jitter** is how much the delay varies. `iperf3 -u` sends UDP at the rate `-b` sets ("default 1 Mbit/sec for UDP") and the receiver reports loss and jitter:

```
$ iperf3 -c 10.42.0.1 -u -b 500M -t 5
[  5]   0.00-5.00   sec   298 MBytes   500 Mbits/sec  0.000 ms  0/215870 (0%)  sender
[  5]   0.00-5.00   sec   298 MBytes   500 Mbits/sec  0.017 ms  0/215870 (0%)  receiver
```

The jitter is RFC 3550's (section 6.4.1). For packets i and j sent at Sᵢ and arriving at Rᵢ, D(i, j) = (Rⱼ − Sⱼ) − (Rᵢ − Sᵢ): the change in transit time. After each packet, J(i) = J(i − 1) + (|D(i − 1, i)| − J(i − 1))/16, "the optimal first-order estimator", whose gain of 1/16 "gives a good noise reduction ratio while maintaining a reasonable rate of convergence". iperf 3.20's `iperf_udp.c` does exactly that, with the sender's timestamp in each datagram: `d = transit - sp->prev_transit;` and `sp->jitter += (d - sp->jitter) / 16.0;`. The clocks need not agree: an offset between them is in every transit time and cancels in D. RFC 3393's **IP delay variation**, IPDV, is a second definition: "the difference between the one-way-delay of the selected packets", for pairs you choose, with its sign and without smoothing; it too cancels a constant clock offset, though the RFC still assumes synchronised clocks and treats their skew as an error.

Read the per-second lines, not only the summary. Asked for 1 200 Mb/s, more than the cable carries, the sender on laptopone wrote 957, 956, 119, 0 and 0 Mb/s in its five seconds and then stalled. The kernel log says why: `journalctl -k` on laptopone has `r8169 0000:03:00.0 enp3s0: NETDEV WATCHDOG: CPU: 8: transmit queue 0 timed out 5001 ms` in the seconds after the run, and a line like it after each of the other high-rate runs: the NIC stopped transmitting, and the kernel's watchdog reset it. The receiver's summary said `285 Mbits/sec 313.221 ms 0/175434 (0%)`, but the sender had sent 175 520: iperf3 counts as lost only the gaps before the last datagram it received, so the 86 that never arrived at the end appear nowhere. Compare the two counts yourself, and before trusting any run, read the kernel log. The jitter of 313 ms, after a second-by-second jitter of 0.011 ms, came from one last datagram: by the estimator, |D| = 16 × 313.221 − 15 × 0.011 = {} ms, one transit time five seconds off its predecessor's.
"#,
            tidy(lap1 / 1e6, 1),
            tidy(4.0 * lap1 / 1e6, 0),
            tidy(16.0 * lap1 / 1e6, 0),
            tidy(NETEM_P * 100.0, 2),
            tidy(NETEM_P, 4),
            tidy(mathis_bps(0.006_075, NETEM_P) / 1e6, 0),
            tidy(iperf_d, 0),
        ))
        .figure(
            fig("lat-jitter"),
            "Ten packets sent 20 ms apart, each with a transit time of 10 ms plus the extra delay you give it. Press a packet to cycle its extra delay through 0, 4, 8, 12 and 16 ms (never enough to reorder them, the model's choice), or pick a pattern. Shown: each transit time, RFC 3393's IPDV of each consecutive pair, RFC 3550's jitter J after each packet, and the range and standard deviation of the transit times.",
        )
        .goal(
            "calm",
            "Draw a pattern whose transit times span 16 ms while RFC 3550's jitter after the last packet stays under 1 ms.",
            fig("lat-jitter"),
            "range_at_least=16&j_below=1",
            "A step: some packets at 0 and the rest at 16 ms, such as the pattern \"step\", or any climb made in small steps, early. J sees one change of 16 ms, adds 16/16 = 1 ms, and then decays by 15/16 for each packet that follows without a change: after four more packets it is 0.77 ms, while the range is 16 ms and the standard deviation 8 ms.
\nThat is the definition doing its job: RFC 3550's jitter measures how much the delay changes from one packet to the next, which is what a receiver's playout buffer must absorb, not how far the delay has wandered. A path that moved once, to a longer route or behind a standing queue, has a new delay but no jitter. Alternate 0 and 16 and every pair changes by 16: J climbs towards 16 ms with the same range. A single spike counts twice, up and down. So report which jitter you mean, and give the range or the percentiles of the delay beside it.",
        )
        .hint("J only grows when consecutive packets differ. How few changes can a range of 16 ms be made with?")
        .about(
            "jit5",
            "Five packets have transit times of 10, 12, 11, 15 and 15 ms, and J starts at 0. What is RFC 3550's J after the fifth?",
            last_j,
            0.002,
            "ms",
            &format!(
                "{} ms. The changes |D| are 2, 1, 4 and 0 ms. J = 0 + (2 − 0)/16 = 0.125; then 0.125 + (1 − 0.125)/16 = {}; then + (4 − {})/16 = {}; then + (0 − {})/16 = {}.
\nThe last packet, with no change, still lowers J only by a sixteenth: the estimator remembers. The range of these transit times is 5 ms and the mean of the |D| is 1.75 ms; J, at 0.39 ms, is far below both because four packets are too few for it to converge. With RFC 3550's gain, a constant |D| takes some 16 packets to bring J two thirds of the way there.",
                tidy(last_j, 4),
                tidy(five[2], 4),
                tidy(five[2], 4),
                tidy(five[3], 4),
                tidy(five[3], 4),
                tidy(last_j, 4),
            ),
        )
        .hint("Three of the four steps are J += (|D| − J)/16 with |D| = 1, 4 and 0.")
        .text(
            r#"
**Reading counters instead of sending traffic.** A test adds load; the kernel and the NIC count what already happens, and reading the counts costs nothing.

- `ip -s link show enp3s0`: bytes, packets, errors and drops in each direction, as the driver counts them.
- `ethtool -S enp3s0`: the NIC's and driver's own counters, different for every driver; on the laptops' Realtek `r8169`, `tx_packets`, `rx_missed`, `align_errors` and a few more.
- `nstat`: the kernel's protocol counters (`/proc/net/snmp` and `netstat`), printed as the change since the last call; `nstat -n` sets the starting point, `nstat` prints what changed. Around the 1 000 pings: `IcmpOutEchos 1000`, `IcmpInEchoReps 1000`.
- `ss -ti`: one connection's TCP state, as above.

On this server, around the first loopback run, `ip -s link show lo` counted 2 208 more packets and `nstat` 2 215 more TCP segments out: 1 100 round trips of two segments each, the echo carrying the acknowledgement of the message, plus the handshake, the close and a few segments of the server's other traffic.

The two counts disagree on the laptops. Around the `-P 4` run on laptopone, `ethtool -S` counted `tx_packets` up by 407 049, and `ip -s link` counted TX packets up by 9 553 and bytes up by 590 160 214. The first is the NIC's frames, 1 448 bytes of data each. The second is what the stack handed the driver: with TSO (*Where the kernel costs time*) one packet of up to 64 KiB, about 61 800 bytes on average here, which the NIC cut into some 43 frames. Neither count is wrong; they count different things, and a "packets a second" taken from the wrong one is off by a factor of 43.
"#,
        )
        .text(
            r#"
**RDMA's own tools.** perftest 25.01 has a latency and a bandwidth program for each operation: `ib_send_lat`, `ib_write_lat`, `ib_read_lat`, `ib_send_bw`, `ib_write_bw` and the rest. The server runs without an address, the client names it, and "The SAME OPTIONS must be passed to both server and client". `-d` names the device, `-x` the GID index, `-s` the message size, `-n` the iterations (default 1 000) and `-D` a duration in seconds instead. Over the laptops' soft RoCE devices, `rxe0`, with GID index 1 (`::ffff:10.42.0.x`):

```
$ ib_send_lat -d rxe0 -x 1 -s 64 -n 5000 10.42.0.1
 #bytes #iterations    t_min[usec]    t_max[usec]  t_typical[usec]    t_avg[usec]    t_stdev[usec]   99% percentile[usec]   99.9% percentile[usec]
 64      5000          25.34          157.21       37.89               39.29           4.92            64.64                   83.81
$ ib_write_lat -d rxe0 -x 1 -s 64 -n 5000 10.42.0.1
 64      5000          28.08          132.66       39.69               40.29           3.05            54.77                   81.04
```

Half round trips, so the typical send round trip (the median: `print_report_lat` sorts the samples and takes the middle) is 75.8 µs, about the Python TCP echo's 53 and 72 µs. Soft RoCE is no faster than the kernel's TCP here, because the target's CPU does the NIC's work in software: what makes RDMA fast is the NIC, not the verbs. The same `ib_send_lat` on 9 December, earlier, had a typical of 37.12 µs and a maximum of 77.26 µs; this time 37.89 µs and 157.21: the median repeats, the maximum doubles.

Bandwidth varies more. `ib_write_bw -d rxe0 -x 1 -s 65536 -D 5`, five times in a row, gave an average of 24.96, 110.25, 48.35, 0.00 and 86.58 MiB/s (an earlier run, 82.03). The fast run, 110.25 MiB/s, is 925 Mb/s: the most RoCE can carry on this cable at an MTU of 1 024, where each packet's 1 024 bytes of payload take 82 bytes more of line time (Ethernet's 38 with preamble, gap and FCS, IPv4 20, UDP 8, the RDMA transport header 12, its CRC 4), 1 000 × 1 024 / 1 106 = 926 Mb/s; just under TCP's 941. The soft RoCE counters in `/sys/class/infiniband/rxe0/ports/1/hw_counters`, read around the last four runs, say which had trouble: in the 110.25 run the sender's `completer_retry_err` and the target's `duplicate_request` stayed put; in each slow run the sender retried once or twice and the target counted 85 to 115 duplicate packets, while the sender's `rcvd_seq_err` and the target's `out_of_seq_request` stayed at 0. In the v7.0 source (`rxe_comp.c`, `rxe_resp.c`) a retry of a write comes either from a NAK for a sequence error, which the target sends only after counting `out_of_seq_request`, or from the retransmit timer. A lost data packet is usually revealed by the next one, whose sequence number makes the target send that NAK; the timer fires only when nothing follows. The target's `out_of_seq_request` stayed at 0, so it never sent that NAK: these were timeouts, and the target already had the packets resent to it. Either acknowledgements were lost, or packets and their acknowledgements came later than the retransmit timeout; the counters cannot tell which. The kernel log can: each slow run, the first one included, has a `NETDEV WATCHDOG: ... transmit queue 0 timed out` line of 5.0 to 5.8 s on laptopone, the sender, and the fast run has none. The sender's NIC stopped transmitting for five seconds and was reset. The tool printed a warning of its own as well: `Conflicting CPU frequency values detected: 1114.905000 != 4341.894000. CPU Frequency is not max.` One run would have given any number from 0 to 925 Mb/s.

What a cluster team runs: `qperf` (0.4.11 in Ubuntu 26.04), which measures socket and RDMA latency and bandwidth between two hosts, and `sockperf` (3.7), for sockets; the **OSU Micro-Benchmarks** (`mvapich.cse.ohio-state.edu/benchmarks`), MPI programs such as `osu_latency`, run "in a ping-pong fashion" and reporting "average one-way latency numbers", `osu_bw`, `osu_bibw` and `osu_allreduce`; and NVIDIA's **nccl-tests** (`github.com/NVIDIA/nccl-tests`), such as `./build/all_reduce_perf -b 8 -e 128M -f 2 -g 8`, which report an algorithm bandwidth, size over time, and a **bus bandwidth**, for all-reduce the algorithm bandwidth times 2(n − 1)/n, so that "we can compare it with the hardware peak bandwidth, independently of the number of ranks used". That factor is the 2(N − 1)/N of *Distributed training*. None of these was run for this lesson.
"#,
        )
        .multi(
            "retries",
            "From the five `ib_write_bw` runs and their counters, which conclusions hold?",
            &[
                "A single run of ib_write_bw on these laptops does not measure the link's bandwidth",
                "The slow runs whose counters were read retransmitted after a timeout, not after a NAK",
                "The packets lost in the slow runs never reached the target",
                "The fast run shows that soft RoCE reaches about the cable's TCP goodput",
                "The 0.00 MiB/s run means the cable was down for those five seconds",
            ],
            &[0, 1, 3],
            "Runs from 0 to 110 MiB/s with the same command make any single one meaningless without its counters and its repeats. The sender's retries rose while the target's `out_of_seq_request` did not, and the target sends a sequence-error NAK only after counting it: so the retries came from the retransmit timer. 110.25 MiB/s is 924.8 Mb/s, against at most 926 for RoCE and 941 for TCP on the same cable.
\nThe third is the tempting one, and the counters say the opposite: the target counted duplicates, packets it had already accepted, and never an out-of-sequence one, so it had what was resent; what the sender lacked was an acknowledgement in time. And the cable did not go down: neither NIC counted an error or a miss. What stopped was laptopone's transmit queue, for about 5.5 s, until the kernel's watchdog reset the NIC: its log says so, and the RDMA counters could not.",
        )
        .text(
            r#"
**A measurement plan**, before you run anything:

1. **The question**, in one sentence: "what p99 latency does one GPU's 64 KiB message see on the job's path while the all-reduce runs", not "how fast is the network".
2. **The path and the settings, fixed and written down**: the two hosts, the interfaces, the MTU, the congestion control, offloads, interrupt coalescing, the CPU frequency governor, the tool and its version and every flag.
3. **The load**, open loop at a stated rate, or the job's own pattern; with as many streams as the job has.
4. **Repeat**, at least a few times and at different moments, and keep every run.
5. **Report a distribution**: count, minimum, p50, p99, p99.9 and maximum, with the conditions, and the counters read before and after: retransmissions, drops, errors.
6. **Check it** with an identity: Little's law for what is in flight, the line rate for the goodput, a second counter for the first.
"#,
        )
        .text(
            "**What you can do now**

- Say what one-way latency needs that a round trip does not, and at which layer a tool takes its latency.
- Report latency as a distribution, compute nearest-rank percentiles, and say why the mean hides the tail.
- Predict what a synchronous step of N messages waits for: its median at one message's 0.5^(1/N) quantile.
- Recognise coordinated omission in a closed-loop tester, compute the corrected and uncorrected p99 of a stall, and fix it with an open-loop load or a corrected histogram.
- Run and read `iperf3` (TCP, UDP, `-P`, `-R`, `--json`) and perftest, and say what many streams hide.
- Compute RFC 3550 jitter by hand, and tell it from the range, the standard deviation and RFC 3393's IPDV.
- Read `ip -s link`, `ethtool -S`, `nstat` and `ss -ti`, and check a measurement with Little's law.

Next: the lab, two laptops and a cable.",
        )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// `value` rounded to `places`, without trailing zeros.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn tidy(value: f64, places: usize) -> String {
    let scale = 10_f64.powi(places as i32);
    let value = (value * scale).round() / scale;
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A whole number, grouped.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(value: f64) -> String {
    grouped(value.round().max(0.0) as u128)
}

/// Microseconds as people say them.
fn us_label(us: f64) -> String {
    if us < 999.5 {
        format!("{} \u{00b5}s", tidy(us, 0))
    } else if us < 999_500.0 {
        format!("{} ms", tidy(us / 1000.0, 1))
    } else {
        format!("{} s", tidy(us / 1e6, 2))
    }
}

/// Milliseconds, for values held in whole microseconds.
#[allow(clippy::cast_precision_loss)]
fn ms_label(us: u64) -> String {
    let ms = us as f64 / 1000.0;
    if ms >= 1000.0 {
        format!("{} ms", whole(ms))
    } else {
        format!("{} ms", tidy(ms, 1))
    }
}

// The step that waits for the slowest message: lat-tail.

/// One message's latency: `a` µs plus an exponential wait of mean `m1`,
/// or, with probability `w`, of mean `m2`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Dist {
    a: f64,
    m1: f64,
    w: f64,
    m2: f64,
}

impl Dist {
    const LIGHT: Self = Self {
        a: 20.0,
        m1: 10.0,
        w: 0.0,
        m2: 1000.0,
    };
    const SLOW: Self = Self {
        a: 20.0,
        m1: 10.0,
        w: 0.02,
        m2: 1000.0,
    };

    fn cdf(self, x: f64) -> f64 {
        if x <= self.a {
            return 0.0;
        }
        let t = x - self.a;
        1.0 - (1.0 - self.w) * (-t / self.m1).exp() - self.w * (-t / self.m2).exp()
    }

    /// The latency at which the CDF reaches `p`, by bisection.
    fn quantile(self, p: f64) -> f64 {
        let (mut lo, mut hi) = (self.a, self.a + 60.0 * self.m2.max(self.m1));
        for _ in 0..200 {
            let mid = 0.5 * (lo + hi);
            if self.cdf(mid) < p {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }

    /// The mean of the slowest of `n`: a + ∫ (1 − F(x)ⁿ) dx, by the
    /// trapezoid rule on a grid fine near `a` and coarse far out.
    fn step_mean(self, n: u32) -> f64 {
        let n = f64::from(n);
        let top = self.quantile(1.0 - 1e-9 / n) + self.m1;
        let steps = 40_000;
        let h = (top - self.a) / f64::from(steps);
        let tail = |x: f64| 1.0 - self.cdf(x).powf(n);
        let mut sum = 0.5 * (tail(self.a) + tail(top));
        for i in 1..steps {
            sum += tail(self.a + h * f64::from(i));
        }
        self.a + sum * h
    }
}

/// A step that waits for the slowest of N messages.
#[derive(Clone, Debug)]
pub struct Tail {
    n: u32,
    slow: bool,
}

impl Tail {
    const MAX_N: u32 = 1000;

    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            n: stop(spec.number("n", 10.0), 1, Self::MAX_N),
            slow: spec.flag("slow"),
        }
    }

    fn dist(&self) -> Dist {
        if self.slow { Dist::SLOW } else { Dist::LIGHT }
    }

    fn median(&self) -> f64 {
        self.dist().quantile(step_median_quantile(self.n))
    }

    /// Whether `n` is the smallest count whose step median reaches the
    /// quantile `q` of one message.
    fn first_past(&self, q: f64) -> bool {
        step_median_quantile(self.n) >= q && (self.n == 1 || step_median_quantile(self.n - 1) < q)
    }
}

/// The time axis of lat-tail: 10 µs to 10 ms, logarithmic.
const TAIL_X0: f64 = 24.0;
const TAIL_W: f64 = 360.0;

fn tail_x(us: f64) -> f64 {
    let decades = (us.max(10.0).log10() - 1.0).clamp(0.0, 3.0);
    TAIL_X0 + TAIL_W * decades / 3.0
}

impl Figure for Tail {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let d = self.dist();
        let n = self.n;
        let (p50, p99, p999) = (d.quantile(0.5), d.quantile(0.99), d.quantile(0.999));
        let med = self.median();
        let mean = d.step_mean(n);
        // Two panels of densities over 36 logarithmic bins.
        let bins = 36;
        let edge = |i: u32| 10f64.powf(1.0 + 3.0 * f64::from(i) / f64::from(bins));
        let panels: [(f64, &str, f64); 2] = [(40.0, "One message", 1.0), (150.0, "", f64::from(n))];
        let step_title = if n == 1 {
            "A step of 1 message".to_owned()
        } else {
            format!("A step of {} messages: the slowest", grouped(u128::from(n)))
        };
        for (k, (top, title, power)) in panels.iter().enumerate() {
            let height = 62.0;
            let probs: Vec<f64> = (0..bins)
                .map(|i| d.cdf(edge(i + 1)).powf(*power) - d.cdf(edge(i)).powf(*power))
                .collect();
            let peak = probs.iter().copied().fold(1e-12, f64::max);
            svg.text(
                (8.0, top - 8.0),
                "lf-small lf-bold",
                if k == 0 { title } else { &step_title },
            );
            svg.rect((TAIL_X0, *top, TAIL_W, height), 3.0, "lf-soft");
            let bw = TAIL_W / f64::from(bins);
            for (i, p) in probs.iter().enumerate() {
                if *p <= 0.0 {
                    continue;
                }
                // A floor so that a rare bin still shows.
                let h = (height - 4.0) * (p / peak).max(0.03);
                #[allow(clippy::cast_precision_loss)]
                let x = TAIL_X0 + bw * i as f64;
                svg.rect(
                    (x + 1.0, top + height - h, bw - 2.0, h),
                    1.0,
                    if k == 0 { "lf-c1" } else { "lf-c2" },
                );
            }
            // One message's p99 in both panels.
            let x99 = tail_x(p99);
            svg.line(
                (x99, top - 2.0),
                (x99, top + height),
                "lf-accent-line lf-dash",
            );
        }
        svg.text((tail_x(p99), 26.0), "lf-mid lf-tiny lf-accent", "p99");
        // The step's median, under its panel.
        let xm = tail_x(med);
        svg.line((xm, 150.0), (xm, 216.0), "lf-line");
        svg.text((xm, 226.0), "lf-mid lf-tiny", "median");
        // The axis.
        for (us, label) in [
            (10.0, "10 \u{00b5}s"),
            (100.0, "100 \u{00b5}s"),
            (1000.0, "1 ms"),
            (10_000.0, "10 ms"),
        ] {
            let x = tail_x(us);
            svg.line((x, 102.0), (x, 106.0), "lf-rule");
            let class = if us < 11.0 {
                "lf-tiny lf-muted"
            } else if us > 9_000.0 {
                "lf-end lf-tiny lf-muted"
            } else {
                "lf-mid lf-tiny lf-muted"
            };
            svg.text((x, 115.0), class, label);
        }
        svg.text(
            (8.0, 248.0),
            "lf-small",
            &format!(
                "One message: p50 {}, p99 {}, p99.9 {}",
                us_label(p50),
                us_label(p99),
                us_label(p999)
            ),
        );
        svg.text(
            (8.0, 267.0),
            "lf-small",
            &format!(
                "The step: median {}, mean {}",
                us_label(med),
                us_label(mean)
            ),
        );
        let q = step_median_quantile(n) * 100.0;
        svg.text(
            (8.0, 286.0),
            if q >= 99.0 {
                "lf-small lf-warn"
            } else {
                "lf-small"
            },
            &format!("The step's median is one message's p{}", tidy(q, 2)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "n",
                "Messages a step",
                (1.0, f64::from(Self::MAX_N), 1.0),
                f64::from(self.n),
                grouped(u128::from(self.n)),
            ),
            button("less", "One fewer", self.n > 1),
            button("more", "One more", self.n < Self::MAX_N),
            pick(
                "tail",
                "Tail",
                &["light", "2% slow path"],
                usize::from(self.slow),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("n") {
            self.n = stop(v, 1, Self::MAX_N);
        }
        match action.pressed() {
            Some("less") => self.n = self.n.saturating_sub(1).max(1),
            Some("more") => self.n = (self.n + 1).min(Self::MAX_N),
            _ => {}
        }
        if let Some(i) = action.picked("tail") {
            self.slow = i == 1;
        }
    }

    fn readout(&self) -> String {
        let d = self.dist();
        format!(
            "A step that waits for the slowest of {} takes {} at the median and {} on average; one message's p50 is {}, its p99 {} and its p99.9 {}, so the step's median sits at one message's p{}.",
            if self.n == 1 {
                "1 message".to_owned()
            } else {
                format!("{} messages", grouped(u128::from(self.n)))
            },
            us_label(self.median()),
            us_label(d.step_mean(self.n)),
            us_label(d.quantile(0.5)),
            us_label(d.quantile(0.99)),
            us_label(d.quantile(0.999)),
            tidy(step_median_quantile(self.n) * 100.0, 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "n" => is(want, f64::from(self.n)),
            "slow" => flag(want, self.slow),
            "first_past" => match want {
                "p99" => self.first_past(0.99),
                "p99.9" => self.first_past(0.999),
                _ => false,
            },
            _ => false,
        })
    }
}

// A stalling service, probed closed loop and open loop: lat-hist.

/// Every answer outside a stall takes this long, µs.
const BASE_US: u64 = 1000;
/// The length of a run, µs.
const RUN_US: u64 = 100_000_000;
/// The probe intervals offered, ms.
const PROBES_MS: [u64; 3] = [1, 10, 100];

/// What a tester reports.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stats {
    count: usize,
    slow: usize,
    p50: u64,
    p99: u64,
    p999: u64,
    max: u64,
    /// µs.
    mean: f64,
}

#[allow(clippy::cast_precision_loss)]
fn stats(mut v: Vec<u64>) -> Stats {
    v.sort_unstable();
    let sum: u64 = v.iter().sum();
    Stats {
        count: v.len(),
        slow: v.iter().filter(|&&x| x > BASE_US).count(),
        p50: nearest(&v, 500),
        p99: nearest(&v, 990),
        p999: nearest(&v, 999),
        max: *v.last().unwrap_or(&0),
        mean: sum as f64 / v.len().max(1) as f64,
    }
}

/// A stalling service and its two testers.
#[derive(Clone, Debug)]
pub struct Omission {
    stall_ms: u32,
    every_s: u32,
    probe: usize,
}

impl Omission {
    pub fn new(spec: &FigureSpec) -> Self {
        let probe = PROBES_MS
            .iter()
            .position(|&p| p as f64 >= spec.number("probe", 10.0) - 1e-9)
            .unwrap_or(1);
        Self {
            stall_ms: stop(spec.number("stall", 0.0) / 100.0, 0, 20) * 100,
            every_s: stop(spec.number("every", 10.0), 5, 60),
            probe,
        }
    }

    /// The lesson's worked example: 1 s every 10 s, a probe every 10 ms.
    fn worked() -> Self {
        Self {
            stall_ms: 1000,
            every_s: 10,
            probe: 1,
        }
    }

    fn probe_us(&self) -> u64 {
        PROBES_MS[self.probe] * 1000
    }

    /// When a request sent at `at` µs is answered: a stall fills the end of
    /// each period, and what arrives in it waits for its end.
    fn answer(&self, at: u64) -> u64 {
        let period = u64::from(self.every_s) * 1_000_000;
        let stall = u64::from(self.stall_ms) * 1000;
        let phase = at % period;
        if stall > 0 && phase >= period - stall {
            at - phase + period + BASE_US
        } else {
            at + BASE_US
        }
    }

    /// The closed-loop tester: send, wait, send at the first tick after.
    fn closed(&self) -> Vec<u64> {
        let tick = self.probe_us();
        let mut out = Vec::new();
        let mut t = 0;
        while t < RUN_US {
            let r = self.answer(t);
            out.push(r - t);
            t = r.div_ceil(tick) * tick;
        }
        out
    }

    /// The open-loop tester: send at every tick.
    fn open(&self) -> Vec<u64> {
        let tick = self.probe_us();
        (0..RUN_US / tick)
            .map(|k| self.answer(k * tick) - k * tick)
            .collect()
    }

    fn closed_stats(&self) -> Stats {
        stats(self.closed())
    }

    fn open_stats(&self) -> Stats {
        stats(self.open())
    }
}

/// Histogram bins, µs: a 1-2-5 ladder from 1 ms to 5 s.
const HIST_EDGES: [u64; 12] = [
    1000, 2000, 5000, 10_000, 20_000, 50_000, 100_000, 200_000, 500_000, 1_000_000, 2_000_000,
    5_000_000,
];

fn histogram(v: &[u64]) -> [usize; 11] {
    let mut out = [0; 11];
    for &x in v {
        let i = HIST_EDGES
            .windows(2)
            .position(|w| x >= w[0] && x < w[1])
            .unwrap_or(10);
        out[i] += 1;
    }
    out
}

impl Figure for Omission {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "Answers in 1 ms; stalls {} ms every {} s",
                grouped(u128::from(self.stall_ms)),
                self.every_s
            ),
        );
        // One period: normal service, then the stall.
        let (x0, w) = (8.0, 384.0);
        let share = f64::from(self.stall_ms) / (f64::from(self.every_s) * 1000.0);
        let sw = (w * share).max(if self.stall_ms > 0 { 3.0 } else { 0.0 });
        svg.rect((x0, 26.0, w - sw, 20.0), 3.0, "lf-c1");
        svg.text((x0 + 6.0, 40.0), "lf-tiny", "one period: answers in 1 ms");
        if sw > 0.0 {
            svg.rect((x0 + w - sw, 26.0, sw, 20.0), 3.0, "lf-fill-bad");
            svg.text((x0 + w - sw - 4.0, 58.0), "lf-end lf-tiny lf-bad", "stall");
        }
        let closed = self.closed();
        let open = self.open();
        let panels = [
            (72.0, "Closed loop: waits for each answer", &closed, "lf-c2"),
            (196.0, "Open loop: sends at every tick", &open, "lf-c3"),
        ];
        let top_count = histogram(&open)
            .iter()
            .chain(histogram(&closed).iter())
            .copied()
            .max()
            .unwrap_or(1)
            .max(1);
        let scale = |c: usize| ((c as f64) + 1.0).log10() / ((top_count as f64) + 1.0).log10();
        for (top, title, values, class) in panels {
            let st = stats(values.clone());
            svg.text(
                (8.0, top + 4.0),
                "lf-small lf-bold",
                &format!("{title} ({})", grouped(st.count as u128)),
            );
            let (bx, bw, bh) = (8.0, 34.0, 52.0);
            let base = top + 12.0 + bh;
            for (i, c) in histogram(values).iter().enumerate() {
                let x = bx + bw * i as f64 + 6.0;
                svg.rect((x, top + 12.0, bw - 4.0, bh), 2.0, "lf-soft");
                if *c > 0 {
                    let h = (bh * scale(*c)).max(2.0);
                    svg.rect((x, base - h, bw - 4.0, h), 2.0, class);
                    svg.text(
                        (x + (bw - 4.0) / 2.0, (base - h - 2.0).max(top + 22.0)),
                        "lf-mid lf-tiny",
                        &grouped(*c as u128),
                    );
                }
            }
            for (i, label) in [(0, "1 ms"), (3, "10"), (6, "100"), (9, "1 s")] {
                let x = bx + bw * f64::from(i) + 6.0;
                svg.text((x, base + 11.0), "lf-tiny lf-muted", label);
            }
            svg.text(
                (8.0, base + 26.0),
                if st.p99 > BASE_US {
                    "lf-small lf-warn"
                } else {
                    "lf-small"
                },
                &format!(
                    "p50 {}, p99 {}, p99.9 {}, max {}, mean {}",
                    ms_label(st.p50).trim_end_matches(" ms"),
                    ms_label(st.p99).trim_end_matches(" ms"),
                    ms_label(st.p999).trim_end_matches(" ms"),
                    ms_label(st.max).trim_end_matches(" ms"),
                    ms_label(st.mean.round() as u64)
                ),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "stall",
                "Stall",
                (0.0, 2000.0, 100.0),
                f64::from(self.stall_ms),
                format!("{} ms", grouped(u128::from(self.stall_ms))),
            ),
            slider(
                "every",
                "Every",
                (5.0, 60.0, 1.0),
                f64::from(self.every_s),
                format!("{} s", self.every_s),
            ),
            pick(
                "probe",
                "A probe every",
                &["1 ms", "10 ms", "100 ms"],
                self.probe,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("stall") {
            self.stall_ms = stop(v / 100.0, 0, 20) * 100;
        }
        if let Some(v) = action.set("every") {
            self.every_s = stop(v, 5, 60);
        }
        if let Some(i) = action.picked("probe") {
            self.probe = i.min(PROBES_MS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let (c, o) = (self.closed_stats(), self.open_stats());
        format!(
            "With a {} stall every {} s and a probe every {} ms, the closed-loop tester records {} answers, {} of them slow, and reports a p99 of {} and a maximum of {}; the open-loop tester records {}, {} slow, and reports a p99 of {} and a mean of {}.",
            ms_label(u64::from(self.stall_ms) * 1000),
            self.every_s,
            PROBES_MS[self.probe],
            grouped(c.count as u128),
            grouped(c.slow as u128),
            ms_label(c.p99),
            ms_label(c.max),
            grouped(o.count as u128),
            grouped(o.slow as u128),
            ms_label(o.p99),
            us_label(o.mean),
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        let (c, o) = (self.closed_stats(), self.open_stats());
        all_wanted(goal, |key, want| match key {
            "stall" => is(want, f64::from(self.stall_ms)),
            "every" => is(want, f64::from(self.every_s)),
            "probe" => is(want, PROBES_MS[self.probe] as f64),
            "closed_p99_ms" => is(want, c.p99 as f64 / 1000.0),
            "ratio_at_least" => want
                .parse::<f64>()
                .is_ok_and(|r| o.p99 as f64 >= r * c.p99 as f64),
            _ => false,
        })
    }
}

// Jitter by RFC 3550 and its rivals: lat-jitter.

/// The extra delays a packet cycles through, ms.
const EXTRA_MS: [f64; 5] = [0.0, 4.0, 8.0, 12.0, 16.0];
const PACKETS: usize = 10;
const TRANSIT_MS: f64 = 10.0;
const PATTERNS: [[u8; PACKETS]; 4] = [
    [0; PACKETS],
    [0, 0, 0, 0, 0, 4, 4, 4, 4, 4],
    [0, 4, 0, 4, 0, 4, 0, 4, 0, 4],
    [0, 0, 0, 0, 4, 0, 0, 0, 0, 0],
];

/// Ten packets and their delays.
#[derive(Clone, Debug)]
pub struct Jitter {
    levels: [u8; PACKETS],
    pattern: usize,
}

impl Jitter {
    pub fn new(spec: &FigureSpec) -> Self {
        let pattern = match spec.text("pattern", "flat") {
            "step" => 1,
            "alternate" => 2,
            "spike" => 3,
            _ => 0,
        };
        Self {
            levels: PATTERNS[pattern],
            pattern,
        }
    }

    fn transits(&self) -> Vec<f64> {
        self.levels
            .iter()
            .map(|&l| TRANSIT_MS + EXTRA_MS[usize::from(l)])
            .collect()
    }

    fn range(&self) -> f64 {
        let t = self.transits();
        let max = t.iter().copied().fold(f64::MIN, f64::max);
        let min = t.iter().copied().fold(f64::MAX, f64::min);
        max - min
    }

    /// The population standard deviation of the transit times.
    #[allow(clippy::cast_precision_loss)]
    fn std_dev(&self) -> f64 {
        let t = self.transits();
        let n = t.len() as f64;
        let mean = t.iter().sum::<f64>() / n;
        (t.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt()
    }

    fn j_last(&self) -> f64 {
        *rfc3550(&self.transits()).last().unwrap_or(&0.0)
    }
}

impl Figure for Jitter {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let t = self.transits();
        let j = rfc3550(&t);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            "Transit time of each packet, ms (press one)",
        );
        let (x0, col) = (24.0, 37.0);
        let (top, h) = (28.0, 110.0);
        let y_of = |ms: f64| top + h - h * (ms - 0.0) / 28.0;
        for (i, ms) in t.iter().enumerate() {
            let x = x0 + col * i as f64;
            let level = self.levels[i];
            let label = format!(
                "Packet {}: transit {} ms; press for more delay",
                i + 1,
                tidy(*ms, 0)
            );
            svg.hit(&format!("pkt:{i}"), &label, |s| {
                s.rect((x, top, col - 5.0, h), 3.0, "lf-bit");
                s.rect(
                    (x + 4.0, y_of(*ms), col - 13.0, top + h - y_of(*ms)),
                    2.0,
                    if level == 0 { "lf-c1" } else { "lf-fill-warn" },
                );
            });
            svg.text(
                (x + (col - 5.0) / 2.0, y_of(*ms) - 4.0),
                "lf-mid lf-tiny",
                &tidy(*ms, 0),
            );
            svg.text(
                (x + (col - 5.0) / 2.0, top + h + 12.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{}", i + 1),
            );
        }
        // IPDV of consecutive pairs, between the columns.
        svg.text((8.0, 172.0), "lf-tiny lf-muted", "IPDV");
        for i in 1..PACKETS {
            let x = x0 + col * i as f64 - 2.5;
            let d = t[i] - t[i - 1];
            let text = if d > 0.0 {
                format!("+{}", tidy(d, 0))
            } else {
                tidy(d, 0)
            };
            svg.text((x, 186.0), "lf-mid lf-tiny", &text);
        }
        // J after each packet.
        let (jt, jh) = (198.0, 64.0);
        svg.rect((x0, jt, col * PACKETS as f64 - 5.0, jh), 3.0, "lf-soft");
        svg.text(
            (x0 + 4.0, jt + 12.0),
            "lf-tiny lf-muted",
            "RFC 3550 jitter J, 0 to 8 ms",
        );
        let jy = |v: f64| jt + jh - jh * (v / 8.0).min(1.0);
        let pts: Vec<String> = j
            .iter()
            .enumerate()
            .map(|(i, v)| format!("{},{}", x0 + col * i as f64 + (col - 5.0) / 2.0, jy(*v)))
            .collect();
        svg.path(&format!("M{}", pts.join(" L")), "lf-none lf-accent-line");
        for (i, v) in j.iter().enumerate() {
            svg.circle(
                (x0 + col * i as f64 + (col - 5.0) / 2.0, jy(*v)),
                2.5,
                "lf-dot",
            );
        }
        svg.text(
            (8.0, 288.0),
            "lf-small",
            &format!(
                "Range {} ms, standard deviation {} ms",
                tidy(self.range(), 1),
                tidy(self.std_dev(), 2)
            ),
        );
        let jl = self.j_last();
        svg.text(
            (8.0, 308.0),
            if jl < 1.0 {
                "lf-small lf-good"
            } else {
                "lf-small"
            },
            &format!("RFC 3550 jitter after packet 10: {} ms", tidy(jl, 2)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![pick(
            "pattern",
            "Pattern",
            &["flat", "step", "every other", "one spike"],
            self.pattern,
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("pattern") {
            self.pattern = i.min(PATTERNS.len() - 1);
            self.levels = PATTERNS[self.pattern];
        }
        if let Some(i) = action.hit("pkt:").and_then(|s| s.parse::<usize>().ok())
            && i < PACKETS
        {
            self.levels[i] = (self.levels[i] + 1) % 5;
        }
    }

    fn readout(&self) -> String {
        let t = self.transits();
        let ipdv: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).collect();
        let lo = ipdv.iter().copied().fold(f64::MAX, f64::min);
        let hi = ipdv.iter().copied().fold(f64::MIN, f64::max);
        format!(
            "Transit times span {} ms with a standard deviation of {} ms; RFC 3393's IPDV of consecutive pairs runs from {} to {} ms, and RFC 3550's jitter after the tenth packet is {} ms.",
            tidy(self.range(), 1),
            tidy(self.std_dev(), 2),
            tidy(lo, 0),
            tidy(hi, 0),
            tidy(self.j_last(), 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| {
            let Ok(v) = want.parse::<f64>() else {
                return false;
            };
            match key {
                "range_at_least" => self.range() >= v - 1e-9,
                "j_below" => self.j_last() < v,
                "j_above" => self.j_last() > v,
                _ => false,
            }
        })
    }
}

// Parallel TCP streams over a lossy link: lat-iperf.

const LINKS_GBPS: [f64; 3] = [1.0, 10.0, 100.0];
const STREAM_RTTS_MS: [f64; 9] = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0];
const LOSSES: [f64; 5] = [0.0, 1e-5, 1e-4, 1e-3, 1e-2];
/// A stream's send buffer: the server's largest `tcp_wmem` (lesson 2).
const SNDBUF_BYTES: f64 = 4_194_304.0;
const MAX_STREAMS: u32 = 32;

/// What limits one stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Limit {
    Loss,
    Buffer,
}

/// Streams over a link, as iperf3 would report them.
#[derive(Clone, Debug)]
pub struct Streams {
    link: usize,
    rtt: usize,
    loss: usize,
    n: u32,
}

impl Streams {
    pub fn new(spec: &FigureSpec) -> Self {
        let near = |list: &[f64], want: f64| {
            list.iter()
                .position(|&v| v >= want * (1.0 - 1e-9))
                .unwrap_or(list.len() - 1)
        };
        Self {
            link: near(&LINKS_GBPS, spec.number("link", 10.0)),
            rtt: near(&STREAM_RTTS_MS, spec.number("rtt", 1.0)),
            loss: near(&LOSSES, spec.number("loss", 1e-4)),
            n: stop(spec.number("streams", 1.0), 1, MAX_STREAMS),
        }
    }

    /// The link's goodput, b/s.
    fn cap(&self) -> f64 {
        LINKS_GBPS[self.link] * 1e9 * MSS / FRAME
    }

    /// One stream's limit, b/s, and what sets it.
    fn per_stream(&self) -> (f64, Limit) {
        let rtt = STREAM_RTTS_MS[self.rtt] / 1000.0;
        let buffer = SNDBUF_BYTES * 8.0 / rtt;
        let p = LOSSES[self.loss];
        let loss = if p > 0.0 {
            mathis_bps(rtt, p)
        } else {
            f64::INFINITY
        };
        if loss < buffer {
            (loss, Limit::Loss)
        } else {
            (buffer, Limit::Buffer)
        }
    }

    fn total_for(&self, n: u32) -> f64 {
        (f64::from(n) * self.per_stream().0).min(self.cap())
    }

    fn fills_with(&self, n: u32) -> bool {
        f64::from(n) * self.per_stream().0 >= self.cap() * (1.0 - 1e-12)
    }
}

fn rate_label(bps: f64) -> String {
    if bps >= 1e9 {
        format!("{} Gb/s", tidy(bps / 1e9, 2))
    } else {
        format!("{} Mb/s", tidy(bps / 1e6, 1))
    }
}

fn loss_label(p: f64) -> String {
    if p == 0.0 {
        "no loss".to_owned()
    } else {
        format!("1 in {}", whole(1.0 / p))
    }
}

impl Figure for Streams {
    fn size(&self) -> (u32, u32) {
        (400, 316)
    }

    #[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let cap = self.cap();
        let (per, limit) = self.per_stream();
        let total = self.total_for(self.n);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} Gb/s link, RTT {} ms, {}",
                tidy(LINKS_GBPS[self.link], 0),
                tidy(STREAM_RTTS_MS[self.rtt], 1),
                loss_label(LOSSES[self.loss])
            ),
        );
        // The link, filled by the streams.
        let (x0, w) = (8.0, 384.0);
        svg.rect((x0, 28.0, w, 30.0), 3.0, "lf-box");
        let each = (per.min(cap / f64::from(self.n)) / cap) * w;
        for i in 0..self.n {
            let x = x0 + each * f64::from(i);
            if x >= x0 + w - 0.5 {
                break;
            }
            let ww = each.min(x0 + w - x);
            svg.rect(
                (x + 0.5, 30.0, (ww - 1.0).max(0.8), 26.0),
                1.5,
                if i % 2 == 0 { "lf-c1" } else { "lf-c2" },
            );
        }
        svg.text(
            (x0, 72.0),
            "lf-tiny lf-muted",
            &format!("the link's goodput, {}", rate_label(cap)),
        );
        svg.text(
            (8.0, 92.0),
            "lf-small",
            &format!(
                "One stream: at most {}, set by {}",
                rate_label(per),
                match limit {
                    Limit::Loss => "loss",
                    Limit::Buffer => "its send buffer",
                }
            ),
        );
        let fills = self.fills_with(self.n);
        svg.text(
            (8.0, 111.0),
            if fills {
                "lf-small lf-good"
            } else {
                "lf-small"
            },
            &format!(
                "{} {}: iperf3 reports about {}",
                self.n,
                if self.n == 1 { "stream" } else { "streams" },
                rate_label(total)
            ),
        );
        // The total for 1 to 32 streams.
        let (ct, chh) = (130.0, 140.0);
        svg.text(
            (8.0, ct),
            "lf-tiny lf-muted",
            "receiver's total for 1 to 32 streams",
        );
        let base = ct + 10.0 + chh;
        let bw = w / f64::from(MAX_STREAMS);
        for k in 1..=MAX_STREAMS {
            let tot = self.total_for(k);
            let h = (chh * tot / cap).max(1.0);
            let x = x0 + bw * f64::from(k - 1);
            let class = if k == self.n {
                "lf-on"
            } else if self.fills_with(k) {
                "lf-fill-good"
            } else {
                "lf-c2"
            };
            svg.rect((x + 1.0, base - h, bw - 2.0, h), 1.0, class);
        }
        svg.line(
            (x0, ct + 10.0),
            (x0 + w, ct + 10.0),
            "lf-accent-line lf-dash",
        );
        svg.text((x0 + w, ct), "lf-end lf-tiny lf-accent", "link full");
        svg.line((x0, base), (x0 + w, base), "lf-rule");
        for (k, label) in [(1u32, "1"), (8, "8"), (16, "16"), (32, "32")] {
            let x = x0 + bw * (f64::from(k) - 0.5);
            svg.text((x, base + 12.0), "lf-mid lf-tiny lf-muted", label);
        }
        svg.text(
            (8.0, base + 30.0),
            "lf-small",
            &format!(
                "{} of the link's goodput",
                if fills {
                    "all".to_owned()
                } else {
                    format!("{}%", tidy(total / cap * 100.0, 1))
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "link",
                "Link",
                &["1 Gb/s", "10 Gb/s", "100 Gb/s"],
                self.link,
            ),
            slider(
                "rtt",
                "Round trip",
                (0.0, (STREAM_RTTS_MS.len() - 1) as f64, 1.0),
                self.rtt as f64,
                format!("{} ms", tidy(STREAM_RTTS_MS[self.rtt], 1)),
            ),
            pick(
                "loss",
                "Loss",
                &[
                    "none",
                    "1 in 100 000",
                    "1 in 10 000",
                    "1 in 1 000",
                    "1 in 100",
                ],
                self.loss,
            ),
            slider(
                "streams",
                "Streams (-P)",
                (1.0, f64::from(MAX_STREAMS), 1.0),
                f64::from(self.n),
                format!("{}", self.n),
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("link") {
            self.link = i.min(LINKS_GBPS.len() - 1);
        }
        if let Some(v) = action.set("rtt") {
            self.rtt = stop(v, 0, STREAM_RTTS_MS.len() as u32 - 1) as usize;
        }
        if let Some(i) = action.picked("loss") {
            self.loss = i.min(LOSSES.len() - 1);
        }
        if let Some(v) = action.set("streams") {
            self.n = stop(v, 1, MAX_STREAMS);
        }
    }

    fn readout(&self) -> String {
        let (per, limit) = self.per_stream();
        format!(
            "Over a {} Gb/s link with a round trip of {} ms and {}, one stream averages at most {}, set by {}, so {} would make iperf3 report about {} of the link's {}.",
            tidy(LINKS_GBPS[self.link], 0),
            tidy(STREAM_RTTS_MS[self.rtt], 1),
            loss_label(LOSSES[self.loss]),
            rate_label(per),
            match limit {
                Limit::Loss => "loss",
                Limit::Buffer => "its send buffer",
            },
            if self.n == 1 {
                "1 stream".to_owned()
            } else {
                format!("{} streams", self.n)
            },
            rate_label(self.total_for(self.n)),
            rate_label(self.cap()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "link" => is(want, LINKS_GBPS[self.link]),
            "rtt" => is(want, STREAM_RTTS_MS[self.rtt]),
            "loss" => is(want, LOSSES[self.loss]),
            "streams" => is(want, f64::from(self.n)),
            "fills" => flag(want, self.fills_with(self.n)),
            "fewest" => flag(want, self.n == 1 || !self.fills_with(self.n - 1)),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_numbers_of_the_text() {
        // The percentile question.
        let mut v = RTTS_US;
        v.sort_unstable();
        assert_eq!(v[0], 52);
        assert_eq!(
            (nearest(&v, 950), nearest(&v, 500), nearest(&v, 900)),
            (140, 56, 72)
        );
        assert_eq!(RTTS_US.iter().sum::<u32>(), 2115);
        assert_eq!(tidy(2115.0 / 20.0, 2), "105.75");
        // Nearest rank on 1 000 samples: the 990th and the 999th.
        let k: Vec<u32> = (1..=1000).collect();
        assert_eq!(
            (nearest(&k, 990), nearest(&k, 999), nearest(&k, 500)),
            (990, 999, 500)
        );
        // The step's quantile.
        assert_eq!(tidy(step_median_quantile(1000), 5), "0.99931");
        assert_eq!(tidy(step_median_quantile(1000) * 100.0, 2), "99.93");
        assert_eq!(tidy(step_median_quantile(1000), 6), "0.999307");
        assert_eq!(tidy(0.999_f64.powi(1000), 3), "0.368");
        assert!(step_median_quantile(69) >= 0.99 && step_median_quantile(68) < 0.99);
        assert_eq!(tidy(0.5_f64.ln() / 0.99_f64.ln(), 2), "68.97");
        assert_eq!(tidy(step_median_quantile(68), 5), "0.98986");
        // Goodput of the laptops' cable.
        assert_eq!(tidy(1000.0 * MSS / FRAME, 1), "941.5");
        // Little's law from the ss line, and its own counts.
        let little = SS_DELIVERY_BPS * SS_RTT_MS / 1000.0 / 8.0;
        assert_eq!(whole(little), whole(257_871.0));
        assert!((SS_UNACKED * MSS - 247_608.0).abs() < 1e-9);
        assert!((little / (SS_UNACKED * MSS) - 1.0) < 0.05);
        assert_eq!(whole(SS_DELIVERY_BPS * 0.000_148 / 8.0), whole(17_395.0));
        assert_eq!(whole(SS_CWND * MSS), whole(382_272.0));
        // ss's "send" is cwnd × mss × 8 / rtt.
        assert_eq!(
            whole(SS_CWND * MSS * 8.0 / (SS_RTT_MS / 1000.0)),
            whole(1_393_881_495.0)
        );
        assert_eq!(tidy(2.194 / 0.148, 0), "15");
        // RFC 3550 over five packets.
        let j = rfc3550(&[10.0, 12.0, 11.0, 15.0, 15.0]);
        assert_eq!(j.len(), 5);
        assert!((j[1] - 0.125).abs() < 1e-12);
        assert_eq!(tidy(j[2], 4), "0.1797");
        assert_eq!(tidy(j[3], 4), "0.4185");
        assert_eq!(tidy(j[4], 4), "0.3923");
        // 1 − (15/16)^16 ≈ two thirds.
        assert_eq!(tidy(1.0 - (15.0_f64 / 16.0).powi(16), 2), "0.64");
        // iperf3's jitter after one late datagram.
        assert_eq!(tidy(16.0 * 313.221 - 15.0 * 0.011, 0), "5011");
        // The laptops under netem, under the Mathis model.
        let one = mathis_bps(0.006_075, 0.01);
        assert_eq!(tidy(one / 1e6, 1), "23.4");
        assert_eq!(tidy(4.0 * one / 1e6, 0), "93");
        assert_eq!(tidy(16.0 * one / 1e6, 0), "374");
        assert_eq!(tidy(97.8 / 67.6, 2), "1.45");
        assert_eq!(tidy(39.2 / one * 1e6, 1), "1.7");
        assert_eq!(tidy(97.8 / one * 1e6, 1), "4.2");
        assert_eq!(tidy(NETEM_P * 100.0, 2), "0.33");
        assert_eq!(tidy(NETEM_P, 4), "0.0033");
        assert_eq!(tidy(mathis_bps(0.006_075, NETEM_P) / 1e6, 0), "40");
        // RoCE's ceiling at a path MTU of 1 024: 82 bytes of overhead.
        assert_eq!(38 + 20 + 8 + 12 + 4, 82);
        assert_eq!(tidy(1000.0 * 1024.0 / 1106.0, 0), "926");
        // The UDP tail iperf3 never counts.
        assert_eq!(175_520 - 175_434, 86);
        // Idle states held off: seventeen times faster.
        assert_eq!(tidy(0.745 / 0.044, 0), "17");
        // The 950 µs sample's pull on the mean.
        assert_eq!(tidy(f64::from(2115 - 950) / 19.0, 1), "61.3");
        assert_eq!(tidy(105.75 - f64::from(2115 - 950) / 19.0, 0), "44");
        // 58.4 MiB in 1 448-byte segments, and 492 retransmissions.
        let segs = 61.2 * 1_048_576.0 / MSS;
        assert_eq!((segs / 100.0).round(), 443.0);
        assert_eq!(tidy(492.0 / segs * 100.0, 1), "1.1");
        // The TSO count on laptopone.
        assert_eq!(tidy(590_160_214.0 / 9553.0, 0), "61777");
        assert_eq!(tidy(407_049.0 / 9553.0, 0), "43");
        // perftest: half round trips; ib_write_bw's best run in Mb/s.
        assert_eq!(tidy(37.89 * 2.0, 1), "75.8");
        assert_eq!(tidy(110.25 * 1_048_576.0 * 8.0 / 1e6, 1), "924.8");
        // The loopback counts: 1 100 round trips, two segments each.
        assert_eq!(1100 * 2, 2200);
        assert_eq!(3_785_029 - 3_782_821, 2208);
        // The fan-out of a step: the p99 of the slow-path distribution.
        assert_eq!(tidy(Dist::SLOW.quantile(0.99), 0), "713");
        assert_eq!(tidy(Dist::SLOW.quantile(0.5), 0), "27");
    }

    #[test]
    fn the_worked_stall_example() {
        let w = Omission::worked();
        let c = w.closed_stats();
        let o = w.open_stats();
        assert_eq!((c.count, c.slow), (9001, 10));
        assert_eq!(
            (c.p50, c.p99, c.p999, c.max),
            (1000, 1000, 1_001_000, 1_001_000)
        );
        assert_eq!(tidy(c.mean / 1000.0, 2), "2.11");
        assert_eq!((o.count, o.slow), (10_000, 1000));
        assert_eq!((o.p50, o.p99, o.max), (1000, 901_000, 1_001_000));
        assert_eq!(tidy(o.mean / 1000.0, 1), "51.5");
        assert_eq!(o.p99 / c.p99, 901);
        // The p95 of the open loop: the 501st largest.
        let mut v = w.open();
        v.sort_unstable();
        assert_eq!(nearest(&v, 950), 501_000);
        // A request in the stall waits for its end.
        assert_eq!(w.answer(9_000_000), 10_001_000);
        assert_eq!(w.answer(9_990_000), 10_001_000);
        assert_eq!(w.answer(8_990_000), 8_991_000);
    }

    #[test]
    fn a_stall_hides_from_the_closed_loop() {
        let mut f = Omission::new(&fig("lat-hist"));
        let goal = "closed_p99_ms=1&ratio_at_least=100";
        assert!(!f.reached(goal));
        assert!(f.draw().contains("Closed loop"));
        f.act(&set("stall", 100.0));
        assert!(!f.reached(goal), "100 ms: 1% of the open loop only");
        f.act(&set("stall", 200.0));
        assert!(f.reached(goal));
        f.act(&set("stall", 1000.0));
        assert!(f.reached("stall=1000&every=10&probe=10&closed_p99_ms=1&ratio_at_least=100"));
        assert!(f.readout().contains("901 ms"));
        // A slower probe puts the stall into the closed loop's p99.
        f.act(&choose("probe", 2));
        let c = f.closed_stats();
        assert!(c.p99 > BASE_US, "{c:?}");
        assert!(!f.reached(goal));
        // The open loop does not depend on the probe interval.
        assert_eq!(f.open_stats().p99, 901_000);
        f.act(&choose("probe", 0));
        assert_eq!(f.open_stats().p99, 901_000);
        // Clamps.
        f.act(&set("stall", 5000.0));
        f.act(&set("every", 1.0));
        assert_eq!((f.stall_ms, f.every_s), (2000, 5));
        let d = f.draw();
        assert!(d.contains("stall") && d.contains("Open loop"));
    }

    #[test]
    fn the_step_median_reaches_p99_at_69() {
        let mut f = Tail::new(&fig("lat-tail"));
        assert_eq!(f.n, 10);
        assert!(!f.reached("first_past=p99"));
        f.act(&set("n", 68.0));
        assert!(!f.reached("first_past=p99"));
        f.act(&press("more"));
        assert!(f.reached("first_past=p99&n=69"));
        f.act(&press("more"));
        assert!(!f.reached("first_past=p99"), "70 is past, not the first");
        // The same with the slow path: the answer does not depend on it.
        f.act(&press("less"));
        f.act(&choose("tail", 1));
        assert!(f.reached("first_past=p99&slow=1"));
        assert!((f.median() - Dist::SLOW.quantile(0.99)).abs() / f.median() < 0.01);
        f.act(&set("n", 693.0));
        assert!(f.reached("first_past=p99.9"));
        assert!(f.readout().contains("693 messages"));
        f.act(&set("n", -5.0));
        f.act(&press("less"));
        assert_eq!(f.n, 1);
        assert!(f.readout().contains("1 message "));
    }

    #[test]
    fn the_tail_model_matches_its_closed_forms() {
        let d = Dist::LIGHT;
        // Exponential: p99 = a + m ln 100.
        assert!((d.quantile(0.99) - (20.0 + 10.0 * 100f64.ln())).abs() < 1e-6);
        assert!((d.cdf(d.quantile(0.3)) - 0.3).abs() < 1e-9);
        // The mean of the largest of n exponentials is a + m H(n).
        for n in [1u32, 10, 1000] {
            let h: f64 = (1..=n).map(|k| 1.0 / f64::from(k)).sum();
            let want = 20.0 + 10.0 * h;
            assert!(
                (d.step_mean(n) - want).abs() < 0.05,
                "{n}: {}",
                d.step_mean(n)
            );
        }
        // The step of 1 000: median and mean.
        let med = d.quantile(step_median_quantile(1000));
        assert_eq!(tidy(med, 1), "92.7");
        assert_eq!(tidy(d.step_mean(1000), 1), "94.9");
        // The slow path: a step of 69 takes some 26 typical messages.
        let s = Dist::SLOW;
        let ratio = s.quantile(step_median_quantile(69)) / s.quantile(0.5);
        assert_eq!(tidy(ratio, 0), "26");
        let f = Tail::new(&fig("lat-tail").set("slow", 1).set("n", 100));
        let draw = f.draw();
        assert!(draw.contains("p99") && draw.contains("median") && draw.contains("100 messages"));
    }

    #[test]
    fn jitter_rewards_a_step_and_punishes_alternation() {
        let mut f = Jitter::new(&fig("lat-jitter"));
        let goal = "range_at_least=16&j_below=1";
        assert!(!f.reached(goal));
        assert_eq!(f.range(), 0.0);
        f.act(&choose("pattern", 1));
        assert!(f.reached(goal));
        assert_eq!(tidy(f.j_last(), 3), "0.772");
        assert_eq!(f.range(), 16.0);
        assert_eq!(tidy(f.std_dev(), 2), "8");
        f.act(&choose("pattern", 2));
        assert!(!f.reached(goal));
        assert!(f.reached("j_above=7"));
        assert_eq!(
            tidy(f.j_last(), 2),
            tidy(16.0 * (1.0 - (15.0_f64 / 16.0).powi(9)), 2)
        );
        f.act(&choose("pattern", 3));
        assert!(!f.reached(goal), "a spike counts twice");
        assert_eq!(tidy(f.j_last(), 3), "1.497");
        // Drawn by hand: from flat, raise the last packet to 16 ms.
        f.act(&choose("pattern", 0));
        for _ in 0..4 {
            f.act(&hit("pkt:9"));
        }
        assert_eq!(f.levels[9], 4);
        assert!(!f.reached(goal), "J is exactly 1, not under it");
        assert!(f.reached("range_at_least=16&j_above=0.99"));
        f.act(&hit("pkt:8"));
        f.act(&hit("pkt:8"));
        f.act(&hit("pkt:8"));
        f.act(&hit("pkt:8"));
        assert!(f.reached(goal));
        // Every one of the 5¹⁰ patterns: 3 172 meet the goal, the cheapest
        // with a single step between packets 1 and 2.
        let saved = f.levels;
        let (mut count, mut best) = (0u32, f64::MAX);
        for code in 0..5u32.pow(10) {
            let mut c = code;
            for l in &mut f.levels {
                *l = u8::try_from(c % 5).unwrap_or(0);
                c /= 5;
            }
            if f.reached(goal) {
                count += 1;
                best = best.min(f.j_last());
            }
        }
        assert_eq!(count, 3172);
        assert_eq!(tidy(best, 3), "0.597");
        assert_eq!(tidy((15.0_f64 / 16.0).powi(8), 3), "0.597");
        f.levels = [0, 4, 4, 4, 4, 4, 4, 4, 4, 4];
        assert!(f.reached(goal));
        f.levels = [0, 0, 0, 0, 0, 0, 0, 0, 0, 4];
        assert!(!f.reached(goal) && (f.j_last() - 1.0).abs() < 1e-12);
        f.levels = saved;
        f.act(&hit("pkt:12"));
        f.act(&hit("pkt:x"));
        f.act(&hit("pkt:9"));
        assert_eq!(f.levels[9], 0);
        let d = f.draw();
        assert!(d.contains("data-hit=\"pkt:0\"") && d.contains("IPDV") && d.contains("RFC 3550"));
        assert!(f.readout().contains("IPDV"));
    }

    #[test]
    fn streams_hide_a_loss() {
        let mut f = Streams::new(&fig("lat-iperf"));
        let goal = "link=10&rtt=1&loss=0.0001&fills=1&fewest=1";
        assert!(!f.reached(goal));
        let (per, limit) = f.per_stream();
        assert_eq!(limit, Limit::Loss);
        assert_eq!(tidy(per / 1e9, 2), "1.42");
        assert_eq!(tidy(f.cap() / 1e9, 2), "9.41");
        f.act(&set("streams", 6.0));
        assert!(!f.reached(goal));
        assert_eq!(tidy(f.total_for(6) / 1e9, 1), "8.5");
        f.act(&set("streams", 7.0));
        assert!(f.reached(goal));
        assert!(f.draw().contains("all of the link"));
        f.act(&set("streams", 8.0));
        assert!(!f.reached(goal) && f.reached("fills=1"));
        // No loss: one stream fills a 1 Gb/s link; the buffer limits.
        f.act(&choose("loss", 0));
        f.act(&choose("link", 0));
        f.act(&set("streams", 1.0));
        assert!(f.reached("fills=1&fewest=1"));
        assert_eq!(f.per_stream().1, Limit::Buffer);
        assert!(f.readout().contains("its send buffer"));
        // The laptops under netem: 1 Gb/s, 5 ms, 1%.
        f.act(&choose("loss", 4));
        f.act(&set("rtt", 5.0));
        assert_eq!(tidy(f.total_for(1) / 1e6, 1), "28.4");
        assert!(f.readout().contains("1 in 100,") || f.readout().contains("1 in 100 "));
        f.act(&set("rtt", 99.0));
        f.act(&set("streams", 99.0));
        assert_eq!((f.rtt, f.n), (8, 32));
    }
}
