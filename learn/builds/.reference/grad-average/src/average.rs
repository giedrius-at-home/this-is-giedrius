//! Milestone 3: gradient averaging, in one process.
//!
//! *Data parallelism: averaging gradients*: R replicas start with the
//! same weights; each computes the gradient of its own shard; they average
//! the gradients; each applies the same update with the same optimiser, so
//! the weights stay the same, step after step, without being sent again.
//! Here the replicas are plain structs in one process, so that what is
//! computed can be checked before anything travels.
//!
//! **Weighting.** The mean of equal shards' means is the whole batch's
//! mean. When shards differ, the plain mean of the means (what DDP's
//! all-reduce of each rank's mean computes) gives a shard of 20 the same
//! say as a shard of 100; weighting each by its count gives the whole
//! batch's mean again. Weighting by count is done here as the lesson's
//! PyTorch recipe does it: the sums travel, not the means, and the total
//! is divided once by the global count.
//!
//! **The order of the sums.** [`average`] states it exactly, and
//! [`Weighting::ByCount`] is, operation for operation,
//! `train::batch_gradient` with the shards as its parts. So R replicas of
//! batch b give the bits of one process with batch R·b whose gradient is
//! summed in the replicas' parts: the fixed tree of the lesson.

use crate::config::State;
use crate::model::DataSet;
use crate::train::{Gradient, Sgd, gradient_sum};

/// How the replicas' gradients are combined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weighting {
    /// The plain mean of the replicas' means, (1/R) Σ g_k.
    Plain,
    /// Each replica's mean weighted by its share, Σ (n_k / n) g_k,
    /// computed as Σ sum_k / Σ n_k.
    ByCount,
}

/// The combined gradient of `grads`, in replica order, exactly:
///
/// - `ByCount`: `total` = replica 0's sum, plus replica 1's, plus replica
///   2's and so on, component by component; then every component divided
///   by the total count as `f32`.
/// - `Plain`: `total` = replica 0's sum divided by its count, plus replica
///   1's sum divided by its count, and so on; then every component divided
///   by R as `f32`. Panics if a replica has no tickets.
///
/// Panics when `grads` is empty, or (`ByCount`) when there are no tickets.
pub fn average(grads: &[Gradient], weighting: Weighting) -> Vec<f32> {
    assert!(!grads.is_empty(), "no replicas");
    match weighting {
        Weighting::ByCount => {
            let mut total = grads[0].sum.clone();
            let mut count = grads[0].count;
            for g in &grads[1..] {
                for (a, b) in total.iter_mut().zip(&g.sum) {
                    *a += b;
                }
                count += g.count;
            }
            assert!(count > 0, "no tickets");
            let n = count as f32;
            total.iter_mut().for_each(|a| *a /= n);
            total
        }
        Weighting::Plain => {
            let mean = |g: &Gradient| -> Vec<f32> {
                assert!(g.count > 0, "a replica with no tickets has no mean");
                let n = g.count as f32;
                g.sum.iter().map(|s| s / n).collect()
            };
            let mut total = mean(&grads[0]);
            for g in &grads[1..] {
                for (a, b) in total.iter_mut().zip(mean(g)) {
                    *a += b;
                }
            }
            let r = grads.len() as f32;
            total.iter_mut().for_each(|a| *a /= r);
            total
        }
    }
}

/// The mean loss over all the replicas' tickets: the loss sums added in
/// replica order, divided by the total count.
pub fn mean_loss(grads: &[Gradient]) -> f32 {
    let mut sum = 0.0_f32;
    let mut count = 0;
    for g in grads {
        sum += g.loss_sum;
        count += g.count;
    }
    sum / count as f32
}

/// One replica: its weights and its optimiser's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Replica {
    pub params: Vec<f32>,
    pub velocity: Vec<f32>,
}

impl Replica {
    /// A replica holding a run's weights and momentum.
    pub fn from_state(state: &State) -> Replica {
        Replica {
            params: state.params.clone(),
            velocity: state.velocity.clone(),
        }
    }

    /// The gradient of its shard with its own weights: `gradient_sum`.
    pub fn gradient(&self, data: &DataSet, shard: &[usize]) -> Gradient {
        gradient_sum(&self.params, data, shard)
    }
}

/// One step of data parallelism: replica k computes the gradient of
/// `shards[k]` with its own weights; the gradients are combined by
/// [`average`] with `weighting`; every replica applies that one gradient
/// with `sgd` to its own weights and momentum. Returns [`mean_loss`].
/// Panics unless there is one shard a replica.
pub fn data_parallel_step(
    replicas: &mut [Replica],
    data: &DataSet,
    shards: &[&[usize]],
    weighting: Weighting,
    sgd: &Sgd,
) -> f32 {
    assert_eq!(replicas.len(), shards.len(), "one shard a replica");
    let grads: Vec<Gradient> = replicas
        .iter()
        .zip(shards)
        .map(|(r, s)| r.gradient(data, s))
        .collect();
    let g = average(&grads, weighting);
    for r in replicas.iter_mut() {
        sgd.step(&mut r.params, &mut r.velocity, &g);
    }
    mean_loss(&grads)
}
