//! Milestone 7: CUBIC, by RFC 9438 section 4, behind the same trait as
//! Reno.

mod common;

use std::time::Duration;

use common::*;
use rudp::cubic::{self, BETA, C, Cubic};
use rudp::link::LinkConfig;
use rudp::{Algorithm, Config, CongestionControl, Reno, Time};

const SMSS: usize = 1_000;

fn close(got: f64, want: f64, tolerance: f64, what: &str) {
    assert!(
        (got - want).abs() <= tolerance,
        "{what}: {got:.4}, expected {want:.4} ± {tolerance}"
    );
}

#[test]
fn the_constants_are_rfc_9438s() {
    // Section 5.1: "C SHOULD be set to 0.4"; section 4.6: β_cubic = 0.7;
    // section 4.3: α_cubic = 3 × (1 − β_cubic) / (1 + β_cubic)
    // = 0.9 / 1.7 = 0.529411...
    assert_eq!(C, 0.4);
    assert_eq!(BETA, 0.7);
    close(cubic::alpha(BETA), 0.9 / 1.7, 1e-12, "α_cubic");
    close(cubic::alpha(BETA), 0.529_411_764_7, 1e-9, "α_cubic");
}

#[test]
fn k_and_w_cubic_follow_figures_1_and_2() {
    // Figure 2: K = ∛((W_max − cwnd_epoch) / C). With W_max = 100 and
    // cwnd_epoch = 70 (the reduction by β_cubic): ∛(30 / 0.4) = ∛75
    // = 4.217163... s, lesson 2's number.
    let k = cubic::k(100.0, 70.0);
    close(k, 75f64.cbrt(), 1e-12, "K");
    close(k, 4.217_163_33, 1e-6, "K");
    assert_eq!(cubic::k(100.0, 120.0), 0.0, "no K below the window");
    // Figure 1: W_cubic(t) = C × (t − K)³ + W_max: cwnd_epoch at t = 0,
    // W_max at t = K.
    close(cubic::w_cubic(0.0, k, 100.0), 70.0, 1e-9, "W_cubic(0)");
    close(cubic::w_cubic(k, k, 100.0), 100.0, 1e-12, "W_cubic(K)");
    // C × (1 − K)³ + 100 = 0.4 × (−3.217163)³ + 100 = 86.68076 (Python).
    close(
        cubic::w_cubic(1.0, k, 100.0),
        86.680_76,
        1e-4,
        "W_cubic(1 s)",
    );
    close(
        cubic::w_cubic(6.0, k, 100.0),
        102.266_6,
        1e-3,
        "W_cubic(6 s)",
    );
}

/// A CUBIC controller of SMSS 1 000 grown by slow start to `w` segments
/// and then hit by a loss with all `w` in flight, recovered at `at`.
fn after_loss(w: usize, fast_convergence: bool, at: Time) -> Cubic {
    let mut c = Cubic::new(SMSS, fast_convergence);
    assert_eq!(c.cwnd(), 4 * SMSS, "the initial window of RFC 5681");
    while c.cwnd() < w * SMSS {
        c.on_ack(SMSS, Time::ZERO, None);
    }
    assert_eq!(c.cwnd(), w * SMSS);
    c.on_fast_retransmit(w * SMSS, at);
    c.on_recovery_end(at);
    c
}

#[test]
fn a_loss_reduces_the_window_by_beta_by_figure_5() {
    // Figure 5: W_max = cwnd; ssthresh = flight × β_cubic; cwnd =
    // max(ssthresh, 2). Fast recovery as RFC 5681: ssthresh + 3 on
    // entering, one more for each further duplicate ACK.
    let mut c = Cubic::new(SMSS, false);
    while c.cwnd() < 100 * SMSS {
        c.on_ack(SMSS, Time::ZERO, None);
    }
    c.on_fast_retransmit(100 * SMSS, Time::ZERO);
    assert_eq!(c.ssthresh(), 70 * SMSS, "100 × 0.7");
    assert_eq!(c.cwnd(), 73 * SMSS);
    c.on_dup_ack();
    assert_eq!(c.cwnd(), 74 * SMSS);
    c.on_recovery_end(at_ms(500));
    assert_eq!(c.cwnd(), 70 * SMSS);
    assert_eq!(c.w_max(), 100.0);
    close(c.k(), 75f64.cbrt(), 1e-12, "K at the start of the stage");
    assert_eq!(c.epoch(), Some(at_ms(500)));
    assert_eq!(c.w_est(), 70.0, "W_est starts at cwnd_epoch (section 4.3)");
    // The floor: a flight of 2 segments gives max(1.4, 2) = 2.
    let mut c = Cubic::new(SMSS, false);
    c.on_fast_retransmit(2 * SMSS, Time::ZERO);
    assert_eq!(c.ssthresh(), 2 * SMSS);
}

#[test]
fn fast_convergence_lowers_w_max_when_the_window_shrank() {
    // Section 4.7: if cwnd < W_max at a loss, W_max = cwnd × (1 + β_cubic)
    // / 2. A second loss right after the first finds cwnd = 70 < W_max =
    // 100: W_max = 70 × 1.7 / 2 = 59.5. Without it, W_max = 70.
    let mut with = after_loss(100, true, Time::ZERO);
    with.on_fast_retransmit(70 * SMSS, Time::ZERO);
    close(with.w_max(), 59.5, 1e-9, "W_max with fast convergence");
    let mut without = after_loss(100, false, Time::ZERO);
    without.on_fast_retransmit(70 * SMSS, Time::ZERO);
    close(without.w_max(), 70.0, 1e-9, "W_max without");
    // Both reduce the window the same: 70 × 0.7 = 49.
    assert_eq!(with.ssthresh(), 49 * SMSS);
    assert_eq!(without.ssthresh(), 49 * SMSS);
}

/// Feeds a controller ACKs as a sender with a steady round-trip time
/// would see them: in each round trip, one ACK of one segment for each
/// segment of the window at the round's start, spread evenly. Returns the
/// window, in segments, at the start of each round.
fn rounds(cc: &mut dyn CongestionControl, from: Time, rtt: Duration, n: usize) -> Vec<(Time, f64)> {
    let mut trace = Vec::new();
    let mut t = from;
    for _ in 0..n {
        let w = cc.cwnd() / SMSS;
        trace.push((t, cc.cwnd() as f64 / SMSS as f64));
        let step = rtt / w as u32;
        for i in 1..=w {
            cc.on_ack(SMSS, t + step * i as u32, Some(rtt));
        }
        t += rtt;
    }
    trace
}

fn at(trace: &[(Time, f64)], seconds: f64) -> f64 {
    trace
        .iter()
        .take_while(|(t, _)| t.as_secs_f64() <= seconds + 1e-9)
        .last()
        .unwrap()
        .1
}

#[test]
fn the_window_follows_w_cubic_after_a_loss() {
    // W_max = 100 segments, a round trip of 100 ms, the stage starting at
    // 0. In the concave and convex regions each ACK adds (target − cwnd) /
    // cwnd with target = W_cubic(t + RTT) (section 4.4 and 4.5), so after
    // each round cwnd has about reached the target of the round's start:
    // cwnd at time t is about W_cubic(t), to within a segment or so.
    // W_cubic, from Figure 1 with K = ∛75:
    //   t = 1 s: 86.68     t = 2 s: 95.64
    //   t = K:   100.00    t = 6 s: 102.27
    let mut c = after_loss(100, false, Time::ZERO);
    let trace = rounds(&mut c, Time::ZERO, ms(100), 70);
    let k = 75f64.cbrt();
    for t in [1.0, 2.0, k, 6.0] {
        let want = cubic::w_cubic(t, k, 100.0);
        close(at(&trace, t), want, 1.5, &format!("cwnd at {t:.3} s"));
    }
    // The window at the stated times, from an independent computation of
    // the same rules in Python (`python3 -I`, f64 like Rust), with the
    // first ACK after recovery one of slow start (section 4.10, cwnd =
    // ssthresh): 86.636, 95.611 and 102.790 segments (whole bytes /
    // 1 000).
    close(at(&trace, 1.0), 86.636, 0.002, "cwnd at 1 s");
    close(at(&trace, 2.0), 95.611, 0.002, "cwnd at 2 s");
    close(at(&trace, 6.0), 102.790, 0.002, "cwnd at 6 s");
}

#[test]
fn at_a_short_round_trip_the_reno_friendly_estimate_rules() {
    // Section 4.3: W_est grows by α_cubic per round trip (Figure 4), so at
    // 10 ms it outruns W_cubic: after 1 s, W_est ≈ 70 + 100 × 0.53 > 86.68.
    // Where W_cubic(t) < W_est, cwnd = W_est.
    let mut c = after_loss(100, false, Time::ZERO);
    let trace = rounds(&mut c, Time::ZERO, ms(10), 100);
    let w = at(&trace, 1.0);
    let k = 75f64.cbrt();
    assert!(
        w > cubic::w_cubic(1.0, k, 100.0) + 5.0,
        "cwnd {w:.2} at 1 s: the Reno-friendly region should have taken over"
    );
    close(c.w_est(), c.cwnd_segments(), 1e-9, "cwnd = W_est");
    // Once W_est passes cwnd_prior (100), α becomes 1 (section 4.3): the
    // last 10 rounds add about 1 segment each.
    let last = &trace[trace.len() - 11..];
    let per_round = (last[10].1 - last[0].1) / 10.0;
    close(
        per_round,
        1.0,
        0.05,
        "growth per round after W_est passed cwnd_prior",
    );
}

/// W_est's growth over `n` rounds of 10 ms, in segments.
fn w_est_growth(c: &mut Cubic, from: Time, n: usize) -> f64 {
    let before = c.w_est();
    rounds(c, from, ms(10), n);
    c.w_est() - before
}

#[test]
fn each_congestion_event_starts_alpha_below_one_again() {
    // Section 4.3: α_cubic is 3 × (1 − β) / (1 + β) ≈ 0.53 from each
    // congestion event until W_est reaches cwnd_prior, and 1 after. After
    // the stage of the test above, where α became 1, a second loss: W_est
    // grows by about 0.53 a round again, not 1.
    let mut c = after_loss(100, false, Time::ZERO);
    let one = w_est_growth(&mut c, Time::ZERO, 100) / 100.0;
    assert!(one < 1.0, "α starts below one: {one:.3} a round");
    let late = w_est_growth(&mut c, Time::from_secs(1), 10) / 10.0;
    close(late, 1.0, 0.05, "α = 1 once W_est passed cwnd_prior");
    let w = c.cwnd();
    c.on_fast_retransmit(w, Time::from_millis(1_100));
    c.on_recovery_end(Time::from_millis(1_100));
    let again = w_est_growth(&mut c, Time::from_millis(1_100), 10) / 10.0;
    close(
        again,
        cubic::alpha(BETA),
        0.06,
        "W_est per round after a second loss",
    );
}

#[test]
fn a_timeout_saves_cwnd_prior_for_alpha() {
    // Section 4.8: a timeout sets cwnd_prior = cwnd, like a congestion
    // event, so α becomes 1 once W_est passes the window at the timeout,
    // not the window at the loss before. Here 70 segments (cwnd after a
    // loss from 100), and the timeout at once: past W_est = 75, α is 1.
    let mut c = after_loss(100, false, Time::ZERO);
    c.on_timeout(70 * SMSS, false, Time::ZERO);
    assert_eq!(c.cwnd(), SMSS);
    let mut t = Time::ZERO;
    let mut n = 0;
    while c.epoch().is_none() || c.w_est() < 75.0 {
        rounds(&mut c, t, ms(10), 1);
        t += ms(10);
        n += 1;
        assert!(n < 1_000, "W_est never reached 75: {}", c.w_est());
    }
    let per_round = w_est_growth(&mut c, t, 10) / 10.0;
    close(per_round, 1.0, 0.05, "α after W_est passed cwnd_prior = 70");
}

#[test]
fn the_target_is_held_to_one_and_a_half_times_the_window() {
    // Section 4.2: the target is at most 1.5 × cwnd, so one ACK adds at
    // most (1.5 × cwnd − cwnd) / cwnd = 0.5 segments. With a round trip
    // of 100 s, W_cubic(t + RTT) is enormous and the clamp decides. The
    // first ACK after recovery finds cwnd = ssthresh = 70, and section
    // 4.10 says slow start then ("When cwnd is no more than ssthresh,
    // CUBIC MUST employ a slow start algorithm"): 71.
    let mut c = after_loss(100, false, Time::ZERO);
    c.on_ack(SMSS, Time::from_secs(1), Some(Duration::from_secs(100)));
    close(
        c.cwnd_segments(),
        71.0,
        1e-9,
        "slow start at cwnd = ssthresh (RFC 9438 section 4.10)",
    );
    c.on_ack(SMSS, Time::from_secs(1), Some(Duration::from_secs(100)));
    close(c.cwnd_segments(), 71.5, 1e-9, "71 + (106.5 − 71) / 71");
}

#[test]
fn a_timeout_starts_over_with_k_zero() {
    // Section 4.8: after a timeout, cwnd = 1 segment, ssthresh by β_cubic,
    // and the next congestion avoidance stage has K = 0 and W_max =
    // cwnd_epoch.
    let mut c = after_loss(100, false, Time::ZERO);
    c.on_timeout(70 * SMSS, false, at_ms(100));
    assert_eq!(c.cwnd(), SMSS);
    assert_eq!(c.ssthresh(), 49 * SMSS, "70 × 0.7");
    // A repeated timeout of the same segment keeps ssthresh (RFC 5681).
    c.on_timeout(SMSS, true, at_ms(300));
    assert_eq!(c.ssthresh(), 49 * SMSS);
    // Slow start while cwnd is no more than ssthresh (section 4.10), so
    // up to 50 segments, one past 49; then the first ACK in congestion
    // avoidance starts the stage, with W_max = cwnd_epoch = 50.
    while c.cwnd() <= 49 * SMSS {
        c.on_ack(SMSS, at_ms(400), None);
    }
    assert_eq!(
        c.cwnd(),
        50 * SMSS,
        "slow start goes on at cwnd = ssthresh (RFC 9438 section 4.10)"
    );
    assert_eq!(c.epoch(), None);
    c.on_ack(SMSS, at_ms(500), Some(ms(100)));
    assert_eq!(c.epoch(), Some(at_ms(500)));
    assert_eq!(c.k(), 0.0);
    assert_eq!(c.w_max(), 50.0);
}

/// The time from a loss at `w` segments until the window is `w` again,
/// at a round trip of `rtt`.
fn regain(cc: &mut dyn CongestionControl, w: usize, rtt: Duration) -> f64 {
    let trace = rounds(cc, Time::ZERO, rtt, 1_000);
    let (t, _) = trace
        .iter()
        .find(|(_, cwnd)| *cwnd >= w as f64)
        .expect("the window came back");
    t.as_secs_f64()
}

#[test]
fn cubic_regains_its_window_in_about_k_and_reno_in_half_the_window_in_rounds() {
    // 300 segments at 100 ms. Reno halves to 150 and adds about one
    // segment a round (equation 3): 150 rounds, 15 s, and a little more
    // because equation 3 rounds each ACK's increase down (at 150 segments
    // 1 000 000 / 150 000 gives 6 bytes, not 6.67): 172 rounds, 17.2 s,
    // which the Python model also gives. CUBIC goes to 210 and is back at
    // W_max = 300 near K = ∛(90 / 0.4) = ∛225 = 6.08 s, whatever the round
    // trip: at 6.2 s, in round 62, by the same model.
    let mut reno = Reno::new(SMSS);
    while reno.cwnd() < 300 * SMSS {
        reno.on_ack(SMSS, Time::ZERO, None);
    }
    reno.on_fast_retransmit(300 * SMSS, Time::ZERO);
    reno.on_recovery_end(Time::ZERO);
    let reno_time = regain(&mut reno, 300, ms(100));
    close(reno_time, 17.2, 1e-9, "Reno's time to regain 300 segments");
    let mut c = after_loss(300, false, Time::ZERO);
    let cubic_time = regain(&mut c, 300, ms(100));
    let k = 225f64.cbrt();
    close(k, 6.082, 1e-3, "K");
    close(cubic_time, k, 0.2, "CUBIC's time against K");
    close(cubic_time, 6.2, 1e-9, "CUBIC's time to regain 300 segments");
}

fn cubic_config() -> Config {
    Config {
        sack: true,
        // RFC 9438 section 4.7: fast convergence "SHOULD be disabled" for
        // a single CUBIC flow with no other traffic, as here. It is on so
        // that the test runs that code too.
        algorithm: Algorithm::Cubic {
            fast_convergence: true,
        },
        rto_min: ms(200),
        ..Config::default()
    }
}

#[test]
fn cubic_delivers_the_stream_over_rough_links() {
    let bytes = data(300_000, 71);
    for seed in 1..=4 {
        deliver(
            &cubic_config(),
            &bytes,
            rough(15, seed),
            rough(15, seed + 100),
        );
    }
}

#[test]
fn on_a_long_lossy_path_cubic_moves_more_than_reno() {
    // 100 Mbit/s, 200 ms round trip, one datagram in 2 000 lost: Reno's
    // window grows a segment a round trip after each loss, CUBIC's by
    // the cubic. Over 20 s CUBIC reads more: the reference read 16 894 800
    // bytes with CUBIC and 14 887 200 with Reno over the two seeds, 1.13
    // times as much.
    let link = |seed| LinkConfig {
        rate: Some(100_000_000),
        queue: 2_500_000,
        loss: 0.000_5,
        seed,
        ..clean(100)
    };
    let bytes = data(12_000_000, 72);
    let (mut c, mut r) = (0, 0);
    for seed in 1..=2 {
        let read = |algorithm| {
            let config = Config {
                algorithm,
                ..cubic_config()
            };
            let report =
                rudp::transfer(&config, &bytes, link(seed), clean(100), Time::from_secs(20));
            report.received.len() as u64
        };
        c += read(Algorithm::Cubic {
            fast_convergence: true,
        });
        r += read(Algorithm::Reno);
    }
    assert!(c as f64 > 1.1 * r as f64, "CUBIC read {c} bytes, Reno {r}");
}
