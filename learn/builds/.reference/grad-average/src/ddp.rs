//! Milestone 5: ranks that train together.
//!
//! What `DistributedDataParallel` does, by hand. Every rank holds a
//! replica (the same initial state), takes its own share of every epoch
//! from a [`DistributedSampler`], computes its batch's gradient, and the
//! ranks all-reduce the gradients every step; each then applies the same
//! update. *Data parallelism: averaging gradients* says why the weights
//! stay identical without ever being sent; the tests check it to the bit
//! after every step, over channels and over TCP.
//!
//! **One step of rank r**, in this order. Milestone 5 writes it with a
//! plain all-reduce; milestone 7 puts `precision::exchange` in its place
//! and adds step 5, and nothing else changes:
//!
//! 1. its batch: `train::take_batches` from its sampler's share, whose
//!    epoch is `num_samples` long (`shuffle` on, the config's `seed` and
//!    `drop_last`);
//! 2. its batch's `gradient_sum`: the sum and the count of its tickets;
//! 3. the sums summed across the ranks. Milestone 5: `all_reduce` with the
//!    config's algorithm and `Wire::F32`. Milestone 7:
//!    `precision::exchange` with the config's algorithm, the wire
//!    (`Wire::Half` when `config.half`, else `F32`) and the state's scale,
//!    which with the defaults (scale 1, f32) gives exactly the bits of the
//!    plain all-reduce, so milestones 5 and 6 still pass. Only the
//!    gradient travels: 9 352 values;
//! 4. every component divided by the global count, the batch's count
//!    times the number of ranks (the sampler gives every rank the same
//!    count, so every rank's j-th batch has the same size), as `f32`, then
//!    one `Sgd` update. From milestone 7, only when `exchange` found every
//!    value finite; when it did not, no update at all;
//! 5. (milestone 7) `precision::update_scale`;
//! 6. `state.step` one more.
//!
//! It returns this rank's own mean loss: its loss sum over its count. The
//! loss is not exchanged (DDP does not average it either).
//!
//! **What milestone 3 predicts.** With the gradient summed through one
//! rank (`Algorithm::OneRank`), the global sum is added in rank order, so R
//! ranks give exactly the bits of milestone 3's replicas weighted by
//! count, and of one process with the R-fold batch summed in R parts. The
//! tree and the ring add in other orders: the same bits only at R ≤ 2,
//! where every order is the same sum.

use std::io;
use std::thread;

use crate::config::{Config, State};
use crate::model::DataSet;
use crate::precision::{exchange, update_scale};
use crate::shard::DistributedSampler;
use crate::train::{Sgd, gradient_sum, take_batches};
use crate::transport::{Counters, Transport, Wire};

/// One rank: its transport, its sampler, its settings and its state.
pub struct Rank<T: Transport> {
    pub transport: T,
    pub sampler: DistributedSampler,
    pub config: Config,
    pub state: State,
}

impl<T: Transport> Rank<T> {
    /// The rank of `transport` in a run over `data_len` tickets, starting
    /// from `state`: its sampler is `DistributedSampler::new(data_len,
    /// size, rank, config.seed, true, config.drop_last)`.
    pub fn new(transport: T, data_len: usize, config: Config, state: State) -> Rank<T> {
        let sampler = DistributedSampler::new(
            data_len,
            transport.size(),
            transport.rank(),
            config.seed,
            true,
            config.drop_last,
        );
        Rank {
            transport,
            sampler,
            config,
            state,
        }
    }

    /// One step, as the module says. Every rank of the group must call it
    /// the same number of times.
    pub fn step(&mut self, data: &DataSet) -> io::Result<f32> {
        let sampler = self.sampler;
        let batch = take_batches(&mut self.state, &self.config, sampler.num_samples(), &|e| {
            sampler.indices(e)
        });
        let g = gradient_sum(&self.state.params, data, &batch);
        let mut grad = g.sum;
        let wire = if self.config.half {
            Wire::Half
        } else {
            Wire::F32
        };
        let finite = exchange(
            &mut self.transport,
            &mut grad,
            self.config.algorithm,
            wire,
            self.state.scale,
        )?;
        if finite {
            let n = (g.count * self.transport.size()) as f32;
            grad.iter_mut().for_each(|x| *x /= n);
            let state = &mut self.state;
            Sgd::of(&self.config).step(&mut state.params, &mut state.velocity, &grad);
        }
        update_scale(&mut self.state, !finite, self.config.growth_interval);
        self.state.step += 1;
        Ok(g.loss_sum / g.count as f32)
    }
}

/// What a rank ends a run with.
#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub state: State,
    /// Its transport's counters at the end.
    pub counters: Counters,
    /// Its own mean loss at every step.
    pub losses: Vec<f32>,
}

/// Runs one thread a transport, each a [`Rank`] that starts from `state`
/// and takes `steps` steps; returns every rank's end, in rank order. If
/// any rank's step fails, that rank stops and the run is an error: the
/// error of the lowest-numbered rank that failed (its partners fail too,
/// once it is gone). Never `Ok` with a rank that stopped short. The
/// threads are joined before it returns.
pub fn train<T: Transport>(
    transports: Vec<T>,
    data: &DataSet,
    config: Config,
    state: &State,
    steps: u64,
) -> io::Result<Vec<Finished>> {
    let results: Vec<io::Result<Finished>> = thread::scope(|s| {
        let handles: Vec<_> = transports
            .into_iter()
            .map(|t| {
                let state = state.clone();
                s.spawn(move || {
                    let mut rank = Rank::new(t, data.len(), config, state);
                    let mut losses = Vec::new();
                    for _ in 0..steps {
                        losses.push(rank.step(data)?);
                    }
                    Ok(Finished {
                        counters: rank.transport.counters(),
                        state: rank.state,
                        losses,
                    })
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a rank panicked"))
            .collect()
    });
    results.into_iter().collect()
}
