//! Milestone 4: the retransmission timer of RFC 6298, Karn's rule, and the
//! backoff that keeps a delay spike from becoming a storm.

mod common;

use std::time::Duration;

use common::*;
use rudp::link::{LinkConfig, Spike};
use rudp::{Algorithm, Config, RtoEstimator, Sender};

fn us(n: u64) -> Duration {
    Duration::from_micros(n)
}

#[test]
fn before_any_sample_the_rto_is_the_initial_one() {
    // Rule 2.1: "the sender SHOULD set RTO <- 1 second".
    let config = Config::default();
    assert_eq!(config.rto_initial, Duration::from_secs(1));
    let e = RtoEstimator::from_config(&config);
    assert_eq!(e.rto(), Duration::from_secs(1));
    assert_eq!(e.srtt(), None);
}

#[test]
fn the_first_sample_sets_srtt_and_rttvar_by_rule_2_2() {
    // Rule 2.2: SRTT <- R, RTTVAR <- R/2, RTO <- SRTT + max(G, 4 × RTTVAR).
    // R = 100 ms: SRTT 100 ms, RTTVAR 50 ms, RTO 100 + 200 = 300 ms.
    let mut e = RtoEstimator::new(Duration::from_secs(1), ms(200), Duration::from_secs(60));
    e.on_sample(ms(100));
    assert_eq!(e.srtt(), Some(ms(100)));
    assert_eq!(e.rttvar(), ms(50));
    assert_eq!(e.rto(), ms(300));
    // Rule 2.4: below 1 s it "SHOULD be rounded up to 1 second", the
    // default least RTO.
    let mut e = RtoEstimator::from_config(&Config::default());
    e.on_sample(ms(100));
    assert_eq!(e.rto(), Duration::from_secs(1));
}

#[test]
fn a_later_sample_updates_rttvar_before_srtt_by_rule_2_3() {
    // Rule 2.3 with alpha = 1/8 and beta = 1/4, RTTVAR first, with the old
    // SRTT. After 100 ms, a sample of 120 ms:
    //   RTTVAR = 3/4 × 50 + 1/4 × |100 − 120| = 37.5 + 5 = 42.5 ms
    //   SRTT   = 7/8 × 100 + 1/8 × 120 = 87.5 + 15 = 102.5 ms
    //   RTO    = 102.5 + 4 × 42.5 = 272.5 ms.
    // (SRTT first would give RTTVAR 3/4 × 50 + 1/4 × 17.5 = 41.875 ms and
    // an RTO of 270 ms: the order matters.)
    let mut e = RtoEstimator::new(Duration::from_secs(1), ms(200), Duration::from_secs(60));
    e.on_sample(ms(100));
    e.on_sample(ms(120));
    assert_eq!(e.rttvar(), us(42_500));
    assert_eq!(e.srtt(), Some(us(102_500)));
    assert_eq!(e.rto(), us(272_500));
}

#[test]
fn the_arithmetic_is_in_whole_microseconds_rounded_down() {
    // After 1 ms: SRTT 1 000 µs, RTTVAR 500 µs. A sample of 1 003 µs:
    //   RTTVAR = (3 × 500 + 3) / 4 = 1 503 / 4 = 375 (375.75 rounded down)
    //   SRTT   = (7 × 1 000 + 1 003) / 8 = 8 003 / 8 = 1 000 (1 000.375)
    let mut e = RtoEstimator::new(
        Duration::from_secs(1),
        Duration::ZERO,
        Duration::from_secs(60),
    );
    e.on_sample(us(1_000));
    e.on_sample(us(1_003));
    assert_eq!(e.rttvar(), us(375));
    assert_eq!(e.srtt(), Some(us(1_000)));
    assert_eq!(e.rto(), us(1_000 + 4 * 375));
}

#[test]
fn a_zero_variance_term_is_rounded_up_to_the_granularity() {
    // Section 4: "if the K*RTTVAR term in the RTO calculation equals zero,
    // the variance term MUST be rounded to G seconds". Identical samples
    // shrink RTTVAR by a quarter each, rounded down, until it is zero; G is
    // one microsecond here. 50 000 × (3/4)^n < 1 needs n ≥ 38.
    let mut e = RtoEstimator::new(
        Duration::from_secs(1),
        Duration::ZERO,
        Duration::from_secs(60),
    );
    for _ in 0..60 {
        e.on_sample(ms(100));
    }
    assert_eq!(e.rttvar(), Duration::ZERO);
    assert_eq!(e.rto(), ms(100) + us(1));
}

#[test]
fn the_rto_stays_within_its_least_and_greatest() {
    // Rule 2.5: "A maximum value MAY be placed on RTO provided it is at
    // least 60 seconds." A sample of 100 s would make it 300 s.
    let config = Config::default();
    assert_eq!(config.rto_max, Duration::from_secs(60));
    let mut e = RtoEstimator::from_config(&config);
    e.on_sample(Duration::from_secs(100));
    assert_eq!(e.rto(), Duration::from_secs(60));
}

#[test]
fn each_backoff_doubles_the_rto_up_to_the_greatest() {
    // Rule 5.5: RTO <- RTO × 2, bounded by the maximum of 2.5.
    let mut e = RtoEstimator::from_config(&Config::default());
    let mut seen = Vec::new();
    for _ in 0..7 {
        e.backoff();
        seen.push(e.rto().as_secs());
    }
    assert_eq!(seen, [2, 4, 8, 16, 32, 60, 60]);
}

#[test]
fn a_new_sample_collapses_a_backed_off_rto() {
    // The note at the end of section 5: a new measurement recomputes the
    // RTO by section 2, "which may result in collapsing RTO back down".
    let mut e = RtoEstimator::new(Duration::from_secs(1), ms(200), Duration::from_secs(60));
    e.on_sample(ms(100));
    e.backoff();
    e.backoff();
    assert_eq!(e.rto(), ms(1_200));
    e.on_sample(ms(120));
    assert_eq!(e.rto(), us(272_500), "back to rule 2.3's value");
}

/// One segment and the FIN, a fixed window of one segment.
fn one_segment() -> (Config, Sender) {
    let config = Config {
        algorithm: Algorithm::Fixed(MSS),
        ..Config::default()
    };
    let mut s = Sender::new(&config);
    s.write(&data(2 * MSS, 41));
    s.close();
    (config, s)
}

#[test]
fn the_timer_starts_with_a_send_restarts_on_new_data_and_stops_when_all_is_acked() {
    let (config, mut s) = one_segment();
    assert_eq!(s.poll_timeout(), None, "nothing sent, no timer");
    assert_eq!(drain(|| s.poll_transmit(at_ms(0))).len(), 1);
    // Rule 5.1: started at the send, to expire one RTO (1 s) later.
    assert_eq!(s.poll_timeout(), Some(at_ms(1_000)));
    // Rule 5.3: an ACK of new data restarts it from the ACK.
    s.on_datagram(&ack(&config, 1_200, 1 << 20, &[]), at_ms(100));
    assert_eq!(drain(|| s.poll_transmit(at_ms(100))).len(), 1);
    assert_eq!(
        s.poll_timeout(),
        Some(at_ms(100) + s.rto()),
        "restarted at 100 ms with the RTO now in force"
    );
    // Rule 5.2: all acknowledged, the timer is off.
    s.on_datagram(&ack(&config, 2_401, 1 << 20, &[]), at_ms(200));
    assert!(s.is_done());
    assert_eq!(s.poll_timeout(), None);
}

#[test]
fn an_ack_of_new_data_restarts_the_timer_for_what_is_still_out() {
    // Rule 5.3: "When an ACK is received that acknowledges new data,
    // restart the retransmission timer so that it will expire after RTO
    // seconds". With a window of two, three segments: after the ACK of
    // the first, the second is still out, and the timer runs from the
    // ACK before anything new is sent.
    let config = Config {
        algorithm: Algorithm::Fixed(2 * MSS),
        ..Config::default()
    };
    let mut s = Sender::new(&config);
    s.write(&data(3 * MSS, 42));
    assert_eq!(drain(|| s.poll_transmit(at_ms(0))).len(), 2);
    assert_eq!(s.poll_timeout(), Some(at_ms(1_000)));
    s.on_datagram(&ack(&config, 1_200, 1 << 20, &[]), at_ms(100));
    assert_eq!(
        s.poll_timeout(),
        Some(at_ms(100) + s.rto()),
        "restarted by the ACK, with one segment still out"
    );
}

#[test]
fn on_expiry_the_earliest_segment_is_resent_and_the_rto_doubles() {
    let (_config, mut s) = one_segment();
    drain(|| s.poll_transmit(at_ms(0)));
    // Too early: nothing happens.
    s.on_timeout(at_ms(999));
    assert!(drain(|| s.poll_transmit(at_ms(999))).is_empty());
    // Rules 5.4 to 5.6.
    s.on_timeout(at_ms(1_000));
    let out = drain(|| s.poll_transmit(at_ms(1_000)));
    assert_eq!(out.len(), 1, "one segment, the earliest");
    assert_eq!(out[0].seq, 0);
    assert_eq!(s.rto(), Duration::from_secs(2), "backed off");
    assert_eq!(
        s.poll_timeout(),
        Some(at_ms(3_000)),
        "restarted with the new RTO"
    );
    s.on_timeout(at_ms(3_000));
    assert_eq!(drain(|| s.poll_transmit(at_ms(3_000))).len(), 1);
    assert_eq!(s.rto(), Duration::from_secs(4));
    assert_eq!(s.poll_timeout(), Some(at_ms(7_000)));
    assert_eq!(s.stats().timeouts, 2);
}

#[test]
fn karns_rule_takes_no_sample_from_a_resent_segment() {
    let (config, mut s) = one_segment();
    drain(|| s.poll_transmit(at_ms(0)));
    s.on_timeout(at_ms(1_000));
    drain(|| s.poll_transmit(at_ms(1_000)));
    // The ACK comes 1 050 ms after the first send and 50 ms after the
    // second: it may answer either, so it is no sample (section 3).
    s.on_datagram(&ack(&config, 1_200, 1 << 20, &[]), at_ms(1_050));
    assert_eq!(s.srtt(), None, "no sample from a segment sent twice");
    assert_eq!(
        s.rto(),
        Duration::from_secs(2),
        "the backoff stays without a sample"
    );
    // The next segment goes once and its ACK is a sample of 100 ms, which
    // recomputes the RTO: max(1 s, 100 + 4 × 50 ms) = 1 s.
    let out = drain(|| s.poll_transmit(at_ms(1_050)));
    assert_eq!(out.len(), 1);
    s.on_datagram(&ack(&config, 2_401, 1 << 20, &[]), at_ms(1_150));
    assert_eq!(s.srtt(), Some(ms(100)));
    assert_eq!(s.rto(), Duration::from_secs(1));
    assert_eq!(s.stats().rtt_samples, 1);
}

#[test]
fn a_sample_is_taken_from_the_newest_segment_an_ack_covers() {
    let config = Config {
        algorithm: Algorithm::Fixed(4 * MSS),
        ..Config::default()
    };
    let mut s = Sender::new(&config);
    s.write(&data(4 * MSS, 42));
    s.close();
    // Two segments at 0 ms, two at 30 ms.
    let first: Vec<_> = (0..2).filter_map(|_| s.poll_transmit(at_ms(0))).collect();
    assert_eq!(first.len(), 2);
    assert_eq!(drain(|| s.poll_transmit(at_ms(30))).len(), 2);
    // One ACK for all four at 130 ms: the newest it covers was sent at
    // 30 ms, so the sample is 100 ms.
    s.on_datagram(&ack(&config, 4_801, 1 << 20, &[]), at_ms(130));
    assert_eq!(s.srtt(), Some(ms(100)));
}

#[test]
fn a_delay_spike_costs_a_few_resends_not_a_storm() {
    // 25 ms each way and a window of 8; from 1 s to 3 s every datagram the
    // sender offers waits 1.5 s more. The last ACK before the spike comes
    // at about 1.05 s, SRTT is 50 ms and the RTO is the floor, 200 ms. The
    // timer then expires at 1.25 s, and, doubling each time (rule 5.5), at
    // 1.65 s and 2.45 s, each time resending one segment; the first ACK of
    // a segment sent at 1.0 s comes back at 1.0 + 0.025 + 1.5 + 0.025 =
    // 2.55 s, before the fourth expiry at 4.05 s. Its samples (Karn's rule
    // keeps them: those segments went once) raise the RTO above 1.5 s, so
    // what is sent later in the spike does not time out. Three resends.
    // A timer that never backed off would expire every 200 ms from 1.25 s
    // to 2.45 s: seven.
    let config = Config {
        rto_min: ms(200),
        ..with_sack(8)
    };
    let forward = LinkConfig {
        spike: Some(Spike {
            from: at_ms(1_000),
            until: at_ms(3_000),
            extra: ms(1_500),
        }),
        ..clean(25)
    };
    let report = deliver(&config, &data(1_200_000, 43), forward, clean(25));
    let stats = report.sender.unwrap();
    assert_eq!(
        stats.timeouts, 3,
        "the timer expired {} times",
        stats.timeouts
    );
    assert_eq!(
        report.retransmitted_segments, 3,
        "{} segments resent: a storm",
        report.retransmitted_segments
    );
}

#[test]
fn the_timer_repairs_a_loss_with_nothing_behind_it() {
    // The last segment is lost: no later segment brings a duplicate ACK,
    // so only the timer can resend it (lesson 2's tail loss).
    let config = with_sack(8);
    let bytes = data(10 * MSS, 44);
    let forward = LinkConfig {
        drop: vec![9],
        ..clean(20)
    };
    let report = deliver(&config, &bytes, forward, clean(20));
    let stats = report.sender.unwrap();
    assert_eq!((stats.timeouts, stats.fast_retransmits), (1, 0));
    assert_eq!(report.retransmitted_bytes, MSS as u64);
}
