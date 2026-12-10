//! Given: a run's settings and its state.
//!
//! [`Config`] is what a run is told; [`State`] is everything a run has
//! become, the seven items of *Checkpoints, restarts and preemption* that
//! this run has: weights, the optimiser's momentum, where it is in the
//! data, how many steps it took, and the loss scale. It has no learning
//! rate schedule (the rate is constant) and draws nothing at random after
//! the start: every epoch's order is a function of the seed and the epoch
//! alone, as DistributedSampler's is. So the state, and nothing else,
//! decides every step that follows, and milestone 6 saves exactly it.

use crate::allreduce::Algorithm;
use crate::model::{PARAMS, init};

/// A run's settings. Every milestone reads the fields it needs; the
/// others keep the values of [`Config::DEFAULT`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    /// The seed of the order: epoch e is shuffled from `seed + e`.
    pub seed: u64,
    /// The seed of the initial weights (`model::init`).
    pub init_seed: u64,
    /// Tickets in a batch: in one process, the batch; on R ranks, each
    /// rank's batch (the global batch is R times it). With accumulation,
    /// the batch of each of the `accumulate` micro-batches.
    pub batch: usize,
    /// Micro-batches a step: `train::take_batches` takes them from
    /// milestone 1 on, and milestone 7 checks what they make. 1: no
    /// accumulation.
    pub accumulate: usize,
    /// SGD's learning rate and momentum.
    pub lr: f32,
    pub momentum: f32,
    /// Drop an epoch's last batch when it is short, as DataLoader's
    /// `drop_last`. Also the sampler's `drop_last` on R ranks.
    pub drop_last: bool,
    /// In one process (milestone 1): the gradient of a batch is summed in
    /// this many parts (see `train::Trainer::step`). 1: one running sum.
    pub parts: usize,
    /// On R ranks: how the gradients are all-reduced (milestone 4).
    pub algorithm: Algorithm,
    /// On R ranks: send the gradients in half precision (milestone 7).
    pub half: bool,
    /// The loss scale a run starts with (milestone 7). 1: none.
    pub scale: f32,
    /// After this many steps in a row without an infinity the scale
    /// doubles, as GradScaler's `growth_interval` (milestone 7). 0: the
    /// scale never changes.
    pub growth_interval: u32,
}

impl Config {
    pub const DEFAULT: Config = Config {
        seed: 0,
        init_seed: 1,
        batch: 32,
        accumulate: 1,
        lr: 0.05,
        momentum: 0.9,
        drop_last: false,
        parts: 1,
        algorithm: Algorithm::Ring,
        half: false,
        scale: 1.0,
        growth_interval: 0,
    };
}

impl Default for Config {
    fn default() -> Config {
        Config::DEFAULT
    }
}

/// Everything a run has become: what decides every step that follows.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// The weights.
    pub params: Vec<f32>,
    /// SGD's momentum buffer, one value a weight.
    pub velocity: Vec<f32>,
    /// The epoch the next batch comes from.
    pub epoch: u64,
    /// The index, within that epoch, of the next batch.
    pub next: u64,
    /// Steps taken: optimiser steps, and steps skipped for an infinity.
    pub step: u64,
    /// The loss scale now.
    pub scale: f32,
    /// Steps in a row without an infinity since the scale last changed.
    pub good_steps: u32,
}

impl State {
    /// The state before the first step: the initial weights, no momentum,
    /// the first batch of epoch 0, the configured scale.
    pub fn new(config: &Config) -> State {
        State {
            params: init(config.init_seed),
            velocity: vec![0.0; PARAMS],
            epoch: 0,
            next: 0,
            step: 0,
            scale: config.scale,
            good_steps: 0,
        }
    }
}
