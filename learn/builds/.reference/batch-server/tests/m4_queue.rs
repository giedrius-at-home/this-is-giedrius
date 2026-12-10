//! Milestone 4: the queue.
//!
//! Run with `cargo test --test m4_queue`, and the stretch, LIFO under
//! overload, with `cargo test --test m4_queue -- --ignored`.
//!
//! Admission is checked rule by rule and in its order, the refusals by
//! their type and numbers; deadlines by what comes out of `pop` and what
//! is set aside; and the tokens the queue holds after every change.

mod common;

use batch_server::{Queue, QueueConfig, Refusal};
use common::{due, holding, req};

fn ids(requests: &[batch_server::Request]) -> Vec<u64> {
    requests.iter().map(|r| r.id).collect()
}

#[test]
fn a_request_is_charged_its_prompt_and_its_answer() {
    let r = req(1, &[1, 2, 3, 4], 6, 0);
    assert_eq!(r.tokens(), 10);
    assert!(!r.expired(u64::MAX), "no deadline, never expired");
    let r = due(2, &[1], 1, 0, 50);
    assert!(!r.expired(50), "at its deadline it may still start");
    assert!(r.expired(51));
}

#[test]
fn first_in_first_out() {
    let mut q = Queue::new(QueueConfig::UNBOUNDED);
    assert!(q.is_empty());
    for id in 1..=3 {
        q.push(req(id, &[1, 2], 3, id * 10), id * 10).unwrap();
    }
    assert_eq!((q.len(), q.tokens()), (3, 15));
    assert_eq!(q.peek(40).map(|r| r.id), Some(1));
    assert_eq!(q.len(), 3, "peeking takes nothing");
    assert_eq!(q.oldest().map(|r| r.id), Some(1));
    for id in 1..=3 {
        assert_eq!(q.pop(40).map(|r| r.id), Some(id));
    }
    assert_eq!(q.pop(40), None);
    assert_eq!(q.tokens(), 0);
}

#[test]
fn each_refusal_has_its_type() {
    let config = QueueConfig {
        max_requests: 2,
        max_tokens: 20,
        max_request_tokens: 12,
        lifo_above: None,
    };
    let mut q = Queue::new(config);
    assert_eq!(q.config(), &config);
    assert_eq!(q.push(req(1, &[], 3, 0), 0), Err(Refusal::Invalid));
    assert_eq!(q.push(req(2, &[1], 0, 0), 0), Err(Refusal::Invalid));
    assert_eq!(
        q.push(req(3, &[1; 5], 8, 0), 0),
        Err(Refusal::TooLarge {
            tokens: 13,
            limit: 12
        })
    );
    assert_eq!(q.push(due(4, &[1], 1, 0, 5), 6), Err(Refusal::Expired));
    q.push(req(5, &[1; 4], 6, 0), 0).unwrap();
    // 10 + 10 = 20: at the limit is allowed.
    q.push(req(6, &[1; 2], 8, 0), 0).unwrap();
    assert_eq!(
        q.push(req(7, &[1], 1, 0), 0),
        Err(Refusal::QueueFull { limit: 2 })
    );
    q.pop(0).unwrap();
    assert_eq!(
        q.push(req(8, &[1; 4], 7, 0), 0),
        Err(Refusal::TooManyTokens {
            queued: 10,
            limit: 20
        })
    );
    q.push(req(9, &[1; 4], 6, 0), 0).unwrap();
    assert_eq!((q.len(), q.tokens()), (2, 20));
    assert!(
        q.take_expired().is_empty(),
        "a refused request is not set aside"
    );
}

#[test]
fn a_request_of_exactly_the_most_tokens_is_let_in() {
    let mut q = Queue::new(QueueConfig {
        max_request_tokens: 12,
        ..QueueConfig::UNBOUNDED
    });
    // 5 + 7 = 12: at the limit is allowed; 5 + 8 = 13 is too large.
    assert_eq!(q.push(req(1, &[1; 5], 7, 0), 0), Ok(()));
    assert_eq!(
        q.push(req(2, &[1; 5], 8, 0), 0),
        Err(Refusal::TooLarge {
            tokens: 13,
            limit: 12
        })
    );
    assert_eq!((q.len(), q.tokens()), (1, 12));
}

#[test]
fn the_rules_are_checked_in_their_order() {
    let mut q = Queue::new(QueueConfig {
        max_requests: 0,
        max_tokens: 0,
        max_request_tokens: 4,
        lifo_above: None,
    });
    // Empty and too large: Invalid comes first.
    assert_eq!(q.push(req(1, &[], 9, 0), 10), Err(Refusal::Invalid));
    // Too large and expired: TooLarge.
    assert!(matches!(
        q.push(due(2, &[1; 9], 1, 0, 5), 10),
        Err(Refusal::TooLarge { .. })
    ));
    // Expired and the queue full: Expired.
    assert_eq!(q.push(due(3, &[1], 1, 0, 5), 10), Err(Refusal::Expired));
    // Full and over the tokens: QueueFull.
    assert_eq!(
        q.push(req(4, &[1], 1, 0), 10),
        Err(Refusal::QueueFull { limit: 0 })
    );
}

#[test]
fn the_statuses_are_rfc_9110s() {
    assert_eq!(Refusal::Invalid.status(), 400);
    assert_eq!(
        Refusal::TooLarge {
            tokens: 2,
            limit: 1
        }
        .status(),
        413
    );
    assert_eq!(Refusal::Expired.status(), 503);
    assert_eq!(Refusal::QueueFull { limit: 1 }.status(), 503);
    assert_eq!(
        Refusal::TooManyTokens {
            queued: 1,
            limit: 1
        }
        .status(),
        503
    );
}

#[test]
fn an_expired_request_never_leaves_by_pop() {
    let mut q = Queue::new(QueueConfig::UNBOUNDED);
    q.push(due(1, &[1], 1, 0, 10), 0).unwrap();
    q.push(req(2, &[1], 1, 0), 0).unwrap();
    q.push(due(3, &[1], 1, 0, 50), 0).unwrap();
    assert_eq!(q.tokens(), 6);
    assert_eq!(q.pop(20).map(|r| r.id), Some(2), "1 expired at 11");
    assert_eq!(ids(&q.take_expired()), [1]);
    assert_eq!(q.tokens(), 2);
    assert_eq!(q.pop(60), None, "3 expired at 51");
    assert_eq!(ids(&q.take_expired()), [3]);
    assert!(q.take_expired().is_empty(), "handed over once");
    assert_eq!(q.tokens(), 0);
}

#[test]
fn expire_sets_aside_every_expired_request_in_order_of_arrival() {
    let mut q = Queue::new(QueueConfig::UNBOUNDED);
    q.push(due(1, &[1], 1, 0, 30), 0).unwrap();
    q.push(req(2, &[1], 1, 1), 1).unwrap();
    q.push(due(3, &[1], 1, 2, 10), 2).unwrap();
    q.push(due(4, &[1], 1, 3, 99), 3).unwrap();
    q.expire(31);
    assert_eq!(q.len(), 2);
    assert_eq!(ids(&q.take_expired()), [1, 3]);
    assert_eq!(
        q.peek(100).map(|r| r.id),
        Some(2),
        "4 expires while peeking"
    );
    assert_eq!(ids(&q.take_expired()), [4]);
}

#[test]
fn a_queue_of_expired_requests_does_not_refuse_a_live_one() {
    let mut q = Queue::new(holding(2));
    q.push(due(1, &[1], 1, 0, 10), 0).unwrap();
    q.push(due(2, &[1], 1, 0, 10), 0).unwrap();
    assert_eq!(
        q.push(req(3, &[1], 1, 5), 5),
        Err(Refusal::QueueFull { limit: 2 })
    );
    q.push(req(4, &[1], 1, 11), 11).unwrap();
    assert_eq!(ids(&q.take_expired()), [1, 2]);
    assert_eq!(q.pop(11).map(|r| r.id), Some(4));
}

#[test]
#[ignore = "the stretch: LIFO under overload"]
fn under_overload_the_newest_goes_first() {
    let mut q = Queue::new(QueueConfig {
        lifo_above: Some(2),
        ..QueueConfig::UNBOUNDED
    });
    for id in 1..=4 {
        q.push(req(id, &[1], 1, id), id).unwrap();
    }
    assert_eq!(q.peek(10).map(|r| r.id), Some(4));
    assert_eq!(q.oldest().map(|r| r.id), Some(1));
    let order: Vec<u64> = std::iter::from_fn(|| q.pop(10).map(|r| r.id)).collect();
    // 4 and 3 while more than 2 wait, then first in first out again.
    assert_eq!(order, [4, 3, 1, 2]);
}
