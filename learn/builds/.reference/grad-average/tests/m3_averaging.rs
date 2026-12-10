//! Milestone 3: gradient averaging in one process.
//! `cargo test --test m3_averaging`

mod common;

use common::bits;
use grad_average::{
    Config, DataSet, Gradient, Replica, Sgd, State, Trainer, Weighting, average, batch_gradient,
    data_parallel_step, epoch_order, fingerprint, gradient_sum, largest_difference, mean_loss,
    take_batches,
};

fn grad(values: &[f32], count: usize, loss_sum: f32) -> Gradient {
    Gradient {
        sum: values.to_vec(),
        count,
        loss_sum,
    }
}

#[test]
fn the_lessons_four_shards_weighted_and_plain() {
    // Shards of 100, 100, 100 and 20 tickets whose means are 0.4, 0.4, 0.4
    // and 1.6: their sums are 40, 40, 40 and 32.
    let grads = [
        grad(&[40.0], 100, 0.0),
        grad(&[40.0], 100, 0.0),
        grad(&[40.0], 100, 0.0),
        grad(&[32.0], 20, 0.0),
    ];
    let whole = average(&grads, Weighting::ByCount);
    assert_eq!(whole, [152.0_f32 / 320.0], "(120 + 32) ÷ 320 = 0.475");
    let plain = average(&grads, Weighting::Plain);
    let want = (40.0_f32 / 100.0 + 40.0 / 100.0 + 40.0 / 100.0 + 32.0 / 20.0) / 4.0;
    assert_eq!(plain, [want], "(0.4 + 0.4 + 0.4 + 1.6) ÷ 4 = 0.7");
    assert!(
        (plain[0] / whole[0] - 1.0 - 0.4737).abs() < 1e-3,
        "47% too large"
    );
}

#[test]
fn weighted_sums_are_added_in_replica_order() {
    // 1 + 10⁸ is 10⁸ in f32, so the order shows: ((1 + 10⁸) − 10⁸) = 0,
    // where (1 + (10⁸ − 10⁸)) would be 1.
    let grads = [
        grad(&[1.0, 3.0], 1, 0.5),
        grad(&[1e8, 0.0], 1, 0.25),
        grad(&[-1e8, 0.0], 1, 0.75),
    ];
    assert_eq!(average(&grads, Weighting::ByCount), [0.0, 1.0]);
    assert_eq!(mean_loss(&grads), (0.5_f32 + 0.25 + 0.75) / 3.0);
    let reversed = [grads[2].clone(), grads[1].clone(), grads[0].clone()];
    assert_eq!(average(&reversed, Weighting::ByCount), [1.0 / 3.0, 1.0]);
}

#[test]
fn plain_means_are_added_in_replica_order_then_divided_by_r() {
    let grads = [
        grad(&[2.0], 2, 0.0),
        grad(&[3e8], 3, 0.0),
        grad(&[-1e8], 1, 0.0),
    ];
    // 1 + 10⁸ − 10⁸ in that order is 0; ÷ 3.
    assert_eq!(average(&grads, Weighting::Plain), [0.0]);
    let loss = [grad(&[0.0], 4, 2.0), grad(&[0.0], 1, 3.0)];
    assert_eq!(
        mean_loss(&loss),
        1.0,
        "the loss is weighted by count: 5 ÷ 5"
    );
}

#[test]
#[should_panic]
fn a_replica_with_no_tickets_has_no_plain_mean() {
    average(
        &[grad(&[1.0], 1, 0.0), grad(&[0.0], 0, 0.0)],
        Weighting::Plain,
    );
}

#[test]
fn a_replica_computes_its_gradient_with_its_own_weights() {
    let data = DataSet::new(64);
    let state = State::new(&Config::DEFAULT);
    let replica = Replica::from_state(&state);
    assert_eq!(replica.params, state.params);
    assert_eq!(replica.velocity, state.velocity);
    let shard = [9, 2, 40];
    assert_eq!(
        replica.gradient(&data, &shard),
        gradient_sum(&state.params, &data, &shard)
    );
}

/// R replicas of batch b against one process of batch R·b summed in R
/// parts: the same bits, step after step.
fn replicas_against_one_process(ranks: usize, b: usize, steps: usize) {
    let data = DataSet::new(256);
    let c = Config {
        batch: ranks * b,
        parts: ranks,
        seed: 4,
        ..Config::DEFAULT
    };
    let mut one = Trainer::new(c);
    let mut replicas = vec![Replica::from_state(&one.state); ranks];
    for step in 0..steps {
        // The batch the trainer is about to take, cut as it cuts it.
        let mut peek = one.state.clone();
        let batch = take_batches(&mut peek, &c, data.len(), &|e| {
            epoch_order(data.len(), c.seed, e)
        });
        let shards: Vec<Vec<usize>> = (0..ranks)
            .map(|r| batch.iter().skip(r).step_by(ranks).copied().collect())
            .collect();
        let refs: Vec<&[usize]> = shards.iter().map(Vec::as_slice).collect();
        let loss = data_parallel_step(
            &mut replicas,
            &data,
            &refs,
            Weighting::ByCount,
            &Sgd::of(&c),
        );
        let want = one.step(&data);
        assert_eq!(loss.to_bits(), want.to_bits(), "the loss of step {step}");
        for (r, replica) in replicas.iter().enumerate() {
            assert_eq!(
                bits(&replica.params),
                bits(&one.state.params),
                "{ranks} replicas: replica {r}'s weights after step {step}"
            );
            assert_eq!(
                bits(&replica.velocity),
                bits(&one.state.velocity),
                "its momentum"
            );
        }
    }
}

#[test]
fn four_replicas_are_one_process_with_four_times_the_batch() {
    replicas_against_one_process(4, 8, 12);
}

#[test]
fn any_number_of_replicas_is_one_process_with_that_batch() {
    // Keep the case of 3: of all the cases here, it alone catches a sum
    // divided by its replica's count before the sums are added. With 1
    // replica there is nothing to add, and with 4 replicas of 8 every
    // division is by a power of two, which is exact, so dividing early
    // gives the same bits; shards of 5 do not.
    replicas_against_one_process(1, 16, 4);
    replicas_against_one_process(3, 5, 8);
}

#[test]
fn unequal_shards_need_weighting() {
    let data = DataSet::new(256);
    let c = Config::DEFAULT;
    let state = State::new(&c);
    let order = epoch_order(256, 0, 0);
    let shards: [&[usize]; 4] = [&order[..16], &order[16..24], &order[24..28], &order[28..32]];
    let step_with = |w: Weighting| {
        let mut replicas = vec![Replica::from_state(&state); 4];
        for _ in 0..5 {
            data_parallel_step(&mut replicas, &data, &shards, w, &Sgd::of(&c));
        }
        replicas
    };
    let weighted = step_with(Weighting::ByCount);
    let plain = step_with(Weighting::Plain);
    // Weighted by count: one process with the batch in those four parts.
    let mut params = state.params.clone();
    let mut velocity = state.velocity.clone();
    for _ in 0..5 {
        let (g, _) = batch_gradient(&params, &data, &shards);
        Sgd::of(&c).step(&mut params, &mut velocity, &g);
    }
    for r in &weighted {
        assert_eq!(
            fingerprint(&r.params),
            fingerprint(&params),
            "weighted = the whole batch"
        );
    }
    // And, up to rounding, one running sum over the whole batch.
    let mut alone = state.clone();
    for _ in 0..5 {
        let (g, _) = batch_gradient(&alone.params, &data, &[&order[..32]]);
        Sgd::of(&c).step(&mut alone.params, &mut alone.velocity, &g);
    }
    assert!(largest_difference(&weighted[0].params, &alone.params) < 1e-6);
    // The plain mean is a real error, not rounding.
    let off = largest_difference(&plain[0].params, &alone.params);
    assert!(
        off > 1e-3,
        "the plain mean of unequal shards is off by only {off}"
    );
    assert!(
        plain.iter().all(|r| r.params == plain[0].params),
        "but the same on every replica"
    );
}

#[test]
fn equal_shards_need_no_weighting_up_to_rounding() {
    let data = DataSet::new(256);
    let c = Config::DEFAULT;
    let state = State::new(&c);
    let order = epoch_order(256, 0, 0);
    let shards: Vec<&[usize]> = order[..64].chunks(16).collect();
    let mut plain = vec![Replica::from_state(&state); 4];
    let mut weighted = plain.clone();
    for _ in 0..5 {
        data_parallel_step(&mut plain, &data, &shards, Weighting::Plain, &Sgd::of(&c));
        data_parallel_step(
            &mut weighted,
            &data,
            &shards,
            Weighting::ByCount,
            &Sgd::of(&c),
        );
    }
    assert!(largest_difference(&plain[0].params, &weighted[0].params) < 1e-6);
}
