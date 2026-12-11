//! Lesson 2: TCP: reliability and congestion control.
//!
//! Its figures: the receive window against the bandwidth-delay product of
//! three paths, with the window scale the buffer needs; RFC 6298's
//! retransmission timer fed one RTT sample at a time, with RFC 6298's
//! floor or Linux's; one transfer of 24 segments played a flight at a
//! time, with segments and ACKs to lose, duplicate ACKs, fast retransmit,
//! SACK and the timer; and the congestion window per RTT, for Reno and
//! CUBIC under a steady loss rate, and for Reno, Reno with ECN and DCTCP
//! behind one switch queue.
//!
//! The rules are those of RFC 9293 (sections 3.4 and 3.8.6), RFC 7323
//! (section 2), RFC 2018, RFC 6298 (sections 2 to 5), RFC 5681 (sections
//! 3.1 and 3.2), RFC 6928, RFC 9438 (sections 4 and 5, read from
//! rfc-editor.org's text on 9 December 2026), RFC 3168 (section 5) and RFC
//! 8257 (sections 3 and 4). Linux's own choices are from the kernel at tag
//! v7.0: `include/net/tcp.h` (`TCP_RTO_MIN`, `TCP_INIT_CWND`,
//! `TCP_MAX_WSCALE`, `__tcp_set_rto`), `net/ipv4/tcp_input.c`
//! (`tcp_rtt_estimator`), `net/ipv4/tcp_output.c`
//! (`tcp_select_initial_window`), `net/ipv4/tcp_cubic.c`,
//! `net/ipv4/tcp_bbr.c` and `Documentation/networking/ip-sysctl.rst`. The
//! loopback transfer, `ss -ti` and the `/proc` files were run and read on
//! this machine (Ubuntu 26.04.1, kernel 7.0, iproute2 6.19.0).

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![tcp()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "tcp-bdp" => Box::new(Bdp::new(spec)),
        "tcp-rto" => Box::new(Rto::new(spec)),
        "tcp-loss" => Box::new(Loss::new(spec)),
        "tcp-cwnd" => Box::new(Cwnd::new(spec)),
        _ => return None,
    })
}

// The numbers of the text and the questions.

/// Bytes in flight that fill a path of `bps` bits a second and an RTT of
/// `rtt` seconds.
fn bdp_bytes(bps: f64, rtt: f64) -> f64 {
    bps * rtt / 8.0
}

/// The smallest window scale shift whose window reaches `bytes`.
fn shift_for(bytes: f64) -> u32 {
    (0..=14)
        .find(|&s| f64::from(65_535u32) * f64::from(1u32 << s) >= bytes)
        .unwrap_or(14)
}

/// The shift Linux offers in its SYN for a largest buffer of `space`
/// bytes: `ilog2(space) - 15`, between 0 and 14 (`tcp_select_initial_window`).
fn linux_shift(space: u64) -> u32 {
    (space.max(1).ilog2().saturating_sub(15)).min(14)
}

/// RFC 6298 sections 2.2 and 2.3 over `samples` (ms): SRTT, RTTVAR and the
/// RTO before the floor of section 2.4.
fn rfc6298(samples: &[f64]) -> (f64, f64, f64) {
    let mut srtt = samples[0];
    let mut rttvar = samples[0] / 2.0;
    for &r in &samples[1..] {
        rttvar = 0.75 * rttvar + 0.25 * (srtt - r).abs();
        srtt = 0.875 * srtt + 0.125 * r;
    }
    (srtt, rttvar, srtt + 4.0 * rttvar)
}

/// RFC 5681 section 3.2, steps 2 and 3, in segments: ssthresh and cwnd
/// just after a fast retransmit with `flight` segments outstanding.
fn fast_retransmit(flight: f64) -> (f64, f64) {
    let ssthresh = (flight / 2.0).max(2.0);
    (ssthresh, ssthresh + 3.0)
}

/// CUBIC's constants (RFC 9438 sections 4.6 and 5.1).
const BETA_CUBIC: f64 = 0.7;
const C_CUBIC: f64 = 0.4;

/// RFC 9438 Figure 2: seconds to grow back to `w_max` from a window cut to
/// `w_max` × β.
fn cubic_k(w_max: f64) -> f64 {
    ((w_max - w_max * BETA_CUBIC) / C_CUBIC).cbrt()
}

/// The Mathis model: bits a second for `mss` bytes, `rtt` seconds and a
/// loss rate `p`, with its constant √(3/2).
fn mathis_bps(mss: f64, rtt: f64, p: f64) -> f64 {
    mss * 8.0 / rtt * (1.5f64).sqrt() / p.sqrt()
}

/// The ring all-reduce of the course's running example: 2.6 GB of
/// gradients over 16 nodes, 2(N − 1)/N of it sent by each node.
fn ring_bytes() -> f64 {
    2.0 * 15.0 / 16.0 * 2.6e9
}

/// Linux's largest receive buffer here (`tcp_rmem`'s third value).
const RMEM_MAX: u64 = 33_554_432;

/// The Mathis example: MSS, RTT and loss.
const M_MSS: f64 = 1448.0;
const M_RTT: f64 = 0.030;
const M_LOSS: f64 = 1e-4;

#[allow(clippy::too_many_lines)]
fn tcp() -> Lesson {
    let laptops = bdp_bytes(1e9, 0.0005);
    let cluster = bdp_bytes(200e9, 10e-6);
    let long = bdp_bytes(10e9, 0.030);
    let (srtt, rttvar, raw) = rfc6298(&[100.0, 120.0]);
    let (ss_after, cwnd_after) = fast_retransmit(40.0);
    let k = cubic_k(100.0);
    let mathis = mathis_bps(M_MSS, M_RTT, M_LOSS);
    let step = ring_bytes() * 8.0 / 200e9;
    let twice = Cwnd::twice_index(1);
    let twice_every = every_label(twice);
    let (band_lo, band_hi) = Cwnd::dctcp_band(20.0);
    let reno_64k = 65_535.0 * 8.0 / 0.030;
    let ecn_busy = tidy(queue_run(1, 20.0).busy * 100.0, 0);
    Lesson::new("networks", "tcp", "TCP: reliability and congestion control", 30)
        .summary("Follow TCP's bytes through the handshake, the receive window and its scale, the retransmission timer, duplicate ACKs and SACK; size a window to a path; and predict the congestion window of Reno, CUBIC and DCTCP after a loss or a mark.")
        .text(
            r#"
*Frames, packets, segments* ended with a TCP segment taken apart: ports, a sequence number, an acknowledgement number, a window, options. This lesson is what TCP does with those fields.

IP delivers packets one at a time, and promises nothing: a packet can be dropped by a full queue, overtaken by a later one on another path, or delivered twice. TCP turns that into the promise every client you use relies on, the Kafka producer, the JDBC driver, the S3 SDK: the bytes you write arrive at the other end once, complete and in order, or the connection fails and says so.

**Sequence numbers count bytes, not segments.** RFC 9293 (section 3.4): "every octet of data sent over a TCP connection has a sequence number", and "the acknowledgment mechanism employed is cumulative so that an acknowledgment of sequence number X indicates that all octets up to but not including X have been received." With segments of 1 000 bytes and the first byte numbered 0, a receiver that holds bytes 0 to 4 999 and 6 000 to 11 999 can only say `ACK 5000`: the next byte it lacks. It says it again for every segment that arrives after the hole. Those repeats are **duplicate ACKs**, and they are the sender's first clue to a loss.

**The handshake, in bytes.** *Addresses, routes and sockets* showed SYN, SYN-ACK, ACK. Each SYN carries the side's **initial sequence number**, a 32-bit number picked fresh for each connection (section 3.4.1) and hard for a stranger to guess, and the SYN itself uses up one sequence number. Four options are agreed in the SYNs and nowhere else: the **MSS** each side can receive; the **window scale** (RFC 7323 section 2); **SACK-permitted** (RFC 2018); and **timestamps** (RFC 7323 section 3), 10 bytes, 12 with padding, on every later segment, which is why a 1 500-byte MTU carries 1 448 bytes of payload, not 1 460. A window scale, SACK or timestamp option one side leaves out is off for the whole connection; a missing MSS means the default, 536 bytes over IPv4.
"#,
        )
        .text(
            &format!(
                r#"
**The receive window is flow control.** Every segment carries a window: "the range of sequence numbers the sender of the window (the data receiver) is currently prepared to accept" (RFC 9293 section 3.8.6), counted from the ACK number. The sender keeps its unacknowledged bytes under it. A slow reader, a Python consumer busy with a batch, shrinks it, and the sender waits instead of overrunning a buffer.

The field is 16 bits, so a window is at most 65 535 bytes, and a connection can carry at most one window per round trip. Over a path of 30 ms that is 65 535 × 8 / 0.030 = {} Mb/s, however fast the link. RFC 7323 section 2 fixes it with a **shift** sent in the SYN: the window field is multiplied by 2^shift, and the shift "MUST be limited to 14", a window of at most 2^30 bytes, 1 GiB.

How big must the window be? A path holds **bandwidth × round-trip time** bytes in flight, the **bandwidth-delay product**. To keep the link busy the sender must have that much unacknowledged, so the receiver must offer that much window:

- your two laptops on one switch, 1 Gb/s and an RTT of 0.5 ms (the lesson's figure for a home switch): {} bytes;
- a cluster link, 200 Gb/s and 10 µs: {} bytes;
- a long path, 10 Gb/s and 30 ms: {} bytes, {} MB.

Linux picks its shift from the largest buffer it might ever use, `ilog2(space) - 15` with `space` the larger of `tcp_rmem`'s last value and `rmem_max` (`tcp_select_initial_window` in `net/ipv4/tcp_output.c` at v7.0). On this machine:

```
$ cat /proc/sys/net/ipv4/tcp_rmem
4096	131072	33554432
$ cat /proc/sys/net/ipv4/tcp_window_scaling /proc/sys/net/ipv4/tcp_sack /proc/sys/net/ipv4/tcp_timestamps
1
1
1
```

33 554 432 is 2^25, so the shift is 25 − 15 = {}.
"#,
                tidy(reno_64k / 1e6, 1),
                grouped(laptops as u128),
                grouped(cluster as u128),
                grouped(long as u128),
                tidy(long / 1e6, 1),
                linux_shift(RMEM_MAX),
            ),
        )
        .figure(
            fig("tcp-bdp"),
            "The pipe is one round trip of the path; the filled part is the window the receive buffer allows. Pick a path, slide the receive buffer and switch window scaling. Below: the 16-bit field and the shift the receiver must announce in its SYN, the throughput one connection reaches (the window over the RTT, at most the link), and how long one training step's 4.875 GB of ring all-reduce takes at that rate. Linux advertises less than its buffer, since part of it pays for each packet's bookkeeping (a buffer of 131 072 bytes opens with a window of 65 535); the model counts the whole buffer as window. The paths' rates and RTTs are the lesson's choices.",
        )
        .goal(
            "bdp",
            "Pick the cluster link (200 Gb/s, 10 µs). Find the smallest receive buffer that lets one connection fill the link.",
            fig("tcp-bdp").set("path", 1).set("kb", 64),
            "path=1&smallest=1",
            &format!(
                "{} kB. The product is 200 × 10⁹ / 8 bytes a second × 10 × 10⁻⁶ s = {} bytes, and the next size down, 200 kB, leaves the link idle a fifth of each round trip. The field cannot say 250 000, so a receiver needs a shift of at least {}: 65 535 × 2² = 262 140 is the first window that reaches it.
\nTurn scaling off and no buffer helps: the window stops at 65 535 bytes, {} Gb/s on this link. Compare your laptops: 62 500 bytes fit in the field unscaled. And the long path needs {} MB, more than Linux's largest buffer here (32 MiB, 33 554 432 bytes): one connection over it cannot fill 10 Gb/s with this machine's settings, and the sender's own buffer runs out sooner: `tcp_wmem`'s largest is 4 MiB here (`4096 16384 4194304`), and every unacknowledged byte waits in it. That is why bulk transfers over long paths use several connections or a raised `tcp_rmem`.",
                tidy(cluster / 1e3, 0),
                grouped(cluster as u128),
                shift_for(cluster),
                tidy(65_535.0 * 8.0 / 10e-6 / 1e9, 1),
                tidy(long / 1e6, 1),
            ),
        )
        .hint("The window must hold one round trip's worth of the link: rate × RTT, in bytes.")
        .text(
            r#"
**A transfer on this machine.** Loopback has no wire and an MTU of 65 536 bytes, but it runs the same TCP. This Python 3.14 script sends 64 KiB writes to itself for 2 s and asks `ss` about the sending socket before, during and after:

```python
import socket, subprocess, threading, time

srv = socket.socket()
srv.bind(("127.0.0.1", 0))
srv.listen(1)
port = srv.getsockname()[1]
got = 0

def receive():
    global got
    conn, _ = srv.accept()
    while True:
        b = conn.recv(1 << 16)
        if not b:
            break
        got += len(b)
    conn.close()

t = threading.Thread(target=receive)
t.start()
cli = socket.create_connection(("127.0.0.1", port))

def ss(when):
    out = subprocess.run(
        ["ss", "-tni", "state", "established", f"dport = :{port}"],
        capture_output=True, text=True,
    ).stdout
    print(f"--- {when}\n{out}")

ss("before")
chunk = b"x" * (1 << 16)
sent = 0
start = time.monotonic()
mid = False
while time.monotonic() - start < 2.0:
    cli.sendall(chunk)
    sent += len(chunk)
    if not mid and time.monotonic() - start > 1.0:
        ss("during")
        mid = True
ss("after")
cli.shutdown(socket.SHUT_WR)
t.join()
cli.close()
print(f"sent {sent} bytes, received {got}")
```

What it printed, with each `ss` header line and address line left out:

```
--- before
	 cubic wscale:10,10 rto:200 rtt:0.046/0.023 mss:32741 pmtu:65535 rcvmss:536 advmss:65483 cwnd:10 bytes_acked:1 segs_out:2 segs_in:1 send 56940869565bps lastsnd:5 lastrcv:5 lastack:5 pacing_rate 113881739128bps delivered:1 app_limited rcv_space:65495 rcv_ssthresh:65495 minrtt:0.046 snd_wnd:65483 rcv_wnd:65536
--- during
	 cubic wscale:10,10 rto:201 rtt:0.027/0.006 mss:65483 pmtu:65535 rcvmss:536 advmss:65483 cwnd:29 ssthresh:29 bytes_sent:2642345984 bytes_acked:2642345985 segs_out:45210 segs_in:19719 data_segs_out:45208 send 562668740741bps lastsnd:2 lastrcv:1012 lastack:2 pacing_rate 675202488888bps delivery_rate 125727360000bps delivered:45209 busy:945ms rwnd_limited:870ms(92.1%) rcv_space:65495 rcv_ssthresh:65495 minrtt:0.005 snd_wnd:851968 rcv_wnd:65536
--- after
	 cubic wscale:10,10 rto:201 rtt:0.064/0.074 mss:65483 pmtu:65535 rcvmss:536 advmss:65483 cwnd:69 ssthresh:29 bytes_sent:5378670645 bytes_retrans:53 bytes_acked:5378670593 segs_out:95784 segs_in:41001 data_segs_out:95782 send 564790875000bps lastsnd:4 lastrcv:2013 lastack:4 pacing_rate 668607926008bps delivery_rate 8587934424bps delivered:95783 busy:1811ms rwnd_limited:1546ms(85.4%) retrans:0/1 dsack_dups:1 rcv_space:65495 rcv_ssthresh:65495 minrtt:0.004 snd_wnd:12680192 rcv_wnd:65536
sent 5378670592 bytes, received 5378670592
```

- `wscale:10,10`: both sides offered shift 10, as worked out above. `bytes_acked:1` before any data is the SYN's one sequence number; at the end it is the 5 378 670 592 bytes sent plus that 1.
- `mss:65483` is 65 535 − 20 (IP) − 20 (TCP) − 12 (timestamps, padded): `pmtu:65535`, the most a 16-bit IPv4 length can say, though loopback's MTU is 65 536. Before data flows, `mss:32741`: Linux caps a segment at half the largest window the peer has offered, 65 483 / 2 (`tcp_bound_to_half_wnd`).
- `snd_wnd`, the window the receiver offers, grew from 65 483 to 12 680 192 bytes: Linux enlarges a receive buffer as a connection proves it needs one (`tcp_moderate_rcvbuf`, 1 here), up to `tcp_rmem`'s 32 MiB. Still `rwnd_limited` says the sender spent 85.4% of its busy time waiting for that window, not for the network: on loopback the receiver is the bottleneck.
- `retrans:0/1 bytes_retrans:53 dsack_dups:1`: Loopback loses nothing, yet one piece of 53 bytes, the tail of a 64 KiB write (65 536 − 65 483), was sent twice, most likely as a tail loss probe (below) when no ACK came for a couple of milliseconds, and the receiver reported, with a duplicate SACK, that it already had it. A second run printed no retransmission at all. Machine-wide, `/proc/net/snmp` counted `RetransSegs` 465 before this run and 466 after.

The rest of the line, `rto`, `cwnd` and `ssthresh`, is what the rest of this lesson explains.
"#,
        )
        .text(
            r#"
**The retransmission timer.** A sender that hears nothing must resend, but after how long? Too soon and it sends what was only late; too late and the connection stalls. RFC 6298 sets the **RTO** from measured round trips *R*:

1. before any sample, RTO = 1 s (2.1);
2. on the first sample, SRTT = *R*, RTTVAR = *R*/2 (2.2);
3. on each later sample, RTTVAR = (1 − β) × RTTVAR + β × |SRTT − *R*|, *then* SRTT = (1 − α) × SRTT + α × *R*, with α = 1/8 and β = 1/4 (2.3);
4. RTO = SRTT + 4 × RTTVAR, raised to 1 s if it is less (2.4), with a cap, if any, of at least 60 s (2.5);
5. when the timer fires: resend the first unacknowledged segment and double the RTO (5.4, 5.5).

And **Karn's rule** (section 3): no sample from a segment that was resent, because its ACK might answer either copy. With timestamps the copies can be told apart, so that case may be sampled.

Linux departs from the 1 s floor. `TCP_RTO_MIN` is `HZ / 5`, 200 ms, and it is a floor on the variance term, not on the total: `__tcp_set_rto` returns SRTT plus `rttvar_us`, which `tcp_rtt_estimator` keeps at no less than the minimum (`include/net/tcp.h` and `net/ipv4/tcp_input.c` at v7.0). The figure uses the simplified rule RTO = SRTT + max(4 × RTTVAR, 200 ms). So loopback, with an SRTT of 0.046 ms, printed `rto:200`, and `/proc/net/snmp` says the same: `RtoMin 200`, `RtoMax 120000`.
"#,
        )
        .about(
            "rto",
            "A connection measures two round trips: 100 ms, then 120 ms. What RTO does RFC 6298's formula give after the second, before rule 2.4 raises it?",
            raw,
            0.05,
            "ms",
            &format!(
                "{} ms. The first sample sets SRTT = 100 and RTTVAR = 50. The second updates RTTVAR first, with the old SRTT: 0.75 × 50 + 0.25 × |100 − 120| = {}. Then SRTT = 0.875 × 100 + 0.125 × 120 = {}. RTO = {} + 4 × {} = {} ms, and rule 2.4 raises it to 1 000 ms.
\nUpdating SRTT first gives 0.75 × 50 + 0.25 × 17.5 = 41.9 and an RTO of 270 ms: the order is part of the rule. Linux's rule, simplified, gives {} + max(170, 200) = {} ms: the round trip plus the 200 ms floor, a third of RFC 6298's second.",
                tidy(raw, 1),
                tidy(rttvar, 1),
                tidy(srtt, 1),
                tidy(srtt, 1),
                tidy(rttvar, 1),
                tidy(raw, 1),
                tidy(srtt, 1),
                tidy(srtt + 200.0, 1),
            ),
        )
        .hint("Update RTTVAR before SRTT, and use the SRTT of before the update in it.")
        .figure(
            fig("tcp-rto"),
            "Each bar is one RTT sample, the newest on the right; the line marks the RTO after it. Slide the next sample and add it, or add it as the ACK of a resent segment, which Karn's rule refuses. A sample longer than the RTO in force means the timer fired before the ACK came: the sender resent a segment that was only late, doubled the RTO and could not use the sample. Pick RFC 6298's 1 s floor or Linux's 200 ms. The trace starts with eight samples of 20 ms.",
        )
        .goal(
            "spurious",
            "Under Linux's rule, after eight round trips of 20 ms, make the timer fire spuriously with one late ACK.",
            fig("tcp-rto").set("floor", "linux"),
            "floor=linux&spurious=1",
            "Any sample longer than 220 ms does it. Eight steady samples leave SRTT at 20 ms and RTTVAR near 1 ms, so the RTO is 20 + max(5, 200) = 220 ms. An ACK delayed to 250 ms, by a receiver stalled in a garbage collection or a queue somewhere, arrives after the timer: the segment is sent again though it was never lost, the RTO doubles to 440 ms, and, without timestamps, Karn's rule refuses the late sample, so the estimator learns nothing from the very event that fooled it (with timestamps, as Linux has them on, the ACK can still be timed).
\nUnder RFC 6298 the same trace needs a delay of over 1 s: the floor that wastes time after a real loss is what protects against this. Linux keeps its lower floor and repairs the damage afterwards: F-RTO (RFC 5682, `net.ipv4.tcp_frto`, on by default) and duplicate SACKs, like the one in the loopback run, let it see that a retransmission was not needed and undo the cut to its window.",
        )
        .hint("Under Linux's rule the RTO is SRTT plus at least 200 ms. What sample is longer than that?")
        .text(
            r#"
**Faster than the timer: duplicate ACKs.** A receiver answers every segment that arrives out of order with an immediate duplicate ACK (RFC 5681 section 3.2). Three of them, "without any intervening ACKs which move SND.UNA", tell the sender that later segments are arriving while one is not, and it resends that one at once: **fast retransmit**. Then **fast recovery**, in RFC 5681's six steps:

1. on the first and second duplicate, send a new segment if the window allows (limited transmit, RFC 3042);
2. on the third, set ssthresh = max(FlightSize/2, 2 × SMSS) (equation 4);
3. resend the missing segment and set cwnd = ssthresh + 3 × SMSS: three segments have left the network;
4. on each further duplicate, cwnd += SMSS;
5. send new data when cwnd and the receive window allow;
6. on the ACK of new data, set cwnd = ssthresh: "deflating" the window.

Cumulative ACKs tell the sender about one hole at a time. **SACK** (RFC 2018) adds blocks to the ACK, each the first and the last-plus-one sequence number of data held beyond the hole. A block takes 8 bytes and the option 2 more, so the 40 bytes of options hold 4 blocks, and 3 beside timestamps. With them the sender sees every hole at once.

Linux at v7.0 counts duplicates against `tcp_reordering` (3 here) but detects loss by time: `ip-sysctl.rst` says RACK "is the only supported loss detection algorithm" (`tcp_recovery`, 1 here), and its tail loss probe "converts RTOs occurring due to tail losses into fast recovery" (RFC 8985; `tcp_early_retrans`, 3 here). The figure plays the RFC rules, which Linux's refine.
"#,
        )
        .figure(
            fig("tcp-loss"),
            "One transfer of 24 segments of 1 000 bytes, a flight per round trip. Top: what the receiver holds. Middle: the next flight; press a segment to lose it, again to lose its ACK instead, again to let both through. Below, after **Send**: each ACK by the byte it expects next (in thousands), duplicates marked, and what the sender did. The model sends a flight of cwnd segments, resent ones first, starting from cwnd 4 (RFC 5681's initial window for this MSS); after a fast retransmit it goes on at ssthresh and leaves out the inflation of steps 3 and 4. An RTT is 100 ms and the RTO 1 s, the model's choices.",
        )
        .goal(
            "fastrtx",
            "Make the sender repair a loss with a fast retransmit.",
            fig("tcp-loss"),
            "fastrtx=1",
            "Send the first flight whole, then lose one of the early segments of the second, say segment 6 of 5 to 12. Segments 7 to 12 arrive after the hole and each brings `ACK 5000` again; the third duplicate triggers the retransmission of segment 6, ssthresh becomes half the 7 segments outstanding, and the next flight resends 6 before any new segment. One round trip lost, not a timer's worth.
\nLose the last segment of a flight instead and see what decides it: the duplicates come from the segments *after* the hole, so a hole needs three behind it.",
        )
        .hint("Duplicate ACKs come from segments that arrive after the hole. Lose one that has at least three behind it in the flight.")
        .goal(
            "tailloss",
            "Now make a loss that only the timer can repair.",
            fig("tcp-loss"),
            "timeout=1&fastrtx=0",
            "Lose one of the last three segments of the transfer, 22, 23 or 24. Behind it come at most two segments and so at most two duplicate ACKs, one short of the three, and the sender has nothing new to send that would bring more: it waits out the RTO, 1 s here against a round trip of 100 ms, then resends with cwnd 1. Losing the last *ACK* does it too, and then the resent segment is one the receiver already had.
\nThat is the **tail loss**: the last segments of a response, a commit or an RPC are the ones with nothing behind them, and short request-response traffic is mostly tail. Linux's tail loss probe exists for it (on connections with SACK): when no ACK has come for about two round trips, or two round trips plus 200 ms when only one segment is still out (time for a delayed ACK), it resends the last segment, so that its ACK, or a SACK, can start fast recovery without the full timer.",
        )
        .hint("What arrives at the receiver after the hole if the hole is the very last segment?")
        .text(
            &format!(
                r#"
**Congestion control.** Everything so far protects the receiver. The network is the other party: a router's queue that overflows drops packets for everyone. TCP keeps a second window for it, the **congestion window**, cwnd, and "the minimum of cwnd and rwnd governs data transmission" (RFC 5681 section 3.1). The network never says its size; the sender guesses, and loss is its signal.

- **Slow start**, while cwnd < ssthresh: cwnd += min(N, SMSS) for each ACK of new data (equation 2). Each round trip's ACKs double it.
- **Congestion avoidance**, above ssthresh: about one SMSS more per round trip, cwnd += SMSS × SMSS / cwnd per ACK (equation 3).
- **On a loss**: ssthresh = max(FlightSize/2, 2 × SMSS) (equation 4); after fast retransmit cwnd falls to ssthresh, after a timeout to 1 segment, the **loss window**, and slow start begins again.

The **initial window** caps the first flight. RFC 5681 allows 3 segments for an SMSS of 1 460 bytes; RFC 6928 raises the bound to min(10 × MSS, max(2 × MSS, 14 600)), 10 segments of 1 460 bytes, and Linux starts every connection at 10 segments whatever the MSS (`TCP_INIT_CWND`): the `cwnd:10` of the loopback run's first line, though at loopback's MSS of 65 483 RFC 6928's formula would allow only 2.

Add one a round trip, halve on a loss: **AIMD**. Two flows with the same RTT that share a link and see the same losses grow by the same amount and are cut by the same fraction, so each cut halves the difference between their windows, and they drift to equal shares. (With different RTTs they do not: Reno's rate goes as 1/RTT.) The window becomes a **sawtooth**, and its average gives a model of throughput against loss, by Mathis, Semke, Mahdavi and Ott (1997): rate ≈ (MSS/RTT) × √(3/2)/√*p*, with √(3/2) ≈ 1.22 (the paper's constant for a receiver that ACKs every packet; with delayed ACKs it is √(3/4) ≈ 0.87). For an MSS of 1 448 bytes, an RTT of 30 ms and one loss in 10 000 packets, that is {} Mb/s, on a path of any speed. A loss rate you would never notice in a dashboard caps one Reno connection far below a 10 Gb/s link.
"#,
                tidy(mathis / 1e6, 1),
            ),
        )
        .number(
            "recover",
            "A Reno sender has 40 segments outstanding when the third duplicate ACK arrives. What is cwnd, in segments, right after it resends the missing one (step 3)?",
            cwnd_after,
            "segments",
            &format!(
                "{}. Step 2: ssthresh = max(40/2, 2) = {}. Step 3: cwnd = ssthresh + 3 = {}, for the three segments the duplicates prove have left the network. Each further duplicate adds one (step 4), and the ACK of the retransmission deflates it to {} (step 6), half of where it was.
\nThe tempting answer, 20, is where the window ends up, not where it is during recovery. The inflation keeps the ACK clock running: the sender may still send a segment for each one that leaves.",
                tidy(cwnd_after, 0),
                tidy(ss_after, 0),
                tidy(cwnd_after, 0),
                tidy(ss_after, 0),
            ),
        )
        .hint("Equation 4 first, then step 3 adds the three segments the duplicate ACKs stand for.")
        .text(
            r#"
**CUBIC**, Linux's default (`/proc/sys/net/ipv4/tcp_congestion_control` says `cubic` here, and `tcp_available_congestion_control` says `reno cubic`), grows its window as a function of the time since the last loss, not of the ACKs. RFC 9438, which obsoletes RFC 8312, section 4.2, with windows in segments and times in seconds:

```
W_cubic(t) = C × (t − K)³ + W_max        K = ∛((W_max − cwnd_epoch) / C)
```

W_max is the window just before the last reduction, cwnd_epoch the window just after it, C = 0.4 and β_cubic = 0.7 (sections 5.1 and 4.6): on a congestion event ssthresh = flight_size × 0.7, not × 0.5. The curve climbs fast after the cut, flattens as it nears W_max (the **concave** region), and then probes beyond it ever faster (the **convex** region). On each ACK it aims at W_cubic(t + RTT), between cwnd and 1.5 × cwnd. Because *t* is in seconds, not round trips, a flow with a long RTT grows as fast as one with a short RTT.

CUBIC also keeps W_est, an estimate of what Reno would have (section 4.3), growing by α_cubic = 3 × (1 − β)/(1 + β) ≈ 0.53 segments a round trip, then 1; if W_cubic is below it, CUBIC uses W_est. That **Reno-friendly region** is where short RTTs and small windows keep it. Linux writes the constants in fixed point: `beta = 717` over 1 024 and `bic_scale = 41`, C = 410/1 024 (`tcp_cubic.c` at v7.0), with fast convergence and hybrid slow start on. Hybrid slow start ends slow start when a round's train of closely spaced ACKs lasts longer than half the smallest RTT (the window has about filled the path), or when the RTT climbs a few milliseconds above its minimum, and sets ssthresh = cwnd as it does: the `ssthresh:29` of the loopback run, with no loss at all.
"#,
        )
        .about(
            "cubick",
            "A CUBIC flow's window was 100 segments when it saw a loss (its first, or with fast convergence off). How many seconds after the cut does W_cubic return to 100?",
            k,
            0.02,
            "s",
            &format!(
                "{} s. The cut leaves 100 × 0.7 = 70 segments, so K = ∛((100 − 70)/0.4) = ∛75 = {}. At that moment the curve is flat: the window lingers around the old W_max, the place where the last loss happened, before probing past it.
\nReno, cut to 50, needs 50 round trips to get back to 100. At an RTT of 10 ms that is 0.5 s, and CUBIC's 4.2 s would be slower: there the Reno-friendly W_est takes over. At 200 ms Reno needs 10 s against the same 4.2 s for CUBIC, which does not care about the RTT.",
                tidy(k, 2),
                tidy(k, 3),
            ),
        )
        .hint("After the cut the window is β × W_max. K is the cube root of the gap over C.")
        .figure(
            fig("tcp-cwnd"),
            "Reno (dashed) and CUBIC (solid) on the same path, one point per round trip, with a loss every 1/p packets: the deterministic loss of RFC 9438's own analysis. Each applies its RFC's rules per round trip (Reno: +1, then halve; CUBIC: section 4, with fast convergence off, as RFC 9438 advises for a single flow). Both start at 10 segments in congestion avoidance (RFC 9438 section 4.10); the averages are over the 50 losses after the first 400, the drawing the last three of Reno's cycles. Slide the loss rate and pick the RTT.",
        )
        .goal(
            "twice",
            "With an RTT of 100 ms, find the largest loss rate at which CUBIC's average window is at least twice Reno's.",
            fig("tcp-cwnd").set("loss", 4),
            "rtt=100&twice=1",
            &format!(
                "One loss in {twice_every} packets. Below that loss rate CUBIC's window is more than twice Reno's, and the gap keeps widening: Reno's average grows as 1/√*p*, CUBIC's as 1/*p*^(3/4). The model agrees with RFC 9438's closed form (Figure 8: an average of 1.054 × (RTT/*p*)^(3/4) segments, never less than Reno's 1.2/√*p*) to within a few per cent, and that formula crosses twice Reno at about one loss in 27 000.
\nNow pick 10 ms: CUBIC and Reno stay together over the whole range, because a short RTT keeps CUBIC in the Reno-friendly region. That is RFC 9438's Table 2, and the reason CUBIC is harmless inside one datacentre and strong across a continent."
            ),
        )
        .hint("Start from a high loss rate and lower it one step at a time; stop at the first step where the ratio in the readout reaches 2.")
        .text(
            r#"
**Signals before a loss.** Loss is a late signal: by the time a queue drops, it is full, and every packet through it waited. **ECN** (RFC 3168 section 5) gives routers another way: two bits of the IP header, `10` or `01` from a sender that can take a mark, `11` set by a congested router instead of dropping. The receiver echoes the mark with the **ECE** flag in its ACKs until the sender answers with **CWR** (section 6.1). Classic ECN reacts to a mark exactly as to a loss: halve.

**DCTCP** (RFC 8257 section 3) is the datacentre's answer to deep queues. The switch marks every packet that finds its queue longer than a threshold *K*. The sender measures the fraction *M* of its bytes marked in each window, keeps a running average α = α × (1 − *g*) + *g* × *M*, starting from 1, and cuts by half of it: cwnd = cwnd × (1 − α/2). A few marks cost a few per cent; a flow marked window after window is halved. RFC 8257 leaves *g* to the implementation; section 4 notes that "a fixed estimation gain of 1/16 is used in some implementations", and the figure uses it. Linux ships it as the module `tcp_dctcp` (on disk here, not loaded: it would take root).

**BBR** is the other way, without the sawtooth. Linux's `tcp_bbr.c` at v7.0 opens with its model: "bottleneck_bandwidth = windowed_max(delivered / elapsed, 10 round trips)" and "min_rtt = windowed_min(rtt, 10 seconds)", and it paces at about the bandwidth and caps what is in flight at a small multiple of bandwidth × min_rtt (twice, in steady state), so that, in its words, "The core algorithm does not react directly to packet losses or delays". Its module is `tcp_bbr`, also on disk here and not loaded.
"#,
        )
        .figure(
            fig("tcp-cwnd").set("mode", "queue"),
            "One flow through a switch port of 10 Gb/s with 1 500-byte packets and a base RTT of 120 µs: 100 packets fill the path, and the port has room to queue 200 more. Per round trip the window's excess over 100 sits in the queue; a queue over 200 drops, a queue over the marking threshold *K* marks every packet of that round trip. Top: the window; below: the queue, over the last 100 round trips of 3 000. Pick the algorithm and slide *K*. The port, its buffer and the all-or-nothing marking are the model's.",
        )
        .goal(
            "dctcp",
            "Keep the queue at or under 20 packets with no packet dropped and the link busy all the time.",
            fig("tcp-cwnd").set("mode", "queue").set("algo", 0).set("mark", 60),
            "algo=2&shallow=1",
            &format!(
                "DCTCP with a threshold from {band_lo} to {band_hi} packets. The queue then swings between about *K* − 8 and *K* + 1: α settles near 0.1, so each mark trims the window by about 5%, a few packets, and the window never falls below the 100 the link needs.
\nReno with drop-tail fills the whole 200-packet buffer before every loss: 200 packets of 1 500 bytes at 10 Gb/s is 240 µs of queueing, twice the path's own RTT, for every packet behind it. Reno with ECN and *K* = 20 never drops, but each mark halves a window of about 120 packets to 60, and it spends some 40 round trips of every cycle below the 100 the link needs: the link is busy about {ecn_busy}% of the time. Below about {band_lo}, DCTCP's cuts too empty the queue and the link. The DCTCP paper's analysis, quoted in RFC 8257 section 3.1, asks for *K* > (C × RTT)/7, here 100/7 ≈ 14 packets; the model, with one flow and steps of one round trip, gets by with less."
            ),
        )
        .hint("Reno halves on a mark; DCTCP cuts in proportion to how much was marked. Then find the thresholds that keep the queue small without ever emptying it.")
        .text(
            &format!(
                r#"
**Why a training cluster keeps its gradients off TCP.** One step of the running example all-reduces 4.875 GB from every node, {} s of wire time at 200 Gb/s. TCP charges for it three times. Every byte goes through the kernel, copied, and checksummed unless the NIC does it, with an interrupt or a poll for each batch of packets: the next lesson counts that. A collective runs as fast as its slowest flow, and TCP's loss recovery is slow: one timeout at Linux's floor, 200 ms, costs as much as the whole step's transfer. And a loss-driven sender must fill a queue to find the link's limit, which adds delay to every other flow on the port. So the gradients go over RDMA, which bypasses the kernel (lesson 4), on fabrics built not to drop (lesson 5).

TCP stays for everything else: the Kafka cluster that carries the job's metrics, the S3 or HTTPS gateway the checkpoints go to, the scheduler's and Kubernetes' control traffic, your ssh session. These are the flows where the RTT is long, the paths are shared, and a library you did not write must still get its bytes through.
"#,
                tidy(step, 3),
            ),
        )
        .multi(
            "stays",
            "A training cluster has an InfiniBand fabric for GPU traffic and Ethernet beside it. Which of these run over TCP?",
            &[
                "The all-reduce of the gradients, through NCCL over InfiniBand",
                "The job's Kafka producer sending loss curves to the metrics cluster",
                "The upload of a checkpoint to an S3-compatible object store",
                "Your ssh session to the login node",
                "RoCEv2 traffic between two GPUs on the Ethernet side",
            ],
            &[1, 2, 3],
            "Kafka's protocol, HTTPS to an object store and ssh are all TCP: long-lived or short, they cross shared networks and need a byte stream that survives loss. The all-reduce over InfiniBand uses InfiniBand's own transport through RDMA verbs, with no TCP and no kernel in the data path. RoCEv2 is the tempting wrong answer: it runs over Ethernet and IP, but it is InfiniBand's transport inside UDP (*Frames, packets, segments*), not TCP.",
        )
        .text(
            "**What you can do now**

- Say what a sequence number and a cumulative ACK name, and what the SYNs agree: ISN, MSS, window scale, SACK and timestamps.
- Size a receive window to a path's bandwidth-delay product, and give the window scale shift it needs.
- Read `ss -ti` on a live connection: `wscale`, `rto`, `rtt`, `mss`, `cwnd`, `ssthresh`, `snd_wnd`, `rwnd_limited`, `retrans`.
- Compute RFC 6298's RTO from samples, and say where Linux's floor differs and what makes a timer fire spuriously.
- Tell a loss that fast retransmit repairs from one only the timer can, and say what SACK adds.
- Give cwnd and ssthresh after a fast retransmit, CUBIC's K after a cut, and a Reno flow's throughput from the Mathis model.
- Say what ECN and DCTCP change, and why the gradients of a training job leave TCP while its control traffic stays.

Next: where the kernel spends time on all this.",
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

/// A rate in bits a second, as people say it.
fn rate(bps: f64) -> String {
    if bps >= 1e9 {
        format!("{} Gb/s", tidy(bps / 1e9, 1))
    } else if bps >= 1e6 {
        format!("{} Mb/s", tidy(bps / 1e6, 1))
    } else {
        format!("{} kb/s", tidy(bps / 1e3, 1))
    }
}

/// A size in decimal units.
fn size(bytes: f64) -> String {
    if bytes >= 1e6 {
        format!("{} MB", tidy(bytes / 1e6, 2))
    } else if bytes >= 1e3 {
        format!("{} kB", tidy(bytes / 1e3, 1))
    } else {
        format!("{} B", tidy(bytes, 0))
    }
}

/// A polyline through `points`.
fn polyline(points: &[(f64, f64)]) -> String {
    let mut d = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        let _ = std::fmt::Write::write_fmt(
            &mut d,
            format_args!("{}{x:.1} {y:.1}", if i == 0 { "M" } else { " L" }),
        );
    }
    d
}

// The window against the path: tcp-bdp.

/// A path: its name, rate and RTT.
struct Path {
    name: &'static str,
    bps: f64,
    rtt: f64,
}

const PATHS: [Path; 3] = [
    Path {
        name: "Laptops",
        bps: 1e9,
        rtt: 0.0005,
    },
    Path {
        name: "Cluster",
        bps: 200e9,
        rtt: 10e-6,
    },
    Path {
        name: "Long path",
        bps: 10e9,
        rtt: 0.030,
    },
];

/// The receive buffers the slider offers, in bytes: 10 kB to 80 MB in
/// steps of about a quarter.
fn buffers() -> Vec<f64> {
    let steps = [10.0, 12.5, 16.0, 20.0, 25.0, 32.0, 40.0, 50.0, 64.0, 80.0];
    (0..4)
        .flat_map(|e| {
            steps
                .iter()
                .map(move |m| m * 1e3 * 10f64.powi(e))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// One connection's window and throughput on a path.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reach {
    shift: u32,
    field: u32,
    window: f64,
    bps: f64,
    full: bool,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn reach(path: usize, buffer: f64, scaling: bool) -> Reach {
    let p = &PATHS[path];
    let shift = if scaling { shift_for(buffer) } else { 0 };
    let limit = 65_535.0 * f64::from(1u32 << shift);
    let field = (buffer.min(limit) / f64::from(1u32 << shift)).floor() as u32;
    let window = f64::from(field) * f64::from(1u32 << shift);
    let bps = (window * 8.0 / p.rtt).min(p.bps);
    Reach {
        shift,
        field,
        window,
        bps,
        full: window >= bdp_bytes(p.bps, p.rtt) - 1e-6,
    }
}

/// The receive window against the bandwidth-delay product.
#[derive(Clone, Debug)]
pub struct Bdp {
    path: usize,
    buffer: usize,
    scaling: bool,
}

impl Bdp {
    pub fn new(spec: &FigureSpec) -> Self {
        let sizes = buffers();
        let kb = spec.number("kb", 64.0) * 1e3;
        let buffer = sizes
            .iter()
            .position(|&b| b >= kb - 1e-6)
            .unwrap_or(sizes.len() - 1);
        Self {
            path: stop(spec.number("path", 0.0), 0, 2) as usize,
            buffer,
            scaling: !spec.flag("noscale"),
        }
    }

    fn bytes(&self) -> f64 {
        buffers()[self.buffer]
    }

    fn now(&self) -> Reach {
        reach(self.path, self.bytes(), self.scaling)
    }

    /// The buffer is the smallest that fills the link.
    fn smallest(&self) -> bool {
        let sizes = buffers();
        self.now().full
            && (self.buffer == 0 || !reach(self.path, sizes[self.buffer - 1], self.scaling).full)
    }
}

impl Figure for Bdp {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p = &PATHS[self.path];
        let bdp = bdp_bytes(p.bps, p.rtt);
        let r = self.now();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{}: {} and an RTT of {}",
                p.name,
                rate(p.bps),
                rtt_label(p.rtt)
            ),
        );
        // The pipe: one round trip of the path.
        let (x0, w, y) = (8.0, 384.0, 46.0);
        svg.text(
            (x0, y - 8.0),
            "lf-tiny lf-muted",
            &format!("the pipe: one round trip holds {}", size(bdp)),
        );
        svg.rect((x0, y, w, 34.0), 4.0, "lf-box");
        let share = (r.window / bdp).min(1.0);
        if share > 0.0 {
            svg.rect(
                (x0 + 1.0, y + 1.0, (w - 2.0) * share, 32.0),
                3.0,
                "lf-fill-accent",
            );
        }
        let label = format!("window {}", size(r.window));
        if share > 0.45 {
            svg.text((x0 + 10.0, y + 22.0), "lf-small", &label);
        } else {
            svg.text((x0 + (w - 2.0) * share + 8.0, y + 22.0), "lf-small", &label);
        }
        if r.window > bdp * 1.001 {
            svg.text(
                (x0, y + 50.0),
                "lf-tiny lf-muted",
                "the window is more than the pipe: the rest waits in queues",
            );
        } else if !r.full {
            svg.text(
                (x0, y + 50.0),
                "lf-tiny lf-warn",
                &format!(
                    "the sender waits for ACKs {}% of each round trip",
                    tidy((1.0 - share) * 100.0, 0)
                ),
            );
        }
        // The field and the shift.
        let fy = 120.0;
        svg.rect((x0, fy, 180.0, 44.0), 4.0, "lf-c1");
        svg.text((x0 + 8.0, fy + 16.0), "lf-tiny", "window field, 16 bits");
        svg.text(
            (x0 + 8.0, fy + 35.0),
            "lf-mono lf-small",
            &grouped(u128::from(r.field)),
        );
        svg.rect((x0 + 196.0, fy, 188.0, 44.0), 4.0, "lf-c2");
        svg.text(
            (x0 + 204.0, fy + 16.0),
            "lf-tiny",
            if self.scaling {
                "shift in the SYN"
            } else {
                "window scaling off"
            },
        );
        svg.text(
            (x0 + 204.0, fy + 35.0),
            "lf-mono lf-small",
            &format!(
                "{} \u{00d7} 2^{} = {}",
                grouped(u128::from(r.field)),
                r.shift,
                whole(r.window)
            ),
        );
        // The throughput.
        let ty = 186.0;
        svg.text(
            (x0, ty),
            "lf-small",
            &format!("throughput {} of {}", rate(r.bps), rate(p.bps)),
        );
        svg.rect((x0, ty + 6.0, w, 12.0), 3.0, "lf-box");
        svg.rect(
            (x0 + 1.0, ty + 7.0, (w - 2.0) * (r.bps / p.bps), 10.0),
            2.0,
            if r.full {
                "lf-fill-good"
            } else {
                "lf-fill-warn"
            },
        );
        let step = ring_bytes() * 8.0 / r.bps.max(1.0);
        svg.text(
            (x0, ty + 40.0),
            "lf-small",
            &format!(
                "a training step's 4.875 GB: {} s at this rate",
                tidy(step, if step < 10.0 { 3 } else { 1 })
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let sizes = buffers();
        vec![
            pick(
                "path",
                "Path",
                &["Laptops", "Cluster", "Long path"],
                self.path,
            ),
            slider(
                "buffer",
                "Receive buffer",
                (0.0, (sizes.len() - 1) as f64, 1.0),
                self.buffer as f64,
                size(self.bytes()),
            ),
            toggle("scaling", "Window scaling", self.scaling),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("path") {
            self.path = i.min(2);
        }
        if let Some(v) = action.set("buffer") {
            self.buffer = stop(v, 0, buffers().len() as u32 - 1) as usize;
        }
        if action.pressed() == Some("scaling") {
            self.scaling = !self.scaling;
        }
    }

    fn readout(&self) -> String {
        let p = &PATHS[self.path];
        let r = self.now();
        format!(
            "{}: a receive buffer of {} gives a window of {} bytes against a bandwidth-delay product of {} bytes, with a shift of {}, so one connection reaches {} of {}.",
            p.name,
            size(self.bytes()),
            whole(r.window),
            whole(bdp_bytes(p.bps, p.rtt)),
            r.shift,
            rate(r.bps),
            rate(p.bps)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "path" => is(want, self.path as f64),
            "smallest" => flag(want, self.smallest()),
            "full" => flag(want, self.now().full),
            "scaling" => flag(want, self.scaling),
            "shift" => is(want, f64::from(self.now().shift)),
            _ => false,
        })
    }
}

/// An RTT as people say it.
fn rtt_label(rtt: f64) -> String {
    if rtt >= 1e-3 {
        format!("{} ms", tidy(rtt * 1e3, 1))
    } else {
        format!("{} \u{00b5}s", tidy(rtt * 1e6, 1))
    }
}

// The retransmission timer: tcp-rto.

/// What became of one RTT sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Fed to the estimator.
    Used,
    /// The ACK of a resent segment: refused by Karn's rule.
    Karn,
    /// Later than the RTO: the timer fired first.
    Fired,
}

/// One sample and the state after it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sample {
    ms: f64,
    kind: Kind,
    rto: f64,
}

/// Linux's largest RTO, in ms (`TCP_RTO_MAX`).
const RTO_CAP: f64 = 120_000.0;

/// RFC 6298's estimator, with RFC 6298's floor or Linux's.
#[derive(Clone, Debug)]
pub struct Rto {
    linux: bool,
    next: u32,
    samples: Vec<Sample>,
    est: Option<(f64, f64)>,
    rto: f64,
    fired: u32,
    refused: u32,
}

impl Rto {
    pub fn new(spec: &FigureSpec) -> Self {
        let mut f = Self {
            linux: spec.text("floor", "rfc") == "linux",
            next: stop(spec.number("next", 100.0), 10, 2000),
            samples: Vec::new(),
            est: None,
            rto: 1000.0,
            fired: 0,
            refused: 0,
        };
        if spec.text("trace", "steady") == "steady" {
            for _ in 0..8 {
                f.add(20.0, false);
            }
        }
        f
    }

    /// The RTO the estimator gives now, under the chosen floor.
    fn computed(&self) -> f64 {
        match self.est {
            None => 1000.0,
            Some((srtt, rttvar)) => {
                let rto = if self.linux {
                    srtt + (4.0 * rttvar).max(200.0)
                } else {
                    (srtt + 4.0 * rttvar).max(1000.0)
                };
                rto.min(RTO_CAP)
            }
        }
    }

    fn add(&mut self, ms: f64, resent: bool) {
        let kind = if resent {
            self.refused += 1;
            Kind::Karn
        } else if ms > self.rto {
            self.fired += 1;
            self.rto = (self.rto * 2.0).min(RTO_CAP);
            Kind::Fired
        } else {
            self.est = Some(match self.est {
                None => (ms, ms / 2.0),
                Some((srtt, rttvar)) => (
                    0.875 * srtt + 0.125 * ms,
                    0.75 * rttvar + 0.25 * (srtt - ms).abs(),
                ),
            });
            self.rto = self.computed();
            Kind::Used
        };
        self.samples.push(Sample {
            ms,
            kind,
            rto: self.rto,
        });
    }
}

const SHOWN: usize = 12;

impl Figure for Rto {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (srtt, rttvar) = self.est.unwrap_or((0.0, 0.0));
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "SRTT {} ms \u{00b7} RTTVAR {} ms \u{00b7} RTO {} ms",
                tidy(srtt, 1),
                tidy(rttvar, 1),
                whole(self.rto)
            ),
        );
        svg.text(
            (8.0, 32.0),
            "lf-tiny lf-muted",
            if self.linux {
                "Linux: RTO = SRTT + max(4 \u{00d7} RTTVAR, 200 ms)"
            } else {
                "RFC 6298: RTO = max(SRTT + 4 \u{00d7} RTTVAR, 1 s)"
            },
        );
        let shown: Vec<&Sample> = self
            .samples
            .iter()
            .skip(self.samples.len().saturating_sub(SHOWN))
            .collect();
        let top = shown
            .iter()
            .map(|s| s.ms.max(s.rto))
            .fold(self.rto.max(100.0), f64::max)
            * 1.12;
        let (x0, y0, h, cw) = (40.0, 48.0, 170.0, 29.0);
        let y_of = |v: f64| y0 + h - h * (v / top).min(1.0);
        svg.line((x0, y0 + h), (x0 + cw * SHOWN as f64, y0 + h), "lf-rule");
        svg.text((x0 - 4.0, y0 + 8.0), "lf-end lf-tiny lf-muted", &whole(top));
        svg.text((x0 - 4.0, y0 + h), "lf-end lf-tiny lf-muted", "0 ms");
        let mut line = Vec::new();
        for (i, s) in shown.iter().enumerate() {
            let x = x0 + cw * i as f64;
            let top_y = y_of(s.ms);
            let class = match s.kind {
                Kind::Used => "lf-c1",
                Kind::Karn => "lf-box",
                Kind::Fired => "lf-fill-bad",
            };
            svg.rect(
                (x + 4.0, top_y, cw - 8.0, (y0 + h - top_y).max(1.0)),
                2.0,
                class,
            );
            let mark = match s.kind {
                Kind::Used => whole(s.ms),
                Kind::Karn => "Karn".to_owned(),
                Kind::Fired => "fired".to_owned(),
            };
            svg.text((x + cw / 2.0, y0 + h + 13.0), "lf-mid lf-tiny", &mark);
            line.push((x + cw / 2.0, y_of(s.rto)));
        }
        if !line.is_empty() {
            svg.path(&polyline(&line), "lf-none lf-accent-line");
            for &(x, y) in &line {
                svg.circle((x, y), 2.5, "lf-dot");
            }
            if let Some(&(x, y)) = line.last() {
                svg.text(
                    (x.min(360.0), (y - 6.0).max(42.0)),
                    "lf-end lf-tiny lf-accent",
                    "RTO",
                );
            }
        }
        svg.text(
            (8.0, y0 + h + 32.0),
            "lf-small",
            &format!(
                "{}, {} refused by Karn's rule",
                counted(self.fired as usize, "spurious timeout", "spurious timeouts"),
                self.refused
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rtt",
                "Next RTT sample",
                (10.0, 2000.0, 10.0),
                f64::from(self.next),
                format!("{} ms", self.next),
            ),
            button("add", "Add the sample", true),
            button("resent", "Add it as the ACK of a resent segment", true),
            pick(
                "floor",
                "Floor",
                &["RFC 6298", "Linux"],
                usize::from(self.linux),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("rtt") {
            self.next = stop(v, 10, 2000);
        }
        match action.pressed() {
            Some("add") => self.add(f64::from(self.next), false),
            Some("resent") => self.add(f64::from(self.next), true),
            _ => {}
        }
        if let Some(i) = action.picked("floor") {
            self.linux = i == 1;
            self.rto = self.computed();
        }
    }

    fn readout(&self) -> String {
        let (srtt, rttvar) = self.est.unwrap_or((0.0, 0.0));
        format!(
            "After {}, SRTT is {} ms and RTTVAR {} ms, so the RTO under {} is {} ms; {} so far.",
            counted(self.samples.len(), "sample", "samples"),
            tidy(srtt, 1),
            tidy(rttvar, 1),
            if self.linux {
                "Linux's rule"
            } else {
                "RFC 6298"
            },
            whole(self.rto),
            counted(self.fired as usize, "spurious timeout", "spurious timeouts"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "floor" => want == if self.linux { "linux" } else { "rfc" },
            "spurious" => flag(want, self.fired > 0),
            "refused" => flag(want, self.refused > 0),
            _ => false,
        })
    }
}

// One transfer, a flight at a time: tcp-loss.

/// Segments in the transfer, and their size.
const SEGS: u32 = 24;
const MSS: u32 = 1000;
/// RFC 5681's initial window for an SMSS of at most 1 095 bytes.
const IW: f64 = 4.0;
const RTT_MS: u32 = 100;
const RTO_MS: u32 = 1000;

/// What happens to a segment of the next flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Arrives,
    SegLost,
    AckLost,
}

/// An ACK the receiver sent: the segment it expects next, its SACK
/// blocks (first and last segment), and what became of it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AckSent {
    ack: u32,
    sack: Vec<(u32, u32)>,
    lost: bool,
    dup: bool,
}

/// One round trip, as played.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Round {
    sent: Vec<(u32, bool, Fate)>,
    acks: Vec<AckSent>,
    notes: Vec<String>,
}

/// A transfer of 24 segments under RFC 5681's rules.
#[derive(Clone, Debug)]
pub struct Loss {
    sack: bool,
    got: Vec<bool>,
    sacked: Vec<bool>,
    una: u32,
    nxt: u32,
    cwnd: f64,
    ssthresh: f64,
    dupacks: u32,
    recover: Option<u32>,
    resent_now: Vec<u32>,
    queue: Vec<u32>,
    plan: Vec<Fate>,
    rounds: u32,
    ms: u32,
    fast: u32,
    timeouts: u32,
    spurious: u32,
    last: Round,
}

/// The byte a segment starts at.
fn byte(seg: u32) -> u32 {
    (seg - 1) * MSS
}

impl Loss {
    pub fn new(spec: &FigureSpec) -> Self {
        Self::fresh(spec.flag("sack"))
    }

    fn fresh(sack: bool) -> Self {
        let n = SEGS as usize + 2;
        Self {
            sack,
            got: vec![false; n],
            sacked: vec![false; n],
            una: 1,
            nxt: 1,
            cwnd: IW,
            ssthresh: 64.0,
            dupacks: 0,
            recover: None,
            resent_now: Vec::new(),
            queue: Vec::new(),
            plan: Vec::new(),
            rounds: 0,
            ms: 0,
            fast: 0,
            timeouts: 0,
            spurious: 0,
            last: Round::default(),
        }
    }

    fn done(&self) -> bool {
        self.una > SEGS
    }

    /// Resends still owed.
    fn owed(&self) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        for &s in &self.queue {
            if s >= self.una && !self.sacked[s as usize] && !out.contains(&s) {
                out.push(s);
            }
        }
        out
    }

    /// Nothing more can be sent, and data is outstanding: only the timer
    /// can move the sender.
    fn stuck(&self) -> bool {
        !self.done() && self.owed().is_empty() && self.nxt > SEGS
    }

    /// The segments of the next flight, and whether each is a resend.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn flight(&self) -> Vec<(u32, bool)> {
        if self.done() {
            return Vec::new();
        }
        if self.stuck() {
            let first = (self.una..self.nxt)
                .find(|&s| !self.sacked[s as usize])
                .unwrap_or(self.una);
            return vec![(first, true)];
        }
        let room = self.cwnd.floor().max(1.0) as usize;
        let mut out: Vec<(u32, bool)> = self.owed().into_iter().map(|s| (s, true)).collect();
        out.truncate(room);
        let mut s = self.nxt;
        while out.len() < room && s <= SEGS {
            out.push((s, false));
            s += 1;
        }
        out
    }

    /// The first segment the receiver lacks.
    fn first_missing(&self) -> u32 {
        (1..=SEGS)
            .find(|&s| !self.got[s as usize])
            .unwrap_or(SEGS + 1)
    }

    /// The receiver's SACK blocks after `seg` arrived: the block holding
    /// it first, then the others, newest end first; three at most.
    fn blocks(&self, seg: u32, ack: u32) -> Vec<(u32, u32)> {
        let mut runs: Vec<(u32, u32)> = Vec::new();
        let mut s = ack + 1;
        while s <= SEGS {
            if self.got[s as usize] {
                let start = s;
                while s < SEGS && self.got[s as usize + 1] {
                    s += 1;
                }
                runs.push((start, s));
            }
            s += 1;
        }
        runs.sort_by_key(|&(a, b)| (!(a <= seg && seg <= b), std::cmp::Reverse(b)));
        runs.truncate(3);
        runs
    }

    /// Queue every hole below the highest SACKed segment, once a recovery.
    fn queue_holes(&mut self) {
        let Some(high) = (self.una..self.nxt)
            .rev()
            .find(|&s| self.sacked[s as usize])
        else {
            return;
        };
        for s in self.una..high {
            if !self.sacked[s as usize] && !self.resent_now.contains(&s) {
                self.queue.push(s);
                self.resent_now.push(s);
            }
        }
    }

    /// The sender takes one ACK; whether it was a duplicate.
    fn on_ack(&mut self, a: &AckSent, notes: &mut Vec<String>) -> bool {
        if self.sack {
            for &(l, r) in &a.sack {
                for s in l..=r {
                    self.sacked[s as usize] = true;
                }
            }
        }
        if a.ack > self.una {
            self.una = a.ack;
            self.dupacks = 0;
            if let Some(rec) = self.recover {
                if self.una >= rec {
                    self.recover = None;
                    self.resent_now.clear();
                    self.cwnd = self.ssthresh;
                    notes.push(format!(
                        "ACK {} covers the recovery: cwnd = ssthresh = {}.",
                        grouped(u128::from(byte(self.una))),
                        tidy(self.ssthresh, 1)
                    ));
                } else if self.sack {
                    self.queue_holes();
                } else if !self.resent_now.contains(&self.una) {
                    self.queue.push(self.una);
                    self.resent_now.push(self.una);
                    notes.push(format!(
                        "A partial ACK, {}: segment {} is missing too; resend it.",
                        grouped(u128::from(byte(self.una))),
                        self.una
                    ));
                }
            } else if self.cwnd < self.ssthresh {
                self.cwnd += 1.0;
            } else {
                self.cwnd += 1.0 / self.cwnd;
            }
            false
        } else if a.ack == self.una && self.una < self.nxt {
            self.dupacks += 1;
            if self.dupacks == 3 && self.recover.is_none() {
                self.fast += 1;
                let flight = f64::from(self.nxt - self.una);
                self.ssthresh = (flight / 2.0).max(2.0);
                self.cwnd = self.ssthresh;
                self.recover = Some(self.nxt);
                self.queue.push(self.una);
                self.resent_now.push(self.una);
                notes.push(format!(
                    "3 duplicate ACKs for byte {}: fast retransmit of segment {}; ssthresh = {}/2 = {}, cwnd {}.",
                    grouped(u128::from(byte(self.una))),
                    self.una,
                    self.nxt - self.una,
                    tidy(self.ssthresh, 1),
                    tidy(self.cwnd, 1)
                ));
                if self.sack {
                    self.queue_holes();
                }
            } else if self.recover.is_some() && self.sack {
                self.queue_holes();
            }
            true
        } else {
            false
        }
    }

    /// One round trip: the flight goes out, its ACKs come back.
    fn play(&mut self) {
        if self.done() {
            return;
        }
        let mut round = Round::default();
        if self.stuck() {
            self.timeouts += 1;
            self.ms += RTO_MS;
            let out = f64::from(self.nxt - self.una);
            self.ssthresh = (out / 2.0).max(2.0);
            self.cwnd = 1.0;
            self.dupacks = 0;
            self.recover = None;
            self.resent_now.clear();
            self.queue = (self.una..self.nxt)
                .filter(|&s| !self.sacked[s as usize])
                .collect();
            round.notes.push(format!(
                "No ACK moved for an RTO ({RTO_MS} ms): the timer fired. ssthresh {}, cwnd 1, resend from segment {}.",
                tidy(self.ssthresh, 1),
                self.queue.first().copied().unwrap_or(self.una)
            ));
        } else {
            self.ms += RTT_MS;
        }
        let flight = self.flight();
        for (i, &(seg, resent)) in flight.iter().enumerate() {
            let fate = self.plan.get(i).copied().unwrap_or(Fate::Arrives);
            round.sent.push((seg, resent, fate));
            if resent && let Some(at) = self.queue.iter().position(|&s| s == seg) {
                self.queue.remove(at);
            }
            self.nxt = self.nxt.max(seg + 1);
        }
        for &(seg, resent, fate) in &round.sent.clone() {
            if fate == Fate::SegLost {
                continue;
            }
            let had = self.got[seg as usize];
            self.got[seg as usize] = true;
            if resent && had {
                self.spurious += 1;
                round.notes.push(format!(
                    "Segment {seg} had arrived before: a spurious retransmission, which a D-SACK reports."
                ));
            }
            let ack = self.first_missing();
            let sack = if self.sack {
                self.blocks(seg, ack)
            } else {
                Vec::new()
            };
            let mut a = AckSent {
                ack,
                sack,
                lost: fate == Fate::AckLost,
                dup: false,
            };
            if !a.lost {
                a.dup = self.on_ack(&a, &mut round.notes);
            }
            round.acks.push(a);
        }
        self.queue.retain(|&s| s >= self.una);
        self.plan.clear();
        self.rounds += 1;
        if self.done() {
            round.notes.push(format!(
                "All {} bytes acknowledged.",
                grouped(u128::from(SEGS * MSS))
            ));
        } else if self.stuck() {
            round.notes.push(
                "Nothing more may be sent and nothing comes back: the sender waits for the timer."
                    .to_owned(),
            );
        }
        self.last = round;
    }

    fn fate(&self, i: usize) -> Fate {
        self.plan.get(i).copied().unwrap_or(Fate::Arrives)
    }

    fn cycle(&mut self, i: usize) {
        let n = self.flight().len();
        if i >= n {
            return;
        }
        if self.plan.len() < n {
            self.plan.resize(n, Fate::Arrives);
        }
        self.plan[i] = match self.plan[i] {
            Fate::Arrives => Fate::SegLost,
            Fate::SegLost => Fate::AckLost,
            Fate::AckLost => Fate::Arrives,
        };
    }
}

impl Figure for Loss {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let ss = if self.ssthresh >= 64.0 {
            "64".to_owned()
        } else {
            tidy(self.ssthresh, 1)
        };
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "Round {} \u{00b7} {} s \u{00b7} cwnd {} \u{00b7} ssthresh {} \u{00b7} ACK {}",
                self.rounds,
                tidy(f64::from(self.ms) / 1000.0, 1),
                tidy(self.cwnd, 1),
                ss,
                grouped(u128::from(byte(self.una)))
            ),
        );
        // The transfer, as the receiver holds it.
        let (x0, cw) = (8.0, 16.0);
        let y = 26.0;
        for s in 1..=SEGS {
            let x = x0 + cw * f64::from(s - 1);
            let class = if s < self.una {
                "lf-fill-good"
            } else if self.got[s as usize] {
                "lf-c2"
            } else if s < self.nxt {
                "lf-fill-bad"
            } else {
                "lf-box"
            };
            svg.rect((x + 0.5, y, cw - 1.0, 18.0), 2.0, class);
            svg.text((x + cw / 2.0, y + 13.0), "lf-mid lf-tiny", &s.to_string());
        }
        svg.text(
            (x0, y + 31.0),
            "lf-tiny lf-muted",
            "green: acknowledged \u{00b7} tinted: held, not yet acknowledged \u{00b7} red: lost",
        );
        // The next flight.
        let fy = 80.0;
        let flight = self.flight();
        let fw = 24.0;
        if self.done() {
            svg.text((x0, fy), "lf-small", "Done: nothing left to send.");
        } else {
            svg.text(
                (x0, fy),
                "lf-small",
                if self.stuck() {
                    "Next, when the timer fires (press to lose it):"
                } else {
                    "Next flight (press: lose the segment, then its ACK):"
                },
            );
            for (i, &(seg, resent)) in flight.iter().enumerate() {
                let x = x0 + fw * i as f64;
                let fate = self.fate(i);
                let class = match fate {
                    Fate::Arrives if resent => "lf-bit lf-c3",
                    Fate::Arrives => "lf-bit",
                    Fate::SegLost => "lf-bit lf-fill-bad",
                    Fate::AckLost => "lf-bit lf-fill-warn",
                };
                let what = match fate {
                    Fate::Arrives => "arrives",
                    Fate::SegLost => "is lost",
                    Fate::AckLost => "arrives, its ACK is lost",
                };
                let label = format!("Segment {seg} {what}");
                svg.hit(&format!("seg:{i}"), &label, |s| {
                    s.rect((x + 1.0, fy + 8.0, fw - 2.0, 22.0), 3.0, class);
                });
                svg.text(
                    (x + fw / 2.0, fy + 23.0),
                    "lf-mid lf-tiny",
                    &seg.to_string(),
                );
                let under = match fate {
                    Fate::Arrives if resent => "again",
                    Fate::Arrives => "",
                    Fate::SegLost => "seg",
                    Fate::AckLost => "ack",
                };
                if !under.is_empty() {
                    svg.text((x + fw / 2.0, fy + 42.0), "lf-mid lf-tiny", under);
                }
            }
        }
        // The last round's ACKs.
        let ay = 148.0;
        if self.rounds == 0 {
            svg.text((x0, ay), "lf-small lf-muted", "No ACKs yet: press Send.");
        } else {
            svg.text(
                (x0, ay),
                "lf-small",
                "Last round's ACKs (next byte expected, in thousands):",
            );
            for (i, a) in self.last.acks.iter().enumerate() {
                let x = x0 + fw * i as f64;
                let class = if a.lost {
                    "lf-box lf-dash"
                } else if a.dup {
                    "lf-fill-warn"
                } else {
                    "lf-c1"
                };
                svg.rect((x + 1.0, ay + 8.0, fw - 2.0, 22.0), 3.0, class);
                svg.text(
                    (x + fw / 2.0, ay + 23.0),
                    "lf-mid lf-tiny",
                    &(byte(a.ack) / 1000).to_string(),
                );
                let under = if a.lost {
                    "lost"
                } else if a.dup {
                    "dup"
                } else {
                    ""
                };
                if !under.is_empty() {
                    svg.text((x + fw / 2.0, ay + 42.0), "lf-mid lf-tiny", under);
                }
            }
            let sack = self
                .last
                .acks
                .iter()
                .rev()
                .find(|a| !a.lost && !a.sack.is_empty());
            if let Some(a) = sack {
                let blocks: Vec<String> = a
                    .sack
                    .iter()
                    .map(|&(l, r)| {
                        format!(
                            "{}\u{2013}{}",
                            grouped(u128::from(byte(l))),
                            grouped(u128::from(byte(r) + MSS))
                        )
                    })
                    .collect();
                svg.text(
                    (x0, ay + 60.0),
                    "lf-tiny",
                    &format!("Last SACK blocks: {}", blocks.join(", ")),
                );
            }
        }
        // What the sender did.
        let ny = 228.0;
        for (i, note) in self.last.notes.iter().take(4).enumerate() {
            let class = if note.contains("timer") || note.contains("spurious") {
                "lf-tiny lf-bad"
            } else {
                "lf-tiny"
            };
            for (j, line) in wrap(note, 74).into_iter().enumerate().take(2) {
                svg.text((x0, ny + 20.0 * i as f64 + 10.0 * j as f64), class, &line);
            }
        }
        svg.text(
            (x0, 324.0),
            "lf-tiny lf-muted",
            &format!(
                "SACK {} \u{00b7} {} \u{00b7} {}",
                if self.sack { "on" } else { "off" },
                counted(self.fast as usize, "fast retransmit", "fast retransmits"),
                counted(self.timeouts as usize, "timeout", "timeouts")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (label, enabled) = if self.done() {
            ("Done", false)
        } else if self.stuck() {
            ("Wait for the timer", true)
        } else {
            ("Send the flight", true)
        };
        vec![
            button("send", label, enabled),
            toggle("sack", "SACK", self.sack),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("send") => self.play(),
            Some("sack") => *self = Self::fresh(!self.sack),
            Some("reset") => *self = Self::fresh(self.sack),
            _ => {}
        }
        if let Some(i) = action.hit("seg:").and_then(|i| i.parse::<usize>().ok()) {
            self.cycle(i);
        }
    }

    fn readout(&self) -> String {
        let next = self.flight();
        let next_text = if next.is_empty() {
            "nothing is left to send".to_owned()
        } else {
            let resends: Vec<String> = next
                .iter()
                .filter(|(_, r)| *r)
                .map(|(s, _)| s.to_string())
                .collect();
            let fresh = next.iter().filter(|(_, r)| !*r).count();
            match (resends.is_empty(), fresh) {
                (true, n) => format!(
                    "the next flight sends {}",
                    counted(n, "new segment", "new segments")
                ),
                (false, 0) => format!("the next flight resends segment {}", resends.join(", ")),
                (false, n) => format!(
                    "the next flight resends segment {} and sends {}",
                    resends.join(", "),
                    counted(n, "new one", "new ones")
                ),
            }
        };
        format!(
            "After {} ({} s), the receiver has acknowledged {} bytes, cwnd is {} segments, there have been {} and {}, and {}.",
            counted(self.rounds as usize, "round", "rounds"),
            tidy(f64::from(self.ms) / 1000.0, 1),
            grouped(u128::from(byte(self.una))),
            tidy(self.cwnd, 1),
            counted(self.fast as usize, "fast retransmit", "fast retransmits"),
            counted(self.timeouts as usize, "timeout", "timeouts"),
            next_text
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "fastrtx" => flag(want, self.fast > 0),
            "timeout" => flag(want, self.timeouts > 0),
            "spurious" => flag(want, self.spurious > 0),
            "done" => flag(want, self.done()),
            "sack" => flag(want, self.sack),
            _ => false,
        })
    }
}

/// `text` cut into lines of at most `width` characters, at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ').filter(|w| !w.is_empty()) {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

// The congestion window: tcp-cwnd.

/// Loss rates the slider offers: one loss in 10^(2 + i/4) packets.
const LOSS_STEPS: u32 = 17;

fn loss_rate(i: u32) -> f64 {
    10f64.powf(-(2.0 + f64::from(i) / 4.0))
}

fn every_label(i: u32) -> String {
    whole(1.0 / loss_rate(i))
}

const RTTS: [f64; 2] = [0.010, 0.100];

/// A window trace: the average over the measured cycles and the window
/// per round trip over them.
#[derive(Clone, Debug, Default, PartialEq)]
struct Trace {
    avg: f64,
    windows: Vec<f64>,
    cycle: f64,
}

/// Reno or CUBIC, per round trip, with a loss every 1/p packets. Both
/// start in congestion avoidance at 10 segments, as RFC 9438 section 4.10
/// has CUBIC do after a slow start ended without a loss (K = 0, W_max the
/// window); averages over `meas` losses after `warm`.
fn loss_run(cubic: bool, p: f64, rtt: f64) -> Trace {
    let (warm, meas) = if cubic { (400, 50) } else { (20, 20) };
    let every = 1.0 / p;
    let mut w: f64 = 10.0;
    let mut count = 0.0;
    let mut losses = 0;
    let mut windows = Vec::new();
    let (mut t, mut w_max, mut k, mut w_est, mut prior) = (0.0, w, 0.0, w, w);
    let mut alpha = 3.0 * (1.0 - BETA_CUBIC) / (1.0 + BETA_CUBIC);
    let mut steps = 0;
    while losses < warm + meas && steps < 3_000_000 {
        steps += 1;
        count += w;
        if losses >= warm {
            windows.push(w);
        }
        if count >= every {
            count -= every;
            losses += 1;
            if cubic {
                w_max = w;
                prior = w;
                w = (w * BETA_CUBIC).max(2.0);
                t = 0.0;
                k = ((w_max - w) / C_CUBIC).cbrt();
                w_est = w;
                alpha = 3.0 * (1.0 - BETA_CUBIC) / (1.0 + BETA_CUBIC);
            } else {
                w = (w / 2.0).max(2.0);
            }
            continue;
        }
        if cubic {
            t += rtt;
            let target = (C_CUBIC * (t - k).powi(3) + w_max).clamp(w, 1.5 * w);
            w_est += alpha;
            if w_est >= prior {
                alpha = 1.0;
            }
            w = target.max(w_est);
        } else {
            w += 1.0;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let n = windows.len().max(1) as f64;
    Trace {
        avg: windows.iter().sum::<f64>() / n,
        cycle: n / f64::from(meas),
        windows,
    }
}

/// The algorithms behind the switch queue.
const ALGOS: [&str; 3] = ["Reno, drop-tail", "Reno with ECN", "DCTCP"];
/// Packets that fill the path, and the port's buffer.
const PIPE: f64 = 100.0;
const BUFFER: f64 = 200.0;
const Q_STEPS: usize = 3000;
const Q_MEASURE: usize = 1000;
const Q_SHOWN: usize = 100;

/// One flow through the port, per round trip.
#[derive(Clone, Debug, Default, PartialEq)]
struct Queued {
    windows: Vec<f64>,
    queues: Vec<f64>,
    max_q: f64,
    min_q: f64,
    busy: f64,
    drops: u32,
    alpha: f64,
}

fn queue_run(algo: usize, mark: f64) -> Queued {
    let g = 1.0 / 16.0;
    let mut w: f64 = 10.0;
    let mut slow = true;
    let mut alpha: f64 = 1.0;
    let mut out = Queued {
        min_q: f64::MAX,
        ..Queued::default()
    };
    let mut busy = 0.0;
    for step in 0..Q_STEPS {
        let mut q = (w - PIPE).max(0.0);
        let lost = q > BUFFER;
        if lost {
            q = BUFFER;
        }
        let marked = algo > 0 && q > mark;
        if step >= Q_STEPS - Q_MEASURE {
            out.max_q = out.max_q.max(q);
            out.min_q = out.min_q.min(q);
            busy += w.min(PIPE) / PIPE;
            out.drops += u32::from(lost);
        }
        if step >= Q_STEPS - Q_SHOWN {
            out.windows.push(w);
            out.queues.push(q);
        }
        if algo == 2 {
            alpha = (1.0 - g) * alpha + g * f64::from(u8::from(marked));
        }
        if lost || marked {
            slow = false;
            w = if algo == 2 && !lost {
                w * (1.0 - alpha / 2.0)
            } else {
                w / 2.0
            }
            .max(2.0);
        } else if slow {
            w *= 2.0;
        } else {
            w += 1.0;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let measured = Q_MEASURE as f64;
    out.busy = busy / measured;
    out.alpha = alpha;
    out
}

/// What the queue goal asks: at most `depth` packets queued, no drop, the
/// link busy every round trip.
fn shallow(q: &Queued, depth: f64) -> bool {
    q.max_q <= depth + 1e-9 && q.drops == 0 && q.busy >= 0.999_999
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Loss,
    Queue,
}

/// The congestion window per round trip.
#[derive(Clone, Debug)]
pub struct Cwnd {
    mode: Mode,
    loss: u32,
    rtt: usize,
    algo: usize,
    mark: u32,
    reno: Trace,
    cubic: Trace,
    queued: Queued,
    twice: bool,
}

/// The depth the queue goal names.
const SHALLOW: f64 = 20.0;

impl Cwnd {
    pub fn new(spec: &FigureSpec) -> Self {
        let mut f = Self {
            mode: if spec.text("mode", "loss") == "queue" {
                Mode::Queue
            } else {
                Mode::Loss
            },
            loss: stop(spec.number("loss", 4.0), 0, LOSS_STEPS - 1),
            rtt: usize::from(spec.number("rtt", 100.0) >= 50.0),
            algo: stop(spec.number("algo", 2.0), 0, 2) as usize,
            mark: stop(spec.number("mark", 60.0), 1, 100),
            reno: Trace::default(),
            cubic: Trace::default(),
            queued: Queued::default(),
            twice: false,
        };
        f.run();
        f
    }

    fn ratio(i: u32, rtt: usize) -> f64 {
        let p = loss_rate(i);
        loss_run(true, p, RTTS[rtt]).avg / loss_run(false, p, RTTS[rtt]).avg
    }

    /// The step of the largest loss rate at which CUBIC averages at least
    /// twice Reno's window.
    fn twice_index(rtt: usize) -> u32 {
        (0..LOSS_STEPS)
            .find(|&i| Self::ratio(i, rtt) >= 2.0)
            .unwrap_or(LOSS_STEPS)
    }

    /// The thresholds at which DCTCP keeps the queue within `depth`.
    fn dctcp_band(depth: f64) -> (u32, u32) {
        let ok: Vec<u32> = (1..=100)
            .filter(|&k| shallow(&queue_run(2, f64::from(k)), depth))
            .collect();
        (
            ok.first().copied().unwrap_or(0),
            ok.last().copied().unwrap_or(0),
        )
    }

    fn run(&mut self) {
        match self.mode {
            Mode::Loss => {
                let p = loss_rate(self.loss);
                self.reno = loss_run(false, p, RTTS[self.rtt]);
                self.cubic = loss_run(true, p, RTTS[self.rtt]);
                let here = self.cubic.avg / self.reno.avg >= 2.0;
                self.twice = here && (self.loss == 0 || Self::ratio(self.loss - 1, self.rtt) < 2.0);
            }
            Mode::Queue => {
                self.queued = queue_run(self.algo, f64::from(self.mark));
            }
        }
    }

    fn draw_loss(&self, svg: &mut Svg) {
        let span = ((self.reno.cycle * 3.0).ceil() as usize)
            .min(self.reno.windows.len())
            .min(self.cubic.windows.len())
            .max(2);
        let reno = &self.reno.windows[self.reno.windows.len() - span..];
        let cubic = &self.cubic.windows[self.cubic.windows.len() - span..];
        let top = reno.iter().chain(cubic).copied().fold(1.0, f64::max) * 1.1;
        let (x0, y0, w, h) = (44.0, 40.0, 346.0, 190.0);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "1 loss in {} packets, RTT {} ms",
                every_label(self.loss),
                tidy(RTTS[self.rtt] * 1e3, 0)
            ),
        );
        svg.text(
            (8.0, 32.0),
            "lf-tiny lf-muted",
            &format!(
                "CUBIC averages {}, Reno {} segments: {} times",
                whole(self.cubic.avg),
                whole(self.reno.avg),
                tidy(self.cubic.avg / self.reno.avg, 2)
            ),
        );
        svg.line((x0, y0 + h), (x0 + w, y0 + h), "lf-rule");
        svg.line((x0, y0), (x0, y0 + h), "lf-rule");
        svg.text((x0 - 4.0, y0 + 8.0), "lf-end lf-tiny lf-muted", &whole(top));
        svg.text((x0 - 4.0, y0 + h), "lf-end lf-tiny lf-muted", "0");
        #[allow(clippy::cast_precision_loss)]
        let pts = |ws: &[f64]| -> Vec<(f64, f64)> {
            let n = ws.len();
            let every = (n / 240).max(1);
            ws.iter()
                .enumerate()
                .filter(|(i, _)| i % every == 0 || *i == n - 1)
                .map(|(i, &v)| (x0 + w * i as f64 / (n - 1) as f64, y0 + h - h * v / top))
                .collect()
        };
        svg.path(&polyline(&pts(reno)), "lf-none lf-line lf-dash");
        svg.path(&polyline(&pts(cubic)), "lf-none lf-accent-line");
        // Two averages closer than a line of text: Reno's label goes
        // left of CUBIC's instead of on top of it.
        let at = |avg: f64| y0 + h - h * avg / top;
        let close = (at(self.cubic.avg) - at(self.reno.avg)).abs() < 12.0;
        for (avg, name, class, end) in [
            (self.cubic.avg, "CUBIC avg", "lf-tiny lf-accent", x0 + w),
            (
                self.reno.avg,
                "Reno avg",
                "lf-tiny",
                if close { x0 + w - 62.0 } else { x0 + w },
            ),
        ] {
            let y = at(avg);
            svg.line((x0, y), (x0 + w, y), "lf-rule lf-dash");
            svg.text((end, y - 3.0), &format!("lf-end {class}"), name);
        }
        svg.text(
            (x0, y0 + h + 14.0),
            "lf-tiny lf-muted",
            &format!(
                "the last {} round trips ({} s); window in segments",
                span,
                tidy(span as f64 * RTTS[self.rtt], 1)
            ),
        );
        svg.text(
            (x0, y0 + h + 28.0),
            "lf-tiny lf-muted",
            &format!(
                "Mathis model for Reno: 1.22/\u{221a}p = {} segments",
                whole((1.5 / loss_rate(self.loss)).sqrt())
            ),
        );
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw_queue(&self, svg: &mut Svg) {
        let q = &self.queued;
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{}{}",
                ALGOS[self.algo],
                if self.algo == 0 {
                    String::new()
                } else {
                    format!(", marking above {} packets", self.mark)
                }
            ),
        );
        let (x0, w) = (44.0, 346.0);
        let n = q.windows.len().max(2);
        let x_of = |i: usize| x0 + w * i as f64 / (n - 1) as f64;
        // The window.
        let (wy, wh) = (32.0, 110.0);
        let wtop = q.windows.iter().copied().fold(PIPE + BUFFER, f64::max) * 1.05;
        svg.line((x0, wy + wh), (x0 + w, wy + wh), "lf-rule");
        svg.text(
            (x0 - 4.0, wy + 8.0),
            "lf-end lf-tiny lf-muted",
            &whole(wtop),
        );
        svg.text((x0 - 4.0, wy + wh), "lf-end lf-tiny lf-muted", "0");
        let pipe_y = wy + wh - wh * PIPE / wtop;
        svg.line((x0, pipe_y), (x0 + w, pipe_y), "lf-rule lf-dash");
        svg.text(
            (x0 + w, pipe_y - 3.0),
            "lf-end lf-tiny lf-muted",
            "path: 100",
        );
        let pts: Vec<(f64, f64)> = q
            .windows
            .iter()
            .enumerate()
            .map(|(i, &v)| (x_of(i), wy + wh - wh * v / wtop))
            .collect();
        svg.path(&polyline(&pts), "lf-none lf-accent-line");
        svg.text((x0 + 4.0, wy + 10.0), "lf-tiny lf-accent", "window");
        // The queue.
        let (qy, qh) = (160.0, 90.0);
        svg.line((x0, qy + qh), (x0 + w, qy + qh), "lf-rule");
        svg.text((x0 - 4.0, qy + 8.0), "lf-end lf-tiny lf-muted", "200");
        svg.text((x0 - 4.0, qy + qh), "lf-end lf-tiny lf-muted", "0");
        if self.algo > 0 {
            let ky = qy + qh - qh * f64::from(self.mark) / BUFFER;
            svg.line((x0, ky), (x0 + w, ky), "lf-rule lf-dash");
            svg.text((x0 + w, ky - 3.0), "lf-end lf-tiny lf-muted", "K");
        }
        let pts: Vec<(f64, f64)> = q
            .queues
            .iter()
            .enumerate()
            .map(|(i, &v)| (x_of(i), qy + qh - qh * v / BUFFER))
            .collect();
        svg.path(&polyline(&pts), "lf-none lf-line");
        svg.text((x0 + 4.0, qy + 10.0), "lf-tiny", "queue, packets");
        svg.text(
            (8.0, 272.0),
            "lf-small",
            &format!(
                "queue {} to {} packets \u{00b7} link busy {}% \u{00b7} {}",
                whole(q.min_q),
                whole(q.max_q),
                tidy(q.busy * 100.0, 1),
                counted(q.drops as usize, "drop", "drops")
            ),
        );
        svg.text(
            (8.0, 288.0),
            "lf-tiny lf-muted",
            "the last 100 of 3 000 round trips; figures over the last 1 000",
        );
    }
}

impl Figure for Cwnd {
    fn size(&self) -> (u32, u32) {
        match self.mode {
            Mode::Loss => (400, 280),
            Mode::Queue => (400, 296),
        }
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        match self.mode {
            Mode::Loss => self.draw_loss(&mut svg),
            Mode::Queue => self.draw_queue(&mut svg),
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        match self.mode {
            Mode::Loss => vec![
                slider(
                    "loss",
                    "Loss rate",
                    (0.0, f64::from(LOSS_STEPS - 1), 1.0),
                    f64::from(self.loss),
                    format!("1 in {}", every_label(self.loss)),
                ),
                pick("rtt", "RTT", &["10 ms", "100 ms"], self.rtt),
            ],
            Mode::Queue => vec![
                pick("algo", "Algorithm", &ALGOS, self.algo),
                slider(
                    "mark",
                    "Marking threshold K",
                    (1.0, 100.0, 1.0),
                    f64::from(self.mark),
                    format!("{} packets", self.mark),
                ),
            ],
        }
    }

    fn act(&mut self, action: &Action) {
        let before = (self.loss, self.rtt, self.algo, self.mark);
        if let Some(v) = action.set("loss") {
            self.loss = stop(v, 0, LOSS_STEPS - 1);
        }
        if let Some(i) = action.picked("rtt") {
            self.rtt = i.min(1);
        }
        if let Some(i) = action.picked("algo") {
            self.algo = i.min(2);
        }
        if let Some(v) = action.set("mark") {
            self.mark = stop(v, 1, 100);
        }
        if before != (self.loss, self.rtt, self.algo, self.mark) {
            self.run();
        }
    }

    fn readout(&self) -> String {
        match self.mode {
            Mode::Loss => format!(
                "With 1 loss in {} packets and an RTT of {} ms, Reno averages {} segments (the Mathis model says {}) and CUBIC {}: {} times as many.",
                every_label(self.loss),
                tidy(RTTS[self.rtt] * 1e3, 0),
                whole(self.reno.avg),
                whole((1.5 / loss_rate(self.loss)).sqrt()),
                whole(self.cubic.avg),
                tidy(self.cubic.avg / self.reno.avg, 2)
            ),
            Mode::Queue => {
                let q = &self.queued;
                format!(
                    "{}{}: the queue stays between {} and {} packets, the link is busy {}% of the time, and {} dropped.",
                    ALGOS[self.algo],
                    if self.algo == 0 {
                        String::new()
                    } else {
                        format!(" marking above {} packets", self.mark)
                    },
                    whole(q.min_q),
                    whole(q.max_q),
                    tidy(q.busy * 100.0, 1),
                    counted(q.drops as usize, "packet is", "packets are")
                )
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "rtt" => is(want, (RTTS[self.rtt] * 1e3).round()),
            "loss" => is(want, f64::from(self.loss)),
            "twice" => self.mode == Mode::Loss && flag(want, self.twice),
            "algo" => self.mode == Mode::Queue && is(want, self.algo as f64),
            "shallow" => self.mode == Mode::Queue && flag(want, shallow(&self.queued, SHALLOW)),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert!((bdp_bytes(1e9, 0.0005) - 62_500.0).abs() < 1e-6);
        assert!((bdp_bytes(200e9, 10e-6) - 250_000.0).abs() < 1e-6);
        assert!((bdp_bytes(10e9, 0.030) - 37_500_000.0).abs() < 1e-3);
        assert_eq!(shift_for(62_500.0), 0);
        assert_eq!(shift_for(250_000.0), 2);
        assert_eq!(shift_for(37_500_000.0), 10);
        assert_eq!(linux_shift(RMEM_MAX), 10);
        assert_eq!(linux_shift(1 << 40), 14);
        let (srtt, rttvar, raw) = rfc6298(&[100.0, 120.0]);
        assert!((srtt - 102.5).abs() < 1e-9);
        assert!((rttvar - 42.5).abs() < 1e-9);
        assert!((raw - 272.5).abs() < 1e-9);
        assert_eq!(fast_retransmit(40.0), (20.0, 23.0));
        assert!((cubic_k(100.0) - 75f64.cbrt()).abs() < 1e-12);
        assert_eq!(tidy(cubic_k(100.0), 2), "4.22");
        let m = mathis_bps(M_MSS, M_RTT, M_LOSS);
        assert_eq!(tidy(m / 1e6, 1), "47.3");
        assert!((ring_bytes() - 4.875e9).abs() < 1.0);
        assert_eq!(tidy(ring_bytes() * 8.0 / 200e9, 3), "0.195");
        assert_eq!(tidy(65_535.0 * 8.0 / 0.030 / 1e6, 1), "17.5");
        // The loopback MSS: the largest IPv4 length less the headers.
        assert_eq!(65_535 - 20 - 20 - 12, 65_483);
        assert_eq!(5_378_670_592u64 + 1, 5_378_670_593);
        assert_eq!(5_378_670_592u64 + 53, 5_378_670_645);
    }

    #[test]
    fn the_bdp_goal_is_the_smallest_buffer() {
        let mut f = Bdp::new(&fig("tcp-bdp").set("path", 1).set("kb", 64));
        assert!(!f.reached("path=1&smallest=1"));
        let sizes = buffers();
        let at = sizes
            .iter()
            .position(|&b| (b - 250_000.0).abs() < 1e-6)
            .unwrap();
        f.act(&set("buffer", at as f64 - 1.0));
        assert!(!f.now().full);
        f.act(&set("buffer", at as f64));
        assert!(f.reached("path=1&smallest=1&shift=2"));
        assert_eq!(f.now().field, 62_500);
        assert!(f.readout().contains("200 Gb/s of 200 Gb/s"));
        f.act(&press("scaling"));
        assert!(!f.reached("full=1"));
        assert_eq!(f.now().window, 65_535.0);
        assert!(f.draw().contains("window scaling off"));
        // The laptops fit unscaled at 64 kB.
        let mut f = Bdp::new(&fig("tcp-bdp").set("kb", 50));
        f.act(&set("buffer", (at - 6) as f64));
        assert!((f.bytes() - 64_000.0).abs() < 1e-6);
        assert!(f.reached("path=0&smallest=1&shift=0"));
        // The long path needs 40 MB, above Linux's 32 MiB here.
        let mut f = Bdp::new(&fig("tcp-bdp").set("path", 2).set("kb", 40_000));
        assert!(f.reached("smallest=1&shift=10"));
        assert!(f.bytes() > RMEM_MAX as f64);
        f.act(&Action::Pick("path".into(), 0));
        assert!(f.draw().contains("the window is more than the pipe"));
    }

    #[test]
    fn the_timer_follows_rfc_6298_and_karn() {
        let mut f = Rto::new(&fig("tcp-rto").set("trace", "none"));
        assert_eq!(f.rto, 1000.0);
        f.add(100.0, false);
        f.add(120.0, false);
        let (srtt, rttvar) = f.est.unwrap();
        assert!((srtt - 102.5).abs() < 1e-9 && (rttvar - 42.5).abs() < 1e-9);
        assert_eq!(f.rto, 1000.0);
        f.act(&Action::Pick("floor".into(), 1));
        assert!((f.rto - 302.5).abs() < 1e-9);
        // Karn: a resent segment's sample changes nothing.
        f.act(&set("rtt", 40.0));
        f.act(&press("resent"));
        assert!((f.est.unwrap().0 - 102.5).abs() < 1e-9);
        assert!(f.reached("refused=1"));
        assert!(f.draw().contains("Karn"));
    }

    #[test]
    fn a_late_ack_fires_the_timer_under_linux() {
        let mut f = Rto::new(&fig("tcp-rto").set("floor", "linux"));
        assert!(!f.reached("floor=linux&spurious=1"));
        let (srtt, _) = f.est.unwrap();
        assert!((srtt - 20.0).abs() < 1e-9);
        assert!((f.rto - 220.0).abs() < 1e-9);
        f.act(&set("rtt", 220.0));
        f.act(&press("add"));
        assert!(!f.reached("spurious=1"));
        f.act(&set("rtt", 250.0));
        f.act(&press("add"));
        assert!(f.reached("floor=linux&spurious=1"));
        assert!(f.rto > 400.0);
        assert!(f.readout().contains("1 spurious timeout"));
        // RFC 6298 needs more than a second.
        let mut f = Rto::new(&fig("tcp-rto"));
        assert_eq!(f.rto, 1000.0);
        f.act(&set("rtt", 990.0));
        f.act(&press("add"));
        assert!(!f.reached("spurious=1"));
        f.act(&set("rtt", 1500.0));
        f.act(&press("add"));
        assert!(f.reached("floor=rfc&spurious=1"));
    }

    fn send(f: &mut Loss) {
        f.act(&press("send"));
    }

    #[test]
    fn three_duplicates_make_a_fast_retransmit() {
        let mut f = Loss::new(&fig("tcp-loss"));
        assert!(!f.reached("fastrtx=1"));
        assert_eq!(f.flight().len(), 4);
        send(&mut f);
        assert_eq!(f.una, 5);
        assert_eq!(f.cwnd, 8.0);
        assert_eq!(f.flight(), (5..=12).map(|s| (s, false)).collect::<Vec<_>>());
        f.act(&hit("seg:1")); // segment 6 lost
        send(&mut f);
        assert!(f.reached("fastrtx=1"));
        assert_eq!(f.una, 6);
        assert_eq!(f.ssthresh, 3.5);
        let dups = f.last.acks.iter().filter(|a| a.dup).count();
        assert_eq!(dups, 6);
        assert_eq!(f.flight()[0], (6, true));
        assert!(f.draw().contains("fast retransmit of segment 6"));
        send(&mut f);
        assert!(f.una > 12);
        while !f.done() {
            send(&mut f);
        }
        assert!(f.reached("fastrtx=1&timeout=0&done=1"));
    }

    #[test]
    fn a_tail_loss_waits_for_the_timer() {
        let mut f = Loss::new(&fig("tcp-loss"));
        send(&mut f);
        send(&mut f);
        let flight = f.flight();
        assert_eq!(flight.last(), Some(&(24, false)));
        let last = flight.len() - 1;
        f.act(&hit(&format!("seg:{last}")));
        send(&mut f);
        assert!(f.stuck());
        assert!(!f.reached("timeout=1"));
        assert_eq!(f.flight(), vec![(24, true)]);
        assert!(f.readout().contains("resends segment 24"));
        send(&mut f);
        assert!(f.reached("timeout=1&fastrtx=0&done=1"));
        assert_eq!(f.ms, 3 * RTT_MS + RTO_MS);
        // A lost last ACK: the resend was not needed.
        let mut f = Loss::new(&fig("tcp-loss"));
        send(&mut f);
        send(&mut f);
        let last = f.flight().len() - 1;
        f.act(&hit(&format!("seg:{last}")));
        f.act(&hit(&format!("seg:{last}")));
        send(&mut f);
        send(&mut f);
        assert!(f.reached("timeout=1&fastrtx=0&spurious=1&done=1"));
    }

    #[test]
    fn sack_repairs_two_holes_in_one_round() {
        let play = |sack: bool| {
            let mut f = Loss::new(&fig("tcp-loss").set("sack", u8::from(sack)));
            send(&mut f);
            f.act(&hit("seg:1")); // 6
            f.act(&hit("seg:4")); // 9
            send(&mut f);
            assert!(f.reached("fastrtx=1"));
            let resent: Vec<u32> = f
                .flight()
                .iter()
                .filter(|(_, r)| *r)
                .map(|(s, _)| *s)
                .collect();
            // Rounds until the whole second flight (to segment 12) is
            // acknowledged.
            while f.una <= 12 && f.rounds < 20 {
                send(&mut f);
            }
            let repaired = f.rounds;
            while !f.done() && f.rounds < 30 {
                send(&mut f);
            }
            assert!(f.done());
            (resent, f.timeouts, repaired)
        };
        let (resent, timeouts, with) = play(true);
        assert_eq!(resent, vec![6, 9]);
        assert_eq!(timeouts, 0);
        let (resent, timeouts, without) = play(false);
        assert_eq!(resent, vec![6]);
        assert_eq!(timeouts, 0);
        assert!(without > with, "{without} {with}");
        let mut f = Loss::new(&fig("tcp-loss").set("sack", 1));
        send(&mut f);
        f.act(&hit("seg:1"));
        send(&mut f);
        assert!(
            f.draw()
                .contains("Last SACK blocks: 6\u{202f}000\u{2013}12\u{202f}000")
        );
        f.act(&press("sack"));
        assert!(!f.sack && f.rounds == 0);
    }

    #[test]
    fn cubic_matches_its_rfc_and_reno_matches_mathis() {
        for i in [4, 8, 12, 16] {
            let p = loss_rate(i);
            let reno = loss_run(false, p, 0.1).avg;
            let mathis = (1.5 / p).sqrt();
            assert!((reno / mathis - 1.0).abs() < 0.07, "{i}: {reno} {mathis}");
            let cubic = loss_run(true, p, 0.1).avg;
            let rfc = (1.054 * (0.1 / p).powf(0.75)).max(1.2 / p.sqrt());
            assert!((cubic / rfc - 1.0).abs() < 0.08, "{i}: {cubic} {rfc}");
        }
        // At 10 ms CUBIC stays Reno-friendly.
        assert!(Cwnd::ratio(8, 0) < 1.3);
    }

    #[test]
    fn the_twice_goal() {
        let i = Cwnd::twice_index(1);
        assert_eq!(i, 10);
        assert_eq!(every_label(i), "31\u{202f}623");
        assert!(Cwnd::ratio(i - 1, 1) < 2.0);
        let mut f = Cwnd::new(&fig("tcp-cwnd").set("loss", 4));
        assert!(!f.reached("rtt=100&twice=1"));
        f.act(&set("loss", f64::from(i)));
        assert!(f.reached("rtt=100&twice=1"));
        f.act(&set("loss", f64::from(i + 1)));
        assert!(!f.reached("twice=1"));
        f.act(&Action::Pick("rtt".into(), 0));
        assert!(!f.reached("twice=1"));
        assert!(f.draw().contains("CUBIC avg"));
    }

    #[test]
    fn dctcp_keeps_the_queue_short() {
        let (lo, hi) = Cwnd::dctcp_band(SHALLOW);
        assert!(lo >= 2 && lo < hi && hi <= 20, "{lo} {hi}");
        for k in lo..=hi {
            assert!(shallow(&queue_run(2, f64::from(k)), SHALLOW));
        }
        let drop_tail = queue_run(0, 20.0);
        assert!(drop_tail.max_q >= 199.0 && drop_tail.drops > 0);
        let ecn = queue_run(1, 20.0);
        assert!(ecn.busy < 0.95 && ecn.drops == 0);
        let d = queue_run(2, f64::from(lo));
        assert!(d.alpha > 0.05 && d.alpha < 0.2);
        let mut f = Cwnd::new(
            &fig("tcp-cwnd")
                .set("mode", "queue")
                .set("algo", 0)
                .set("mark", 60),
        );
        assert!(!f.reached("algo=2&shallow=1"));
        f.act(&Action::Pick("algo".into(), 2));
        assert!(!f.reached("algo=2&shallow=1"));
        f.act(&set("mark", f64::from(lo)));
        assert!(f.reached("algo=2&shallow=1"), "{}", f.readout());
        assert!(f.readout().contains("0 packets are dropped"));
        assert!(f.draw().contains("path: 100"));
    }

    #[test]
    fn wrapping_keeps_words() {
        assert_eq!(wrap("one two three four", 9), ["one two", "three", "four"]);
    }
}
