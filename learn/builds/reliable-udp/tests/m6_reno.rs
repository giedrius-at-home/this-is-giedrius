//! Milestone 6: congestion control by RFC 5681: slow start, congestion
//! avoidance, fast retransmit and fast recovery, and the window after a
//! timeout. Then two flows sharing a link.

mod common;

use common::*;
use rudp::link::LinkConfig;
use rudp::sim::{FlowSpec, Sim};
use rudp::{Algorithm, Config, CongestionControl, Reno, Sender, Time, initial_window};

#[test]
fn the_initial_window_follows_equation_1() {
    // RFC 5681 section 3.1, equation 1:
    //   SMSS > 2190 bytes:                 IW = 2 × SMSS
    //   1095 < SMSS <= 2190 bytes:         IW = 3 × SMSS
    //   SMSS <= 1095 bytes:                IW = 4 × SMSS
    assert_eq!(initial_window(1_000), 4_000);
    assert_eq!(initial_window(1_095), 4_380);
    assert_eq!(initial_window(1_096), 3_288);
    assert_eq!(initial_window(1_460), 4_380);
    assert_eq!(initial_window(2_190), 6_570);
    assert_eq!(initial_window(2_191), 4_382);
    assert_eq!(initial_window(9_000), 18_000);
    assert_eq!(Reno::new(1_200).cwnd(), 3_600);
    assert_eq!(
        Reno::new(1_000).ssthresh(),
        usize::MAX,
        "ssthresh starts arbitrarily high"
    );
}

#[test]
fn slow_start_adds_at_most_one_smss_for_each_ack() {
    // Equation 2: cwnd += min(N, SMSS), N the bytes newly acknowledged.
    let mut r = Reno::new(1_000);
    r.on_ack(1_000, Time::ZERO, None);
    assert_eq!(r.cwnd(), 5_000);
    r.on_ack(300, Time::ZERO, None);
    assert_eq!(r.cwnd(), 5_300);
    r.on_ack(3_000, Time::ZERO, None);
    assert_eq!(
        r.cwnd(),
        6_300,
        "an ACK of three segments still adds one SMSS"
    );
}

#[test]
fn fast_retransmit_halves_the_flight_and_inflates_by_three() {
    // Equation 4: ssthresh = max(FlightSize / 2, 2 × SMSS); then (section
    // 3.2 step 3) cwnd = ssthresh + 3 × SMSS. Lesson 2's numbers: a flight
    // of 40 segments gives ssthresh 20 and cwnd 23.
    let mut r = Reno::new(1_000);
    r.on_fast_retransmit(40_000, Time::ZERO);
    assert_eq!((r.ssthresh(), r.cwnd()), (20_000, 23_000));
    // Step 4: each further duplicate ACK adds one SMSS.
    r.on_dup_ack();
    r.on_dup_ack();
    assert_eq!(r.cwnd(), 25_000);
    // Step 6: the ACK of new data sets cwnd to ssthresh.
    r.on_recovery_end(Time::ZERO);
    assert_eq!(r.cwnd(), 20_000);
    // RFC 5681 lets cwnd = ssthresh be slow start or congestion
    // avoidance; for Reno this build takes congestion avoidance (the next
    // test). The floor of equation 4: half of 3 000 is under 2 × SMSS.
    let mut r = Reno::new(1_000);
    r.on_fast_retransmit(3_000, Time::ZERO);
    assert_eq!((r.ssthresh(), r.cwnd()), (2_000, 5_000));
}

#[test]
fn a_partial_ack_deflates_the_window_by_what_it_acknowledged() {
    // RFC 6582 section 3.2 step 3: "Deflate the congestion window by the
    // amount of new data acknowledged by the Cumulative Acknowledgment
    // field. If the partial ACK acknowledges at least one SMSS of new
    // data, then add back SMSS bytes to the congestion window."
    let mut r = Reno::new(1_000);
    r.on_fast_retransmit(10_000, Time::ZERO);
    assert_eq!((r.ssthresh(), r.cwnd()), (5_000, 8_000));
    r.on_dup_ack();
    r.on_dup_ack();
    assert_eq!(r.cwnd(), 10_000);
    r.on_partial_ack(3_000);
    assert_eq!(r.cwnd(), 8_000, "10 000 − 3 000 + 1 000");
    r.on_partial_ack(500);
    assert_eq!(r.cwnd(), 7_500, "less than one SMSS: nothing added back");
    assert_eq!(r.ssthresh(), 5_000, "a partial ACK leaves ssthresh alone");
    r.on_recovery_end(Time::ZERO);
    assert_eq!(r.cwnd(), 5_000);
}

#[test]
fn congestion_avoidance_adds_smss_squared_over_cwnd() {
    // Equation 3: cwnd += SMSS × SMSS / cwnd, at least 1 byte ("if the
    // above formula yields 0, the result SHOULD be rounded up to 1 byte"),
    // once cwnd >= ssthresh. Integer division, as the RFC's integer
    // arithmetic does.
    let mut r = Reno::new(1_000);
    r.on_fast_retransmit(20_000, Time::ZERO);
    r.on_recovery_end(Time::ZERO);
    assert_eq!((r.cwnd(), r.ssthresh()), (10_000, 10_000));
    r.on_ack(1_000, Time::ZERO, None);
    assert_eq!(r.cwnd(), 10_100, "1 000 × 1 000 / 10 000 = 100");
    r.on_ack(1_000, Time::ZERO, None);
    assert_eq!(r.cwnd(), 10_199, "1 000 000 / 10 100 = 99");
    // A window of more than SMSS² bytes still grows by a byte.
    let mut r = Reno::new(100);
    r.on_fast_retransmit(30_000, Time::ZERO);
    r.on_recovery_end(Time::ZERO);
    assert_eq!(r.cwnd(), 15_000);
    r.on_ack(100, Time::ZERO, None);
    assert_eq!(r.cwnd(), 15_001, "100 × 100 / 15 000 is 0, rounded up to 1");
}

#[test]
fn a_timeout_leaves_one_segment_and_a_repeated_one_keeps_ssthresh() {
    // Section 3.1: on a timeout of a segment not yet resent by the timer,
    // ssthresh by equation 4; and "cwnd MUST be set to no more than the
    // loss window, LW, which equals 1 full-sized segment". When the same
    // segment times out again, ssthresh is left alone (equation 4 applies
    // "when a TCP sender detects segment loss using the retransmission
    // timer and the given segment has not yet been resent by way of the
    // retransmission timer").
    let mut r = Reno::new(1_000);
    r.on_timeout(20_000, false, Time::ZERO);
    assert_eq!((r.cwnd(), r.ssthresh()), (1_000, 10_000));
    r.on_timeout(1_000, true, Time::ZERO);
    assert_eq!((r.cwnd(), r.ssthresh()), (1_000, 10_000), "ssthresh held");
    r.on_timeout(1_000, false, Time::ZERO);
    assert_eq!(r.ssthresh(), 2_000, "a new loss: max(500, 2 × SMSS)");
}

fn reno(mss: usize) -> Config {
    Config {
        mss,
        sack: false,
        algorithm: Algorithm::Reno,
        rto_min: ms(200),
        ..Config::default()
    }
}

#[test]
fn slow_start_doubles_the_window_each_round_trip() {
    // IW = 4 segments of 1 000 bytes; every ACK of a full segment adds one,
    // so each round trip of 40 ms sends twice the last: 4, 8, 16, 32.
    let config = reno(1_000);
    let report = deliver(&config, &data(60_000, 61), clean(20), clean(20));
    let mut rounds = [0u32; 4];
    for &(t, _, _) in &report.sends {
        let round = (t.as_micros() / 40_000) as usize;
        rounds[round] += 1;
    }
    assert_eq!(rounds, [4, 8, 16, 32]);
}

/// A Reno sender that has sent six segments of 1 000 bytes, the first
/// four and then two more for the ACK of the first: five outstanding,
/// SND.UNA 1 000, the highest sent 6 000.
fn five_out() -> (Config, Sender) {
    let config = reno(1_000);
    let mut s = Sender::new(&config);
    s.write(&data(20_000, 62));
    assert_eq!(drain(|| s.poll_transmit(at_ms(0))).len(), 4);
    s.on_datagram(&ack(&config, 1_000, 60_000, &[]), at_ms(40));
    assert_eq!(s.cwnd(), 5_000);
    assert_eq!(drain(|| s.poll_transmit(at_ms(40))).len(), 2);
    (config, s)
}

#[test]
fn the_third_duplicate_ack_and_not_the_second_starts_fast_retransmit() {
    let (config, mut s) = five_out();
    let dup = ack(&config, 1_000, 60_000, &[]);
    s.on_datagram(&dup, at_ms(41));
    s.on_datagram(&dup, at_ms(42));
    assert!(!s.in_recovery());
    assert!(drain(|| s.poll_transmit(at_ms(42))).is_empty());
    s.on_datagram(&dup, at_ms(43));
    assert!(s.in_recovery());
    // The flight is 5 000 bytes (1 000 to 6 000): ssthresh max(2 500,
    // 2 000) = 2 500, cwnd 2 500 + 3 × 1 000.
    assert_eq!((s.ssthresh(), s.cwnd()), (2_500, 5_500));
    let out = drain(|| s.poll_transmit(at_ms(43)));
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].seq, 1_000, "the segment at SND.UNA, at once");
    // A fourth duplicate inflates the window by one SMSS.
    s.on_datagram(&dup, at_ms(44));
    assert_eq!(s.cwnd(), 6_500);
    // The ACK of new data ends recovery with cwnd = ssthresh.
    s.on_datagram(&ack(&config, 6_000, 60_000, &[]), at_ms(80));
    assert!(!s.in_recovery());
    assert_eq!(s.cwnd(), 2_500);
}

#[test]
fn a_partial_ack_resends_the_next_hole_and_recovery_goes_on() {
    // RFC 6582 (NewReno) section 3.2 step 3. Segments 1 000 and 3 000 are
    // both lost; `recover` is 6 000, the highest sent at the fast
    // retransmit. The ACK of 3 000, after the resent 1 000 arrives, is a
    // partial ACK: the sender stays in fast recovery and resends the
    // segment at 3 000 at once, without waiting for the timer. The ACK of
    // 6 000 is the full ACK that ends recovery.
    let (config, mut s) = five_out();
    let dup = ack(&config, 1_000, 60_000, &[]);
    for t in 41..=44 {
        s.on_datagram(&dup, at_ms(t));
    }
    assert!(s.in_recovery());
    let out = drain(|| s.poll_transmit(at_ms(44)));
    assert_eq!(out[0].seq, 1_000);
    // ssthresh 2 500; cwnd 2 500 + 3 000 + 1 000 for the fourth duplicate.
    assert_eq!((s.ssthresh(), s.cwnd()), (2_500, 6_500));
    s.on_datagram(&ack(&config, 3_000, 60_000, &[]), at_ms(80));
    assert!(
        s.in_recovery(),
        "a partial ACK does not end fast recovery (RFC 6582)"
    );
    assert_eq!(s.cwnd(), 5_500, "6 500 − 2 000 + 1 000");
    let out = drain(|| s.poll_transmit(at_ms(80)));
    assert!(
        !out.is_empty() && out[0].seq == 3_000,
        "a partial ACK resends the segment at SND.UNA at once: sent {:?}",
        out.iter().map(|p| p.seq).collect::<Vec<_>>()
    );
    assert_eq!(s.stats().timeouts, 0);
    assert_eq!(
        s.stats().fast_retransmits,
        1,
        "one fast retransmit for the window"
    );
    // The first partial ACK restarted the timer; a second one does not
    // (step 3: "For the first partial ACK ... also reset the retransmit
    // timer"), so a recovery that gains one segment a round trip cannot
    // hold the timer off for ever. The RTO is 200 ms: two samples of
    // 40 ms give 40 + 4 × 15 = 100 ms, under the floor, and this ACK
    // gives no sample (the newest segment it covers was resent).
    let timer = s.poll_timeout();
    assert_eq!(
        timer,
        Some(at_ms(280)),
        "the first partial ACK restarts the timer (RFC 6582 section 3.2 step 3)"
    );
    s.on_datagram(&ack(&config, 4_000, 60_000, &[]), at_ms(100));
    assert!(s.in_recovery());
    assert_eq!(
        s.poll_timeout(),
        timer,
        "only the first partial ACK of a recovery restarts the timer"
    );
    s.on_datagram(&ack(&config, 6_000, 60_000, &[]), at_ms(120));
    assert!(!s.in_recovery(), "the full ACK ends it");
    assert_eq!(s.cwnd(), 2_500);
}

#[test]
fn with_sack_every_partial_ack_restarts_the_timer() {
    // With SACK on, the holes are known and resent as the window allows,
    // and the timer follows RFC 6298's rule 5.3 on every ACK of new data,
    // partial ACKs included (RFC 6675 keeps that timer): the build's
    // choice, against RFC 6582's first-partial-ACK-only rule, which is
    // for a sender without SACK.
    let config = Config {
        sack: true,
        ..reno(1_000)
    };
    let mut s = Sender::new(&config);
    s.write(&data(20_000, 62));
    assert_eq!(drain(|| s.poll_transmit(at_ms(0))).len(), 4);
    s.on_datagram(&ack(&config, 1_000, 60_000, &[]), at_ms(40));
    assert_eq!(drain(|| s.poll_transmit(at_ms(40))).len(), 2);
    let dup = ack(&config, 1_000, 60_000, &[]);
    for t in 41..=43 {
        s.on_datagram(&dup, at_ms(t));
    }
    assert!(s.in_recovery());
    drain(|| s.poll_transmit(at_ms(43)));
    s.on_datagram(&ack(&config, 3_000, 60_000, &[]), at_ms(80));
    assert!(s.in_recovery(), "a partial ACK");
    assert_eq!(s.poll_timeout(), Some(at_ms(80) + s.rto()));
    s.on_datagram(&ack(&config, 4_000, 60_000, &[]), at_ms(100));
    assert!(s.in_recovery(), "a second partial ACK");
    assert_eq!(
        s.poll_timeout(),
        Some(at_ms(100) + s.rto()),
        "with SACK, every partial ACK restarts the timer"
    );
}

#[test]
fn an_ack_that_changes_the_window_is_not_a_duplicate() {
    // RFC 5681 section 2: a duplicate ACK has "(e) the advertised window in
    // the incoming acknowledgment equals the advertised window in the last
    // incoming acknowledgment".
    let (config, mut s) = five_out();
    for window in [59_000, 58_000, 57_000] {
        s.on_datagram(&ack(&config, 1_000, window, &[]), at_ms(41));
    }
    assert!(!s.in_recovery(), "three ACKs, each with a new window");
    // Nor is one that carries data.
    let mut with_data = rudp::Packet::decode(&ack(&config, 1_000, 57_000, &[])).unwrap();
    with_data.payload = vec![1];
    for _ in 0..3 {
        s.on_datagram(&with_data.encode(), at_ms(42));
    }
    assert!(!s.in_recovery(), "ACKs that carry data");
    // Three plain ones with the same window are.
    let dup = ack(&config, 1_000, 57_000, &[]);
    for _ in 0..3 {
        s.on_datagram(&dup, at_ms(43));
    }
    assert!(s.in_recovery());
}

#[test]
fn after_a_timeout_the_window_is_one_segment_and_slow_start_follows() {
    let (config, mut s) = five_out();
    // The timer, restarted by the ACK at 40 ms with an RTO of 200 ms (one
    // sample of 40 ms: max(200 ms, 40 + 4 × 20 ms)), expires at 240 ms.
    assert_eq!(s.poll_timeout(), Some(at_ms(240)));
    s.on_timeout(at_ms(240));
    // Flight 5 000: ssthresh 2 500; cwnd LW = 1 000.
    assert_eq!((s.cwnd(), s.ssthresh()), (1_000, 2_500));
    let out = drain(|| s.poll_transmit(at_ms(240)));
    assert_eq!(out.len(), 1, "one segment, the one at SND.UNA");
    assert_eq!(out[0].seq, 1_000);
    // It times out again after 400 ms, backed off: the window stays one
    // segment and ssthresh stays.
    assert_eq!(s.poll_timeout(), Some(at_ms(640)));
    s.on_timeout(at_ms(640));
    assert_eq!((s.cwnd(), s.ssthresh()), (1_000, 2_500));
    assert_eq!(drain(|| s.poll_transmit(at_ms(640))).len(), 1);
    // Its ACK: slow start, two segments.
    s.on_datagram(&ack(&config, 2_000, 60_000, &[]), at_ms(700));
    assert_eq!(s.cwnd(), 2_000);
    assert_eq!(drain(|| s.poll_transmit(at_ms(700))).len(), 2);
}

#[test]
fn reno_delivers_the_stream_over_rough_links() {
    let bytes = data(300_000, 63);
    for sack in [false, true] {
        let config = Config {
            sack,
            ..reno(1_200)
        };
        for seed in 1..=4 {
            deliver(&config, &bytes, rough(15, seed), rough(15, seed + 100));
        }
    }
}

#[test]
fn reno_fills_a_bottleneck_and_repairs_its_losses_without_the_timer() {
    // 10 Mbit/s, 40 ms round trip, a queue of one bandwidth-delay product
    // (50 000 bytes): losses come from the queue overflowing, and SACK
    // with fast recovery repairs them. The one exception allowed is the
    // end of the first slow start, which doubles the window past the
    // queue in one round trip and can lose more than a window's recovery
    // repairs: at most one timeout.
    let config = Config {
        sack: true,
        ..reno(1_200)
    };
    let link = LinkConfig {
        rate: Some(10_000_000),
        queue: 50_000,
        ..clean(20)
    };
    let bytes = data(4_000_000, 64);
    let report = deliver(&config, &bytes, link, clean(20));
    let stats = report.sender.unwrap();
    assert!(stats.fast_retransmits > 0, "the queue never overflowed?");
    assert!(
        stats.timeouts <= 1 && stats.fast_retransmits > 2 * stats.timeouts,
        "{} timeouts and {} fast retransmits on a link that only drops on overflow",
        stats.timeouts,
        stats.fast_retransmits
    );
    // At most 1 200 of every 1 252 bytes on the wire are payload (9.58
    // Mbit/s), and the first slow start and its losses cost some of the
    // first second: the reference reads at 8.40 Mbit/s, with no timeout.
    let goodput = report.goodput_bps(Time::ZERO).unwrap();
    assert!(
        goodput > 7_500_000.0,
        "{:.2} Mbit/s of a 10 Mbit/s link",
        goodput / 1e6
    );
}

/// Two flows through one bottleneck of 4 Mbit/s with a queue of one
/// bandwidth-delay product (4 Mbit/s × 40 ms = 20 000 bytes), the second
/// starting 2 s after the first; the bytes each read between 10 s and 20 s.
fn two_flows(algorithm: Algorithm) -> (u64, u64) {
    let link = LinkConfig {
        rate: Some(4_000_000),
        queue: 20_000,
        ..clean(20)
    };
    let mut sim: Sim = Sim::new(link, clean(20));
    for (conn, start) in [(1, 0), (2, 2_000)] {
        let config = Config {
            conn,
            sack: true,
            algorithm,
            ..reno(1_200)
        };
        sim.add_flow(FlowSpec {
            start: at_ms(start),
            ..FlowSpec::new(config, data(10_000_000, 65 + u64::from(conn)))
        });
    }
    let out = sim.run(Time::from_secs(20));
    let share = |i: usize| out.flows[i].read_between(at_ms(10_000), at_ms(20_000));
    (share(0), share(1))
}

#[test]
fn two_reno_flows_converge_to_a_fair_share() {
    // In 10 s the link carries 5 MB, of which 1 200 / 1 252 are payload;
    // each flow should read between 35% and 65% of what both read.
    let (a, b) = two_flows(Algorithm::Reno);
    let share = a as f64 / (a + b) as f64;
    assert!(
        (0.35..=0.65).contains(&share),
        "the first flow read {a} bytes, the second {b}: a share of {share:.2}"
    );
    assert!(
        a + b > 4_500_000,
        "together they read {} bytes in 10 s of a 4 Mbit/s link",
        a + b
    );
}
