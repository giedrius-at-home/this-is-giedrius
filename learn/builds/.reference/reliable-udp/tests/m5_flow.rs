//! Milestone 5: flow control. The receiver advertises the room its
//! application has left; the sender never sends past it; a zero window is
//! probed and reopened (RFC 9293 section 3.8.6.1).

mod common;

use std::time::Duration;

use common::*;
use rudp::link::LinkConfig;
use rudp::sim::{FlowSpec, Reader, Sim};
use rudp::{Config, Receiver, Sender, Time};

fn small_buffer(buffer: usize) -> Config {
    Config {
        recv_buffer: buffer,
        rto_min: Duration::from_secs(1),
        ..with_sack(64)
    }
}

#[test]
fn the_window_is_the_buffer_less_what_the_application_has_not_read() {
    let config = small_buffer(3_000);
    let mut r = Receiver::new(&config);
    assert_eq!(r.window(), 3_000);
    let bytes = data(4_000, 51);
    r.on_datagram(&segment(&config, 0, &bytes[..1_000], false), at_ms(1));
    assert_eq!(r.window(), 2_000);
    r.on_datagram(
        &segment(&config, 1_000, &bytes[1_000..2_000], false),
        at_ms(2),
    );
    let acks = drain(|| r.poll_transmit(at_ms(2)));
    assert_eq!((acks[1].ack, acks[1].window), (Some(2_000), 1_000));
    // A segment that runs past the right edge (3 000) keeps only what fits.
    r.on_datagram(
        &segment(&config, 2_000, &bytes[2_000..3_200], false),
        at_ms(3),
    );
    let acks = drain(|| r.poll_transmit(at_ms(3)));
    assert_eq!((acks[0].ack, acks[0].window), (Some(3_000), 0));
    let mut out = vec![0; 10_000];
    assert_eq!(r.read(&mut out), 3_000);
    assert_eq!(&out[..3_000], &bytes[..3_000]);
    assert_eq!(r.window(), 3_000);
}

#[test]
fn out_of_order_bytes_beyond_the_window_are_not_held() {
    // The window bounds what is held out of order too, or a sender could
    // make the receiver keep more than its buffer. Buffer 3 000, nothing
    // delivered: the right edge is 3 000.
    let config = small_buffer(3_000);
    let mut r = Receiver::new(&config);
    let bytes = data(6_000, 56);
    // Held: 1 000 to 2 000.
    r.on_datagram(
        &segment(&config, 1_000, &bytes[1_000..2_000], false),
        at_ms(1),
    );
    // Straddles the edge: 2 500 to 3 500 is clipped to 2 500 to 3 000.
    r.on_datagram(
        &segment(&config, 2_500, &bytes[2_500..3_500], false),
        at_ms(2),
    );
    // Wholly beyond it: not held at all.
    r.on_datagram(
        &segment(&config, 4_000, &bytes[4_000..5_000], false),
        at_ms(3),
    );
    let held: Vec<(u32, u32)> = r.held_blocks().iter().map(|b| (b.left, b.right)).collect();
    assert_eq!(
        held,
        [(1_000, 2_000), (2_500, 3_000)],
        "only what lies inside the window is held"
    );
    let acks = drain(|| r.poll_transmit(at_ms(3)));
    let last = acks.last().unwrap();
    assert_eq!(last.ack, Some(0));
    assert!(
        blocks(last).iter().all(|&(_, right)| right <= 3_000),
        "no SACK block reaches past the window: {:?}",
        blocks(last)
    );
    // The holes filled, exactly the window's 3 000 bytes are delivered.
    r.on_datagram(&segment(&config, 0, &bytes[..1_000], false), at_ms(4));
    r.on_datagram(
        &segment(&config, 2_000, &bytes[2_000..2_500], false),
        at_ms(5),
    );
    assert_eq!(r.readable(), 3_000);
    assert!(r.held_blocks().is_empty());
}

#[test]
fn zero_window_acks_are_not_duplicates() {
    // An ACK of a zero window answers a probe, or a segment that met a
    // full buffer: it says nothing about a loss. Three identical
    // zero-window ACKs must not start a fast retransmit.
    let config = Config {
        algorithm: rudp::Algorithm::Reno,
        ..small_buffer(60_000)
    };
    let mut s = Sender::new(&config);
    s.write(&data(20_000, 57));
    assert_eq!(drain(|| s.poll_transmit(at_ms(0))).len(), 3, "IW 3 × 1 200");
    let closed = ack(&config, 1_200, 0, &[]);
    for t in 40..44 {
        s.on_datagram(&closed, at_ms(t));
    }
    assert_eq!(
        s.stats().fast_retransmits,
        0,
        "zero-window ACKs were counted as duplicates"
    );
    assert!(!s.in_recovery());
    assert!(
        drain(|| s.poll_transmit(at_ms(44))).is_empty(),
        "the window is closed"
    );
}

#[test]
fn a_segment_into_a_zero_window_is_dropped_but_answered() {
    // RFC 9293 section 3.8.6.1: "When the receiving TCP peer has a zero
    // window and a segment arrives, it must still send an acknowledgment
    // showing its next expected sequence number and current window
    // (zero)."
    let config = small_buffer(2_000);
    let mut r = Receiver::new(&config);
    let bytes = data(3_000, 52);
    r.on_datagram(&segment(&config, 0, &bytes[..2_000], false), at_ms(1));
    drain(|| r.poll_transmit(at_ms(1)));
    r.on_datagram(
        &segment(&config, 2_000, &bytes[2_000..2_001], false),
        at_ms(2),
    );
    let acks = drain(|| r.poll_transmit(at_ms(2)));
    assert_eq!(acks.len(), 1);
    assert_eq!((acks[0].ack, acks[0].window), (Some(2_000), 0));
    assert_eq!(r.readable(), 2_000, "the probe's byte was not taken");
}

#[test]
fn reading_sends_a_window_update_once_the_window_has_grown_enough() {
    // The update goes when the window has grown by at least the smaller of
    // half the buffer and one MSS since it was last advertised: here
    // min(2 400 / 2, 1 200) = 1 200 bytes.
    let config = Config {
        mss: 1_200,
        ..small_buffer(2_400)
    };
    let mut r = Receiver::new(&config);
    let bytes = data(2_400, 53);
    r.on_datagram(&segment(&config, 0, &bytes[..1_200], false), at_ms(1));
    r.on_datagram(&segment(&config, 1_200, &bytes[1_200..], false), at_ms(1));
    drain(|| r.poll_transmit(at_ms(1)));
    let mut out = vec![0; 1_199];
    assert_eq!(r.read(&mut out), 1_199);
    assert!(
        drain(|| r.poll_transmit(at_ms(2))).is_empty(),
        "1 199 bytes more is not enough"
    );
    assert_eq!(r.read(&mut out[..1]), 1);
    let update = drain(|| r.poll_transmit(at_ms(3)));
    assert_eq!(update.len(), 1, "1 200 bytes more is");
    assert_eq!((update[0].ack, update[0].window), (Some(2_400), 1_200));
    assert_eq!(r.stats().window_updates, 1);
}

#[test]
fn the_sender_never_passes_the_window_it_was_given() {
    let config = Config {
        recv_buffer: 1 << 20,
        ..with_sack(16)
    };
    let mut s = Sender::new(&config);
    s.write(&data(20 * MSS, 54));
    let first = drain(|| s.poll_transmit(Time::ZERO));
    assert_eq!(first.len(), 16, "the congestion window allows 16");
    // The receiver says it has room for 2 500 bytes past 2 400.
    s.on_datagram(&ack(&config, 2_400, 2_500, &[]), at_ms(50));
    assert!(
        drain(|| s.poll_transmit(at_ms(50))).is_empty(),
        "19 200 bytes are out, past the right edge of 4 900"
    );
    // The edge moves to 19 200 + 2 400: two full segments fit.
    s.on_datagram(&ack(&config, 19_200, 2_400, &[]), at_ms(60));
    let out = drain(|| s.poll_transmit(at_ms(60)));
    let seqs: Vec<(u32, usize)> = out.iter().map(|p| (p.seq, p.payload.len())).collect();
    assert_eq!(seqs, [(19_200, 1_200), (20_400, 1_200)]);
}

#[test]
fn the_sender_waits_rather_than_send_a_silly_small_segment() {
    // RFC 9293 section 3.8.6.2.1: send when a full segment fits, or all
    // the data left fits, or at least half the largest window offered.
    // Here 3 000 bytes are offered: two full segments, then 600 bytes of
    // room, less than an MSS and less than 1 500, with more data waiting.
    let config = Config {
        recv_buffer: 3_000,
        ..small_buffer(3_000)
    };
    let mut s = Sender::new(&config);
    s.write(&data(10 * MSS, 55));
    let out = drain(|| s.poll_transmit(Time::ZERO));
    let lens: Vec<usize> = out.iter().map(|p| p.payload.len()).collect();
    assert_eq!(lens, [1_200, 1_200], "no 600-byte segment");
    // When only 500 bytes are left to send, they go into 600 bytes of room.
    let mut s = Sender::new(&config);
    s.write(&data(2 * MSS + 500, 55));
    let out = drain(|| s.poll_transmit(Time::ZERO));
    let lens: Vec<usize> = out.iter().map(|p| p.payload.len()).collect();
    assert_eq!(lens, [1_200, 1_200, 500]);
}

#[test]
fn the_silly_window_rule_is_on_the_largest_window_offered() {
    // RFC 9293 section 3.8.6.2.1 sends a short segment when it is at
    // least "Fs * Max(SND.WND)", half the largest window the receiver has
    // offered, not half the window now. 32 768 bytes offered: 27 full
    // segments (32 400 bytes) go. Then an ACK of them all offers 1 000
    // bytes, with 7 600 more waiting: 1 000 is less than an MSS, less
    // than what is waiting, and less than 16 384, so nothing goes.
    let config = small_buffer(32_768);
    let mut s = Sender::new(&config);
    s.write(&data(40_000, 56));
    let out = drain(|| s.poll_transmit(Time::ZERO));
    assert_eq!(out.len(), 27);
    s.on_datagram(&ack(&config, 32_400, 1_000, &[]), at_ms(40));
    let lens: Vec<usize> = drain(|| s.poll_transmit(at_ms(40)))
        .iter()
        .map(|p| p.payload.len())
        .collect();
    assert!(
        lens.is_empty(),
        "sent {lens:?} into a window of 1 000 bytes, under half the largest offered"
    );
}

#[test]
fn a_zero_window_is_probed_after_an_rto_and_then_ever_more_slowly() {
    // RFC 9293 section 3.8.6.1: the first probe "when a zero window has
    // existed for the retransmission timeout period", and the interval
    // growing exponentially.
    let config = small_buffer(4 * MSS);
    let mut s = Sender::new(&config);
    s.write(&data(10 * MSS, 56));
    assert_eq!(drain(|| s.poll_transmit(Time::ZERO)).len(), 4);
    // All four acknowledged at 100 ms, with a window of zero. The sample of
    // 100 ms gives an RTO of max(1 s, 100 + 4 × 50 ms) = 1 s.
    s.on_datagram(&ack(&config, 4_800, 0, &[]), at_ms(100));
    assert!(drain(|| s.poll_transmit(at_ms(100))).is_empty());
    assert_eq!(
        s.poll_timeout(),
        Some(at_ms(1_100)),
        "the persist timer: one RTO"
    );
    s.on_timeout(at_ms(1_100));
    let probe = drain(|| s.poll_transmit(at_ms(1_100)));
    assert_eq!(probe.len(), 1);
    assert_eq!(
        (probe[0].seq, probe[0].payload.len()),
        (4_800, 1),
        "one byte past the window"
    );
    // Refused, with the window still zero; the next probe after 2 s.
    s.on_datagram(&ack(&config, 4_800, 0, &[]), at_ms(1_200));
    assert_eq!(s.poll_timeout(), Some(at_ms(3_100)));
    s.on_timeout(at_ms(3_100));
    let probe = drain(|| s.poll_transmit(at_ms(3_100)));
    assert_eq!((probe[0].seq, probe[0].payload.len()), (4_800, 1));
    assert_eq!(s.poll_timeout(), Some(at_ms(7_100)), "then after 4 s");
    // Probing is not loss: no timeout counted, the window not cut.
    assert_eq!(s.stats().timeouts, 0);
    // The window opens: the probe's byte goes again at once, then the rest.
    s.on_datagram(&ack(&config, 4_800, 4_800, &[]), at_ms(4_000));
    let out = drain(|| s.poll_transmit(at_ms(4_000)));
    assert_eq!((out[0].seq, out[0].payload.len()), (4_800, 1));
    assert!(out.len() > 1, "new data follows");
}

/// A reader that reads nothing for the first 5 s: the buffer of 60 000
/// bytes (50 segments) fills in the first round trip and the window closes.
fn stalled(drop_update: Option<u64>) -> rudp::FlowReport {
    let config = small_buffer(60_000);
    let reverse = LinkConfig {
        drop: drop_update.into_iter().collect(),
        ..clean(20)
    };
    let mut sim: Sim = Sim::new(clean(20), reverse);
    sim.add_flow(FlowSpec {
        reader: Reader::StallUntil(at_ms(5_000)),
        ..FlowSpec::new(config, data(200_000, 57))
    });
    let report = sim.run(Time::from_secs(60)).flows.remove(0);
    assert!(
        report.finished_at.is_some(),
        "the stalled transfer never finished"
    );
    assert_eq!(report.received, data(200_000, 57));
    report
}

#[test]
fn a_stalled_reader_closes_the_window_and_probes_reopen_it() {
    let report = stalled(None);
    // The window closes at 40 ms. With an RTO of 1 s (the least) the
    // first probe goes at 1.04 s and, the RTO doubled, the second at
    // 3.04 s; the next would be at 7.04 s, but at 5 s the reader reads and
    // the window update reopens the window.
    assert_eq!(
        report.probes, 2,
        "{} probes in a stall of 5 s",
        report.probes
    );
    assert_eq!(report.window_violations, 0, "bytes sent past the window");
    let done = report.finished_at.unwrap();
    assert!(
        done < at_ms(5_500),
        "finished at {done}, long after the stall"
    );
}

#[test]
fn when_the_window_update_is_lost_the_next_probe_reopens_the_window() {
    let first = stalled(None);
    // The window update is the first ACK sent at 5 s.
    let update = first
        .ack_sends
        .iter()
        .position(|&t| t >= at_ms(5_000))
        .expect("an ACK after the stall") as u64;
    let report = stalled(Some(update));
    // Without it, the sender learns of the open window from the answer to
    // its third probe, at 7.04 s.
    assert_eq!(report.probes, 3);
    assert_eq!(report.window_violations, 0);
    let done = report.finished_at.unwrap();
    assert!(
        done > at_ms(7_000) && done < at_ms(7_600),
        "finished at {done}"
    );
}

#[test]
fn a_slow_reader_sets_the_pace_and_the_window_is_never_passed() {
    // 4 000 bytes every 10 ms is 400 000 bytes a second: 400 000 bytes
    // take a second at least. The 32 KiB buffer would allow 32 768 bytes
    // per 40 ms round trip, twice that, so the reader sets the pace.
    let config = small_buffer(32 * 1024);
    let mut sim: Sim = Sim::new(clean(20), clean(20));
    sim.add_flow(FlowSpec {
        reader: Reader::Paced {
            every: ms(10),
            bytes: 4_000,
        },
        ..FlowSpec::new(config, data(400_000, 58))
    });
    let report = sim.run(Time::from_secs(60)).flows.remove(0);
    assert_eq!(report.received, data(400_000, 58));
    assert_eq!(report.window_violations, 0);
    assert!(report.max_in_flight <= 32 * 1024);
    let done = report.finished_at.unwrap();
    assert!(
        done >= at_ms(1_000) && done < at_ms(1_300),
        "finished at {done}: the reader should set the pace"
    );
}
