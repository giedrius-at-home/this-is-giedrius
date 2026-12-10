//! Milestone 1: the training loop.
//!
//! *Where the time goes in a training step* took a step apart: a batch
//! comes from the loader, the forward and backward pass make the gradient,
//! the optimiser moves the weights. This is that loop in one process, with
//! every rule that fixes its bits stated here.
//!
//! **The order of an epoch.** Epoch e visits the tickets in the order
//! [`epoch_order`]`(len, seed, e)`: a permutation drawn from a fresh
//! `Rng::new(seed + e)` (wrapping), so every epoch has its own order and
//! the same epoch always has the same one, as DistributedSampler's
//! `seed + epoch`.
//!
//! **Batches.** Batch j of an epoch is positions j·b to (j + 1)·b of that
//! order, the last one short when b does not divide the epoch, and kept
//! unless `drop_last` (then an epoch has ⌊len / b⌋ batches; with none at
//! all, training cannot go on and [`take_batches`] panics). After a step
//! takes an epoch's last batch, the state points at batch 0 of the next.
//!
//! **The gradient of a batch** is the mean of its tickets' gradients: the
//! sum divided by the count, the batch's own count (a short batch divides
//! by its own size). The sum is formed in a fixed order, which
//! [`batch_gradient`] states; its loss is the mean of the tickets' losses,
//! formed the same way.
//!
//! **SGD with momentum**, as `torch.optim.SGD` with `momentum` and no
//! dampening: for every weight, v ← μ·v + g, then w ← w − η·v, computed as
//! `v = momentum * v + g` and `w = w - lr * v`. The velocity starts at 0.

use std::ops::Range;

use crate::config::{Config, State};
use crate::model::{DataSet, PARAMS, add_gradient};
use crate::rng::Rng;

/// SGD with momentum.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sgd {
    pub lr: f32,
    pub momentum: f32,
}

impl Sgd {
    /// The optimiser a config asks for.
    pub fn of(config: &Config) -> Sgd {
        Sgd {
            lr: config.lr,
            momentum: config.momentum,
        }
    }

    /// One update: for every k, `velocity[k] = momentum * velocity[k] +
    /// grad[k]`, then `params[k] = params[k] - lr * velocity[k]`.
    pub fn step(&self, params: &mut [f32], velocity: &mut [f32], grad: &[f32]) {
        assert_eq!(params.len(), grad.len());
        assert_eq!(velocity.len(), grad.len());
        for ((w, v), &g) in params.iter_mut().zip(velocity.iter_mut()).zip(grad) {
            *v = self.momentum * *v + g;
            *w -= self.lr * *v;
        }
    }
}

/// The order of epoch `epoch` of `len` tickets: `Rng::new(seed + epoch)`'s
/// permutation of 0..len (the addition wraps).
pub fn epoch_order(len: usize, seed: u64, epoch: u64) -> Vec<usize> {
    Rng::new(seed.wrapping_add(epoch)).permutation(len)
}

/// The batches in an epoch of `len`: ⌈len / batch⌉, or ⌊len / batch⌋ with
/// `drop_last`.
pub fn batches_in_epoch(len: usize, batch: usize, drop_last: bool) -> u64 {
    assert!(batch > 0, "a batch of 0");
    let n = if drop_last {
        len / batch
    } else {
        len.div_ceil(batch)
    };
    n as u64
}

/// The positions of batch `index` in an epoch of `len`: from index·batch
/// to (index + 1)·batch, cut at `len`.
pub fn batch_positions(len: usize, batch: usize, index: u64) -> Range<usize> {
    let start = (index as usize * batch).min(len);
    start..(start + batch).min(len)
}

/// Takes the next `config.accumulate` batches of the run: their tickets,
/// one batch after another, and moves `state.epoch` and `state.next` on.
/// `epoch_len` is the length of an epoch and `order(e)` its order (in one
/// process `epoch_order`; on a rank, the sampler's share). A step's
/// micro-batches may run across the end of an epoch into the next.
///
/// Panics when an epoch has no batch (with `drop_last`, fewer tickets than
/// a batch).
pub fn take_batches(
    state: &mut State,
    config: &Config,
    epoch_len: usize,
    order: &dyn Fn(u64) -> Vec<usize>,
) -> Vec<usize> {
    let per_epoch = batches_in_epoch(epoch_len, config.batch, config.drop_last);
    assert!(
        per_epoch > 0,
        "an epoch of {epoch_len} has no batch of {}",
        config.batch
    );
    let mut out = Vec::new();
    let mut current: Option<(u64, Vec<usize>)> = None;
    for _ in 0..config.accumulate.max(1) {
        if current.as_ref().is_none_or(|(e, _)| *e != state.epoch) {
            current = Some((state.epoch, order(state.epoch)));
        }
        let (_, indices) = current.as_ref().expect("the epoch's order");
        out.extend_from_slice(&indices[batch_positions(epoch_len, config.batch, state.next)]);
        state.next += 1;
        if state.next == per_epoch {
            state.epoch += 1;
            state.next = 0;
        }
    }
    out
}

/// The gradient of some tickets, not yet divided: what one replica (or
/// one part of a batch) contributes.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    /// The sum of the tickets' gradients.
    pub sum: Vec<f32>,
    /// How many tickets.
    pub count: usize,
    /// The sum of their losses.
    pub loss_sum: f32,
}

/// The gradient of tickets `indices` with the weights `params`: starting
/// from zeros, `add_gradient` for each ticket in the order given, so each
/// component is the running sum in that order; the losses summed the same
/// way, from 0.
pub fn gradient_sum(params: &[f32], data: &DataSet, indices: &[usize]) -> Gradient {
    let mut sum = vec![0.0; PARAMS];
    let mut loss_sum = 0.0_f32;
    for &i in indices {
        loss_sum += add_gradient(params, data, i, &mut sum);
    }
    Gradient {
        sum,
        count: indices.len(),
        loss_sum,
    }
}

/// The mean gradient and the mean loss of a batch given in `parts`, in
/// this order of operations, which fixes every bit:
///
/// 1. each part's [`gradient_sum`], in its own running sum;
/// 2. the parts' sums added in order: part 0's sum, plus part 1's, plus
///    part 2's, and so on (`total[k] = total[k] + part[k]`); their counts
///    and loss sums likewise;
/// 3. every component divided by the total count (`total[k] / count as
///    f32`), and the loss sum by the same count.
///
/// A batch in one part is one running sum over all its tickets. Panics
/// when there are no tickets at all.
pub fn batch_gradient(params: &[f32], data: &DataSet, parts: &[&[usize]]) -> (Vec<f32>, f32) {
    let mut total: Option<Gradient> = None;
    for part in parts {
        let g = gradient_sum(params, data, part);
        match total.as_mut() {
            None => total = Some(g),
            Some(t) => {
                for (a, b) in t.sum.iter_mut().zip(&g.sum) {
                    *a += b;
                }
                t.count += g.count;
                t.loss_sum += g.loss_sum;
            }
        }
    }
    let total = total
        .filter(|t| t.count > 0)
        .expect("a batch of no tickets");
    let n = total.count as f32;
    let mean = total.sum.iter().map(|s| s / n).collect();
    (mean, total.loss_sum / n)
}

/// Training in one process.
#[derive(Clone, Debug)]
pub struct Trainer {
    pub config: Config,
    pub state: State,
}

impl Trainer {
    /// A run at its start: `State::new(&config)`.
    pub fn new(config: Config) -> Trainer {
        Trainer::from_state(config, State::new(&config))
    }

    /// A run that goes on from `state`.
    pub fn from_state(config: Config, state: State) -> Trainer {
        Trainer { config, state }
    }

    /// One step: [`take_batches`] from `epoch_order` (with
    /// `config.accumulate` micro-batches, all their tickets one after
    /// another make the step's batch); the batch cut into `config.parts`
    /// parts, part p holding its tickets at positions p, p + parts,
    /// p + 2·parts, … in order; [`batch_gradient`] of those parts; one
    /// [`Sgd`] update; `state.step` one more. Returns the batch's mean loss.
    pub fn step(&mut self, data: &DataSet) -> f32 {
        let (len, seed) = (data.len(), self.config.seed);
        let batch = take_batches(&mut self.state, &self.config, len, &|e| {
            epoch_order(len, seed, e)
        });
        let p = self.config.parts.max(1);
        let parts: Vec<Vec<usize>> = (0..p)
            .map(|first| batch.iter().skip(first).step_by(p).copied().collect())
            .collect();
        let refs: Vec<&[usize]> = parts.iter().map(Vec::as_slice).collect();
        let (grad, loss) = batch_gradient(&self.state.params, data, &refs);
        let state = &mut self.state;
        Sgd::of(&self.config).step(&mut state.params, &mut state.velocity, &grad);
        state.step += 1;
        loss
    }

    /// `steps` steps; their losses.
    pub fn run(&mut self, data: &DataSet, steps: usize) -> Vec<f32> {
        (0..steps).map(|_| self.step(data)).collect()
    }
}
