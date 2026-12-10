//! Milestone 1: the training loop. `cargo test --test m1_training`

mod common;

use common::bits;
use grad_average::model::{PARAMS, add_gradient, evaluate};
use grad_average::rng::Rng;
use grad_average::{
    Config, DataSet, Sgd, State, Trainer, batch_gradient, batch_positions, batches_in_epoch,
    epoch_order, fingerprint, gradient_sum, take_batches,
};

#[test]
fn sgd_with_momentum_is_torchs_rule() {
    let sgd = Sgd {
        lr: 0.1,
        momentum: 0.9,
    };
    let mut p = vec![1.0_f32, -2.0, 0.3];
    let mut v = vec![0.0_f32, 0.5, -0.25];
    let g = [0.5_f32, 1.0, 0.7];
    sgd.step(&mut p, &mut v, &g);
    // v = 0.9·v + g, then p = p − 0.1·v, each in f32 as written.
    let v1 = [
        0.9_f32 * 0.0 + 0.5,
        0.9_f32 * 0.5 + 1.0,
        0.9_f32 * -0.25 + 0.7,
    ];
    let p1 = [
        1.0_f32 - 0.1 * v1[0],
        -2.0_f32 - 0.1 * v1[1],
        0.3_f32 - 0.1 * v1[2],
    ];
    assert_eq!(bits(&v), bits(&v1), "the velocity after one step");
    assert_eq!(bits(&p), bits(&p1), "the weights after one step");
    sgd.step(&mut p, &mut v, &g);
    let v2: Vec<f32> = (0..3).map(|k| 0.9 * v1[k] + g[k]).collect();
    let p2: Vec<f32> = (0..3).map(|k| p1[k] - 0.1 * v2[k]).collect();
    assert_eq!(bits(&v), bits(&v2), "the velocity remembers the last step");
    assert_eq!(bits(&p), bits(&p2));
}

#[test]
fn sgd_without_momentum_is_plain_sgd() {
    let sgd = Sgd {
        lr: 0.5,
        momentum: 0.0,
    };
    let mut p = vec![1.0_f32, 2.0];
    let mut v = vec![0.0_f32; 2];
    sgd.step(&mut p, &mut v, &[0.25, -1.0]);
    sgd.step(&mut p, &mut v, &[0.25, -1.0]);
    assert_eq!(p, [0.75, 3.0]);
}

#[test]
fn every_epoch_has_its_own_order_from_seed_plus_epoch() {
    assert_eq!(epoch_order(10, 5, 0), Rng::new(5).permutation(10));
    assert_eq!(epoch_order(10, 5, 3), Rng::new(8).permutation(10));
    assert_eq!(
        epoch_order(10, 5, 3),
        epoch_order(10, 5, 3),
        "the same epoch, the same order"
    );
    assert_ne!(
        epoch_order(100, 5, 0),
        epoch_order(100, 5, 1),
        "a new epoch, a new order"
    );
    // The seed and the epoch add with wrapping, as u64s.
    assert_eq!(epoch_order(10, u64::MAX, 2), Rng::new(1).permutation(10));
}

#[test]
fn an_epoch_has_its_batches_and_the_last_is_short_unless_dropped() {
    assert_eq!(batches_in_epoch(100, 32, false), 4);
    assert_eq!(batches_in_epoch(100, 32, true), 3);
    assert_eq!(
        batches_in_epoch(96, 32, false),
        3,
        "exactly divided: no short batch"
    );
    assert_eq!(batches_in_epoch(96, 32, true), 3);
    assert_eq!(batches_in_epoch(31, 32, false), 1);
    assert_eq!(batches_in_epoch(31, 32, true), 0);
    assert_eq!(batch_positions(100, 32, 0), 0..32);
    assert_eq!(batch_positions(100, 32, 2), 64..96);
    assert_eq!(batch_positions(100, 32, 3), 96..100, "the short last batch");
    assert_eq!(batch_positions(96, 32, 2), 64..96);
}

fn config(batch: usize) -> Config {
    Config {
        batch,
        ..Config::DEFAULT
    }
}

#[test]
fn batches_walk_through_an_epoch_into_the_next() {
    let c = config(32);
    let mut state = State::new(&c);
    let order = |e: u64| epoch_order(100, 0, e);
    let mut seen = Vec::new();
    for (k, size) in [32, 32, 32, 4].into_iter().enumerate() {
        assert_eq!((state.epoch, state.next), (0, k as u64), "before batch {k}");
        let batch = take_batches(&mut state, &c, 100, &order);
        assert_eq!(batch.len(), size, "batch {k} of 100 in 32s");
        seen.extend(batch);
    }
    assert_eq!(seen, order(0), "epoch 0 is its order, batch after batch");
    assert_eq!(
        (state.epoch, state.next),
        (1, 0),
        "after the last batch of epoch 0, the state points at epoch 1's first"
    );
    let batch = take_batches(&mut state, &c, 100, &order);
    assert_eq!(batch, order(1)[..32], "epoch 1 has its own order");
    assert_eq!((state.epoch, state.next), (1, 1));
}

#[test]
fn a_dropped_last_batch_is_never_taken() {
    let c = Config {
        drop_last: true,
        ..config(32)
    };
    let mut state = State::new(&c);
    let order = |e: u64| epoch_order(100, 0, e);
    for _ in 0..3 {
        assert_eq!(take_batches(&mut state, &c, 100, &order).len(), 32);
    }
    assert_eq!((state.epoch, state.next), (1, 0));
    assert_eq!(take_batches(&mut state, &c, 100, &order), order(1)[..32]);
}

#[test]
fn micro_batches_of_a_step_run_across_the_end_of_an_epoch() {
    let c = Config {
        accumulate: 3,
        ..config(32)
    };
    let mut state = State::new(&c);
    state.next = 2;
    let order = |e: u64| epoch_order(100, 0, e);
    let batch = take_batches(&mut state, &c, 100, &order);
    let mut want = order(0)[64..100].to_vec();
    want.extend_from_slice(&order(1)[..32]);
    assert_eq!(
        batch, want,
        "batches 2 and 3 of epoch 0, then batch 0 of epoch 1"
    );
    assert_eq!((state.epoch, state.next), (1, 1));
}

#[test]
#[should_panic]
fn an_epoch_without_a_batch_cannot_be_trained() {
    let c = Config {
        drop_last: true,
        ..config(32)
    };
    let mut state = State::new(&c);
    take_batches(&mut state, &c, 31, &|e| epoch_order(31, 0, e));
}

#[test]
fn a_gradient_sum_is_the_running_sum_in_the_order_given() {
    let data = DataSet::new(64);
    let params = State::new(&Config::DEFAULT).params;
    let tickets = [5, 17, 3, 60, 41, 0, 22];
    let mut want = vec![0.0_f32; PARAMS];
    let mut loss = 0.0_f32;
    for &i in &tickets {
        loss += add_gradient(&params, &data, i, &mut want);
    }
    let g = gradient_sum(&params, &data, &tickets);
    assert_eq!(bits(&g.sum), bits(&want));
    assert_eq!(g.count, 7);
    assert_eq!(g.loss_sum.to_bits(), loss.to_bits());
    let empty = gradient_sum(&params, &data, &[]);
    assert_eq!((empty.count, empty.loss_sum), (0, 0.0));
    assert!(empty.sum.iter().all(|&x| x == 0.0) && empty.sum.len() == PARAMS);
}

#[test]
fn a_batch_gradient_adds_its_parts_in_order_then_divides_once() {
    let data = DataSet::new(64);
    let params = State::new(&Config::DEFAULT).params;
    let parts: [&[usize]; 3] = [&[1, 4, 7, 10], &[2, 5, 8], &[3, 6, 9, 11, 12, 13]];
    let sums: Vec<_> = parts
        .iter()
        .map(|p| gradient_sum(&params, &data, p))
        .collect();
    let want: Vec<f32> = (0..PARAMS)
        .map(|k| (sums[0].sum[k] + sums[1].sum[k] + sums[2].sum[k]) / 13.0)
        .collect();
    let loss = (sums[0].loss_sum + sums[1].loss_sum + sums[2].loss_sum) / 13.0;
    let (grad, mean_loss) = batch_gradient(&params, &data, &parts);
    assert_eq!(
        bits(&grad),
        bits(&want),
        "parts of 4, 3 and 6 added in order, then ÷ 13"
    );
    assert_eq!(mean_loss.to_bits(), loss.to_bits(), "the loss likewise");
    // One part is one running sum over all the tickets.
    let all: Vec<usize> = (1..14).collect();
    let one = gradient_sum(&params, &data, &all);
    let (grad, _) = batch_gradient(&params, &data, &[&all]);
    let want: Vec<f32> = one.sum.iter().map(|s| s / 13.0).collect();
    assert_eq!(bits(&grad), bits(&want));
}

/// One step done by hand from the pieces, to compare with `Trainer::step`.
fn step_by_hand(c: &Config, state: &mut State, data: &DataSet) -> f32 {
    let n = data.len();
    let batch = take_batches(state, c, n, &|e| epoch_order(n, c.seed, e));
    let parts: Vec<Vec<usize>> = (0..c.parts)
        .map(|p| batch.iter().skip(p).step_by(c.parts).copied().collect())
        .collect();
    let refs: Vec<&[usize]> = parts.iter().map(Vec::as_slice).collect();
    let (g, loss) = batch_gradient(&state.params, data, &refs);
    Sgd::of(c).step(&mut state.params, &mut state.velocity, &g);
    state.step += 1;
    loss
}

#[test]
fn a_step_takes_a_batch_cuts_it_in_strided_parts_and_updates() {
    let data = DataSet::new(100);
    for parts in [1, 2, 3] {
        let c = Config {
            parts,
            seed: 9,
            ..config(24)
        };
        let mut trainer = Trainer::new(c);
        let mut state = State::new(&c);
        for k in 0..6 {
            let want = step_by_hand(&c, &mut state, &data);
            let loss = trainer.step(&data);
            assert_eq!(
                loss.to_bits(),
                want.to_bits(),
                "the loss of step {k}, {parts} parts"
            );
            assert_eq!(
                trainer.state, state,
                "the state after step {k}, {parts} parts"
            );
        }
    }
}

#[test]
fn a_short_last_batch_is_divided_by_its_own_size() {
    let data = DataSet::new(100);
    let c = config(32);
    let mut trainer = Trainer::new(c);
    trainer.run(&data, 3);
    let before = trainer.state.clone();
    trainer.step(&data);
    let last = &epoch_order(100, 0, 0)[96..];
    let sum = gradient_sum(&before.params, &data, last);
    let mut params = before.params.clone();
    let mut velocity = before.velocity.clone();
    let g: Vec<f32> = sum.sum.iter().map(|s| s / 4.0).collect();
    Sgd::of(&c).step(&mut params, &mut velocity, &g);
    assert_eq!(
        fingerprint(&trainer.state.params),
        fingerprint(&params),
        "the fourth batch has 4 tickets: its sum ÷ 4, not ÷ 32"
    );
    assert_eq!(
        (trainer.state.epoch, trainer.state.next, trainer.state.step),
        (1, 0, 4)
    );
}

#[test]
fn the_loss_falls() {
    let data = DataSet::new(1024);
    let mut trainer = Trainer::new(config(32));
    let (before, right_before) = evaluate(&trainer.state.params, &data);
    let losses = trainer.run(&data, 96);
    let (after, right_after) = evaluate(&trainer.state.params, &data);
    let first: f32 = losses[..32].iter().sum::<f32>() / 32.0;
    let last: f32 = losses[64..].iter().sum::<f32>() / 32.0;
    assert!(
        last < 0.7 * first,
        "mean loss of epoch 0 {first}, of epoch 2 {last}"
    );
    assert!(
        after < 0.6 * before,
        "loss on all tickets {before} → {after}"
    );
    assert!(
        right_after > right_before + 0.2,
        "right {right_before} → {right_after}"
    );
    assert_eq!((trainer.state.epoch, trainer.state.step), (3, 96));
}

#[test]
fn the_weights_after_k_steps_are_fixed_to_the_bit() {
    // Everything above, put together. These fingerprints are the
    // reference's; with every rule of src/train.rs kept, yours are the
    // same on any machine.
    let data = DataSet::new(512);
    let mut a = Trainer::new(config(32));
    a.run(&data, 20);
    let mut b = Trainer::new(Config {
        seed: 7,
        init_seed: 3,
        parts: 3,
        drop_last: true,
        lr: 0.1,
        momentum: 0.5,
        ..config(24)
    });
    b.run(&data, 30);
    assert_eq!(
        [
            format!("{:016x}", fingerprint(&a.state.params)),
            format!("{:016x}", fingerprint(&b.state.params)),
        ],
        ["b9598c194e61efbe", "e3d8d1b2c532121e"],
        "seed 0, batch 32, 20 steps; seed 7, batch 24 in 3 parts, drop_last, 30 steps"
    );
    assert_eq!(
        (b.state.epoch, b.state.next),
        (1, 9),
        "21 batches of 24 an epoch"
    );
}
