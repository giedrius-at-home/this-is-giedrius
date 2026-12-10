//! Milestone 6: continuous batching.
//!
//! Run with `cargo test --test m6_continuous`.
//!
//! For stated requests the tests fix what every step does: who is
//! prefilled, who decodes, who is preempted and who finishes, with the
//! lesson's six answers on three slots among them. Whatever the batch,
//! every sequence's tokens are a solo run's; no request is overtaken by a
//! later, smaller one; an expired request is never computed.

mod common;

use batch_server::model::{Macs, Model, SplitMix64};
use batch_server::{
    BlockPool, Mode, Queue, QueueConfig, Refusal, Request, SchedConfig, Scheduler, Step,
};
use common::{due, prompt, req, solo};

fn scheduler(mode: Mode, max_seqs: usize, blocks: usize, block_size: usize) -> Scheduler {
    Scheduler::new(
        SchedConfig { mode, max_seqs },
        BlockPool::new(blocks, block_size),
        Queue::new(QueueConfig::UNBOUNDED),
    )
}

/// Steps until idle (at most 10 000), at time 0.
fn run(s: &mut Scheduler, model: &Model) -> Vec<Step> {
    let mut steps = Vec::new();
    while !s.is_idle() {
        assert!(steps.len() < 10_000, "the scheduler never becomes idle");
        steps.push(s.step(model, 0, &mut Macs::default()));
    }
    steps
}

/// Every finished sequence's tokens against a solo run.
fn check_solo(model: &Model, steps: &[Step], want: usize) {
    let finished: Vec<_> = steps.iter().flat_map(|s| &s.finished).collect();
    assert_eq!(finished.len(), want, "every request finishes once");
    for f in finished {
        assert_eq!(
            f.tokens,
            solo(model, &f.request.prompt, f.request.max_new),
            "request {} differs from its solo run",
            f.request.id
        );
    }
}

/// The lesson's six answers, A to F, of 6, 2, 7, 3, 8 and 2 tokens.
fn lesson_six() -> Vec<Request> {
    [6, 2, 7, 3, 8, 2]
        .iter()
        .enumerate()
        .map(|(i, n)| req(i as u64 + 1, &[i as u32, 30], *n, 0))
        .collect()
}

fn idle(steps: &[Step], slots: usize) -> usize {
    steps.iter().map(|s| slots - s.computed()).sum()
}

#[test]
fn the_lessons_six_answers_batched_continuously() {
    let model = Model::new();
    let mut s = scheduler(Mode::Continuous, 3, 64, 4);
    for r in lesson_six() {
        s.submit(r, 0).unwrap();
    }
    let steps = run(&mut s, &model);
    let composition: Vec<(Vec<u64>, Vec<u64>)> = steps
        .iter()
        .map(|s| (s.prefill.clone(), s.decode.clone()))
        .collect();
    let mut want: Vec<(Vec<u64>, Vec<u64>)> = vec![
        (vec![1, 2, 3], vec![]),
        (vec![], vec![1, 2, 3]),
        (vec![4], vec![1, 3]),
        (vec![], vec![1, 3, 4]),
        (vec![], vec![1, 3, 4]),
        (vec![5], vec![1, 3]),
        (vec![6], vec![3, 5]),
        (vec![], vec![5, 6]),
    ];
    want.extend((9..=13).map(|_| (vec![], vec![5])));
    assert_eq!(composition, want);
    let finish: Vec<(u64, u64)> = steps
        .iter()
        .flat_map(|s| s.finished.iter().map(|f| (f.request.id, f.step)))
        .collect();
    assert_eq!(finish, [(2, 2), (4, 5), (1, 6), (3, 7), (6, 8), (5, 13)]);
    assert_eq!(
        steps.iter().map(|s| s.number).collect::<Vec<_>>(),
        (1..=13).collect::<Vec<_>>()
    );
    assert_eq!(s.steps(), 13);
    assert_eq!(idle(&steps, 3), 11);
    check_solo(&model, &steps, 6);
    assert_eq!(s.pool().used_blocks(), 0, "every block is back");
}

#[test]
fn the_lessons_six_answers_batched_statically() {
    let model = Model::new();
    let mut s = scheduler(Mode::Static, 3, 64, 4);
    for r in lesson_six() {
        s.submit(r, 0).unwrap();
    }
    let steps = run(&mut s, &model);
    // A, B and C until C's 7th token; then D, E and F until E's 8th.
    assert_eq!(steps.len(), 15);
    assert_eq!(steps[0].prefill, [1, 2, 3]);
    assert_eq!(steps[6].decode, [3]);
    assert_eq!(
        steps[7].prefill,
        [4, 5, 6],
        "the second batch starts at step 8"
    );
    assert!(steps[1..7].iter().all(|s| s.prefill.is_empty()));
    assert_eq!(idle(&steps, 3), 17);
    check_solo(&model, &steps, 6);
}

#[test]
fn a_request_of_one_token_is_one_prefill() {
    let model = Model::new();
    let mut s = scheduler(Mode::Continuous, 2, 8, 4);
    s.submit(req(7, &[5, 6, 7], 1, 0), 0).unwrap();
    let step = s.step(&model, 0, &mut Macs::default());
    assert_eq!((step.number, step.prefill.clone()), (1, vec![7]));
    assert_eq!(step.finished.len(), 1);
    assert_eq!(step.tokens, [(7, step.finished[0].tokens[0])]);
    assert!(s.is_idle());
    let nothing = s.step(&model, 0, &mut Macs::default());
    assert_eq!(
        nothing.number, 0,
        "a step that computes nothing is not counted"
    );
    assert_eq!(nothing.computed(), 0);
    assert_eq!(s.steps(), 1);
}

#[test]
fn the_last_admitted_is_preempted_and_recomputed() {
    // Six blocks of 4. Three prompts of 4 take a block each; at step 2
    // each needs a second; at step 6 each needs a third, and there is
    // none: 3, admitted last, gives its two back and waits, first in line.
    let model = Model::new();
    let mut s = scheduler(Mode::Continuous, 3, 6, 4);
    for id in 1..=3 {
        s.submit(req(id, &[id as u32; 4], 8, 0), 0).unwrap();
    }
    let steps = run(&mut s, &model);
    assert_eq!(steps[0].prefill, [1, 2, 3]);
    assert_eq!(steps[1].blocks_used, 6);
    assert!(steps[..5].iter().all(|s| s.preempted.is_empty()));
    assert_eq!(steps[5].preempted, [3]);
    assert_eq!(steps[5].decode, [1, 2]);
    assert_eq!(s.pool().used_blocks(), 0);
    // 1 and 2 finish at step 8; 3 is recomputed from its prompt and its 5
    // tokens at step 9 and finishes at step 11.
    assert!(steps[6..8].iter().all(|s| s.prefill.is_empty()));
    assert_eq!(steps[8].prefill, [3]);
    let finish: Vec<(u64, u64)> = steps
        .iter()
        .flat_map(|s| s.finished.iter().map(|f| (f.request.id, f.step)))
        .collect();
    assert_eq!(finish, [(1, 8), (2, 8), (3, 11)]);
    check_solo(&model, &steps, 3);
}

#[test]
fn a_preempted_sequence_comes_back_before_the_queue() {
    // The preemption above, with a fourth request waiting from the start
    // behind the three, on three slots. 3 is preempted at step 6; at
    // steps 7 and 8 no block is free, for 3 or for 4. At step 9, with 1
    // and 2 gone, 3 comes back first and 4 after it, though 4 waited all
    // along and needs one block where 3 needs three.
    let model = Model::new();
    let mut s = scheduler(Mode::Continuous, 3, 6, 4);
    for id in 1..=3 {
        s.submit(req(id, &[id as u32; 4], 8, 0), 0).unwrap();
    }
    s.submit(req(4, &[9], 2, 0), 0).unwrap();
    let steps = run(&mut s, &model);
    assert_eq!(steps[0].prefill, [1, 2, 3]);
    assert_eq!(steps[5].preempted, [3]);
    assert!(steps[6..8].iter().all(|s| s.prefill.is_empty()));
    assert_eq!(steps[8].prefill, [3, 4], "the preempted one first");
    let finish: Vec<(u64, u64)> = steps
        .iter()
        .flat_map(|s| s.finished.iter().map(|f| (f.request.id, f.step)))
        .collect();
    assert_eq!(finish, [(1, 8), (2, 8), (4, 10), (3, 11)]);
    check_solo(&model, &steps, 4);
}

#[test]
fn submit_checks_invalid_before_too_large() {
    // In the queue's order (milestone 4): an empty request is Invalid
    // however large; a request too large for the pool is TooLarge even
    // when it has expired too; then the queue's own rules.
    let mut s = scheduler(Mode::Continuous, 2, 2, 4);
    assert_eq!(s.submit(req(1, &[], 100, 0), 0), Err(Refusal::Invalid));
    assert_eq!(s.submit(req(2, &[1; 50], 0, 0), 0), Err(Refusal::Invalid));
    assert_eq!(
        s.submit(due(3, &[1; 9], 1, 0, 5), 10),
        Err(Refusal::TooLarge {
            tokens: 10,
            limit: 8
        })
    );
    assert_eq!(
        s.submit(due(4, &[1; 3], 1, 0, 5), 10),
        Err(Refusal::Expired)
    );
    assert_eq!(s.waiting(), 0);
}

#[test]
fn a_later_smaller_request_never_jumps_the_line() {
    // Four blocks of 4. 1 holds two blocks and grows to three; 2 needs
    // three for its prompt of 9 and must wait; 3, 4 and 5 need one each
    // and would fit at once, but may not pass 2.
    let model = Model::new();
    let mut s = scheduler(Mode::Continuous, 4, 4, 4);
    s.submit(req(1, &[1; 8], 5, 0), 0).unwrap();
    s.submit(req(2, &[2; 9], 2, 0), 0).unwrap();
    for id in 3..=5 {
        s.submit(req(id, &[id as u32], 2, 0), 0).unwrap();
    }
    let steps = run(&mut s, &model);
    let first = |id: u64| {
        steps
            .iter()
            .position(|s| s.prefill.contains(&id))
            .expect("every request is prefilled")
    };
    assert_eq!(first(1), 0);
    assert_eq!(first(2), 5, "2 starts when 1 has finished at step 5");
    for id in 3..=5 {
        assert!(first(id) >= first(2), "{id} was admitted before 2");
    }
    assert_eq!(
        steps[5].prefill,
        [2, 3],
        "with 2 in, 3 fits in the last block"
    );
    check_solo(&model, &steps, 5);
}

#[test]
fn an_expired_request_is_never_computed() {
    let model = Model::new();
    let mut s = scheduler(Mode::Continuous, 1, 16, 4);
    s.submit(req(1, &[1, 2], 3, 0), 0).unwrap();
    s.submit(due(2, &[3, 4], 3, 0, 5), 0).unwrap();
    s.submit(req(3, &[5, 6], 2, 0), 0).unwrap();
    let mut steps = Vec::new();
    for now in [0, 10, 20, 30, 40, 50] {
        steps.push(s.step(&model, now, &mut Macs::default()));
    }
    assert!(s.is_idle());
    let expired: Vec<u64> = steps
        .iter()
        .flat_map(|s| &s.expired)
        .map(|r| r.id)
        .collect();
    assert_eq!(expired, [2]);
    assert_eq!(
        steps[1].expired.len(),
        1,
        "set aside at the first step after its deadline"
    );
    assert!(
        steps
            .iter()
            .all(|s| !s.prefill.contains(&2) && !s.decode.contains(&2))
    );
    assert_eq!(steps[3].prefill, [3]);
    check_solo(&model, &steps, 2);
}

#[test]
fn a_request_that_could_never_run_is_refused() {
    let mut s = scheduler(Mode::Continuous, 2, 2, 4);
    assert_eq!(
        s.submit(req(1, &[1; 5], 4, 0), 0),
        Err(Refusal::TooLarge {
            tokens: 9,
            limit: 8
        })
    );
    assert_eq!(s.submit(req(2, &[1; 5], 3, 0), 0), Ok(()));
    let mut big = scheduler(Mode::Continuous, 2, 100, 16);
    assert_eq!(
        big.submit(req(3, &[1; 1_000], 25, 0), 0),
        Err(Refusal::TooLarge {
            tokens: 1_025,
            limit: 1_024
        }),
        "MAX_CONTEXT is the limit when the pool is larger"
    );
    assert_eq!(s.submit(req(4, &[], 2, 0), 0), Err(Refusal::Invalid));
}

#[test]
fn a_mix_arriving_over_time_gives_every_solo_answer() {
    // Twelve requests of every size arriving over the first 30 steps into
    // a pool too small for all of them at their longest: admissions,
    // retirements and preemptions all happen, and none may change a token.
    let model = Model::new();
    let mut rng = SplitMix64::new(17);
    let mut arrivals: Vec<(u64, Request)> = (1..=12)
        .map(|id| {
            let len = rng.range(1, 9) as usize;
            let p = prompt(&mut rng, len);
            let n = rng.range(1, 18) as usize;
            (rng.range(0, 30), req(id, &p, n, 0))
        })
        .collect();
    arrivals.sort_by_key(|(at, r)| (*at, r.id));
    for (mode, slots) in [
        (Mode::Continuous, 4),
        (Mode::Static, 3),
        (Mode::Continuous, 1),
    ] {
        let mut s = scheduler(mode, slots, 12, 3);
        let mut steps = Vec::new();
        let mut next = 0;
        for at in 0..10_000_u64 {
            while next < arrivals.len() && arrivals[next].0 <= at {
                s.submit(arrivals[next].1.clone(), 0).unwrap();
                next += 1;
            }
            if next == arrivals.len() && s.is_idle() {
                break;
            }
            let step = s.step(&model, 0, &mut Macs::default());
            assert!(step.computed() <= slots);
            assert!(step.blocks_used <= 12);
            steps.push(step);
        }
        check_solo(&model, &steps, 12);
        assert_eq!(s.pool().used_blocks(), 0);
        if mode == Mode::Continuous && slots == 4 {
            assert!(
                steps.iter().any(|s| !s.preempted.is_empty()),
                "the pool was meant to run out"
            );
        }
    }
}
