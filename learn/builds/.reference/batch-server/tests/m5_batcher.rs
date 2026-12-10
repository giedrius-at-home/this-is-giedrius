//! Milestone 5: the dynamic batcher.
//!
//! Run with `cargo test --test m5_batcher`.
//!
//! Every replay runs on the virtual clock with the lesson's cost model,
//! t(b) = 20 ms + 5 ms × b, and the tests state for given arrivals which
//! requests form which batch, at which microsecond it starts and when it
//! ends. Nothing here waits for real time.

mod common;

use batch_server::{
    BatchConfig, Batcher, Clock, Cost, Dispatch, MS, Queue, QueueConfig, Refusal, Replay, Request,
    SECOND, VirtualClock, replay,
};
use common::{due, holding, req, within};

/// The lesson's t0 and t1.
const COST: Cost = Cost {
    t0: 20 * MS,
    t1: 5 * MS,
};

fn batcher(max_batch: usize, max_delay: u64) -> Batcher {
    Batcher::new(
        Queue::new(QueueConfig::UNBOUNDED),
        BatchConfig {
            max_batch,
            max_delay,
        },
    )
}

/// Requests numbered from 1 that arrive at the given milliseconds.
fn at_ms(times: &[u64]) -> Vec<Request> {
    times
        .iter()
        .enumerate()
        .map(|(i, t)| req(i as u64 + 1, &[1, 2, 3], 4, t * MS))
        .collect()
}

/// A replay on its own thread, so that a loop that never ends fails the
/// test after 30 seconds instead of hanging it.
fn run(clock: &VirtualClock, batcher: Batcher, arrivals: Vec<Request>) -> Replay {
    let clock = clock.clone();
    within("the replay", move || {
        replay(&clock, batcher, arrivals, COST)
    })
}

fn dispatch(start_ms: u64, end_ms: u64, ids: &[u64]) -> Dispatch {
    Dispatch {
        start: start_ms * MS,
        end: end_ms * MS,
        ids: ids.to_vec(),
    }
}

#[test]
fn the_cost_of_a_pass_is_t0_plus_t1_b() {
    assert_eq!(COST.of(1), 25 * MS);
    assert_eq!(COST.of(8), 60 * MS);
    assert_eq!(COST.of(0), 20 * MS);
}

#[test]
fn a_batch_waits_for_its_delay_or_until_it_is_full() {
    let clock = VirtualClock::new();
    // 1, 2 and 3 arrive close together: the batch goes when 1 has waited
    // 10 ms. 4 to 9 arrive while it runs: at its end 6 wait, the oldest 4
    // go, and the last 2 go at the end of that pass, their delay long up.
    // 10 arrives alone and waits its full delay.
    let arrivals = at_ms(&[0, 2, 3, 30, 31, 32, 33, 34, 35, 200]);
    let out = run(&clock, batcher(4, 10 * MS), arrivals);
    assert_eq!(
        out.dispatches,
        [
            dispatch(10, 45, &[1, 2, 3]),
            dispatch(45, 85, &[4, 5, 6, 7]),
            dispatch(85, 115, &[8, 9]),
            dispatch(210, 235, &[10]),
        ]
    );
    assert!(out.refused.is_empty() && out.expired.is_empty());
    assert_eq!(
        clock.now(),
        210 * MS,
        "the replay ends with the last batch sent"
    );
}

#[test]
fn with_no_delay_a_free_model_takes_what_waits() {
    let clock = VirtualClock::new();
    let out = run(&clock, batcher(8, 0), at_ms(&[0, 5, 10, 15]));
    assert_eq!(
        out.dispatches,
        [dispatch(0, 25, &[1]), dispatch(25, 60, &[2, 3, 4])]
    );
}

#[test]
fn a_batch_of_one_is_no_batching() {
    let clock = VirtualClock::new();
    let out = run(&clock, batcher(1, 0), at_ms(&[0, 0, 0, 100]));
    assert_eq!(
        out.dispatches,
        [
            dispatch(0, 25, &[1]),
            dispatch(25, 50, &[2]),
            dispatch(50, 75, &[3]),
            dispatch(100, 125, &[4]),
        ]
    );
}

#[test]
fn a_full_batch_does_not_wait_for_the_delay() {
    let clock = VirtualClock::new();
    let out = run(&clock, batcher(2, 100 * MS), at_ms(&[0, 1, 2]));
    assert_eq!(
        out.dispatches,
        [dispatch(1, 31, &[1, 2]), dispatch(102, 127, &[3])]
    );
}

#[test]
fn an_expired_request_never_reaches_the_model() {
    let clock = VirtualClock::new();
    // 1 may start until 5 ms but its batch would go at 10 ms; 3 and 4
    // arrive while the model is busy until 35 ms and 3 may start only
    // until 30 ms.
    let arrivals = vec![
        due(1, &[1], 1, 0, 5 * MS),
        req(2, &[1], 1, MS),
        due(3, &[1], 1, 12 * MS, 30 * MS),
        req(4, &[1], 1, 13 * MS),
    ];
    let out = run(&clock, batcher(4, 10 * MS), arrivals);
    assert_eq!(
        out.dispatches,
        [dispatch(11, 36, &[2]), dispatch(36, 61, &[4])]
    );
    assert_eq!(out.expired, [1, 3]);
}

#[test]
fn a_full_queue_refuses_on_arrival() {
    let clock = VirtualClock::new();
    let full = Batcher::new(
        Queue::new(holding(2)),
        BatchConfig {
            max_batch: 4,
            max_delay: 50 * MS,
        },
    );
    let out = run(&clock, full, at_ms(&[0, 1, 2, 60]));
    assert_eq!(out.refused, [(3, Refusal::QueueFull { limit: 2 })]);
    assert_eq!(
        out.dispatches,
        [dispatch(50, 80, &[1, 2]), dispatch(110, 135, &[4])]
    );
}

#[test]
fn poll_and_due_follow_the_rule() {
    let mut b = batcher(3, 10 * MS);
    assert!(b.is_empty());
    assert_eq!(b.due(0), None);
    assert_eq!(b.poll(0), None);
    b.push(req(1, &[1], 1, 0), 0).unwrap();
    b.push(req(2, &[1], 1, 4 * MS), 4 * MS).unwrap();
    assert_eq!(b.len(), 2);
    assert_eq!(b.due(5 * MS), Some(10 * MS), "1's arrival plus the delay");
    assert_eq!(b.poll(9 * MS), None, "not yet");
    b.push(req(3, &[1], 1, 6 * MS), 6 * MS).unwrap();
    assert_eq!(b.due(6 * MS), Some(6 * MS), "full: now");
    let batch = b.poll(6 * MS).expect("a full batch");
    assert_eq!(batch.iter().map(|r| r.id).collect::<Vec<_>>(), [1, 2, 3]);
    assert!(b.is_empty());
    b.push(due(4, &[1], 1, 7 * MS, 8 * MS), 7 * MS).unwrap();
    assert_eq!(b.poll(20 * MS), None, "4 expired before its batch");
    assert_eq!(
        b.take_expired().iter().map(|r| r.id).collect::<Vec<_>>(),
        [4]
    );
}

#[test]
fn a_long_replay_on_the_virtual_clock_is_exact() {
    // A request every 10 ms for 60 s: 6 000, replayed in an instant.
    let clock = VirtualClock::new();
    let times: Vec<u64> = (0..6_000).map(|i| i * 10).collect();
    let out = run(&clock, batcher(8, 10 * MS), at_ms(&times));
    let sent: usize = out.dispatches.iter().map(|d| d.ids.len()).sum();
    assert_eq!(sent, 6_000, "every request is sent once");
    // Passes never overlap, and a batch never starts before its requests.
    for pair in out.dispatches.windows(2) {
        assert!(pair[1].start >= pair[0].end);
    }
    for d in &out.dispatches {
        assert!(!d.ids.is_empty() && d.ids.len() <= 8);
        assert_eq!(d.end, d.start + COST.of(d.ids.len()));
        assert!(d.ids.iter().all(|id| (id - 1) * 10 * MS <= d.start));
    }
    // At 100 a second, 20 + 5b ms a pass keeps up only with batches of 4
    // or more, b ÷ t(b) ≥ 0.1 a ms: the lesson's b = λ·t0 ÷ (1 − λ·t1).
    // Under load the queue fills them, and the server keeps up.
    assert!(
        out.dispatches.len() * 3 < 6_000,
        "batches of more than 3 on average"
    );
    assert!(out.dispatches.last().unwrap().end < 61 * SECOND);
    // The same arrivals give the same batches, every time.
    let again = run(&VirtualClock::new(), batcher(8, 10 * MS), at_ms(&times));
    assert_eq!(again, out);
}

#[test]
fn arrivals_at_the_end_of_a_pass_are_pushed_before_the_poll() {
    // A batch of at most 2, a delay of 10 ms. 1 and 2 arrive at 0: a full
    // batch, sent at once, t(2) = 20 + 5 × 2 = 30 ms, so the model is free
    // again at 30 ms. 3 arrives at 1 ms and waits (its delay is up at
    // 11 ms, but the model is busy). 4 arrives at 30 ms, the instant the
    // pass ends. Arrivals at an instant are pushed before the poll at
    // that instant, so at 30 ms 3 and 4 wait, a full batch, and go
    // together until 30 + 30 = 60 ms. A replay that polled first would
    // send 3 alone at 30 ms, until 55 ms, and 4 after it.
    let clock = VirtualClock::new();
    let out = run(&clock, batcher(2, 10 * MS), at_ms(&[0, 0, 1, 30]));
    assert_eq!(
        out.dispatches,
        [dispatch(0, 30, &[1, 2]), dispatch(30, 60, &[3, 4])]
    );
    assert_eq!(
        clock.now(),
        30 * MS,
        "the replay ends with the last batch sent, not at its end"
    );
}

#[test]
fn a_clock_that_starts_late_sends_at_once() {
    let clock = VirtualClock::starting_at(50 * MS);
    let out = run(&clock, batcher(4, 10 * MS), at_ms(&[0, 1]));
    assert_eq!(out.dispatches, [dispatch(50, 80, &[1, 2])]);
}

#[test]
#[should_panic(expected = "sorted")]
fn arrivals_out_of_order_are_refused() {
    replay(&VirtualClock::new(), batcher(4, 0), at_ms(&[5, 1]), COST);
}
