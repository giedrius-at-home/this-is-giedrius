//! Data-parallel training by hand: what PyTorch's `DistributedDataParallel`
//! does around a model, written out.
//!
//! Given ([`rng`], [`model`], [`half`], [`transport`], [`config`]): a
//! seeded generator, the help desk's tickets and the course's toy model
//! with its backward pass, half precision emulated on the bits, a
//! transport between ranks with in-memory channels and counters, and a
//! run's settings and state. The modules you write, in the order of the
//! milestones (see `README.md`):
//!
//! 1. [`train`]: the training loop, mini-batches from a seeded order and
//!    SGD with momentum, every bit fixed.
//! 2. [`shard`]: DistributedSampler, each rank an equal share, padded,
//!    reshuffled by epoch.
//! 3. [`average`]: replicas in one process, their gradients averaged,
//!    plainly or weighted by count.
//! 4. [`allreduce`] and [`tcp`]: all-reduce through one rank, by a
//!    binomial tree and by a ring, over channels and over TCP.
//! 5. [`ddp`]: ranks on threads that train in step, the same bits on
//!    every rank after every step.
//! 6. [`checkpoint`]: the whole state in one file, written atomically; a
//!    resume equal to the run that was not stopped, bit for bit.
//! 7. [`precision`]: a half-precision exchange with a loss scale, and
//!    gradient accumulation.
//!
//! The program in `src/main.rs` is given too: it trains, counts and
//! times, on your modules, for the measurements.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`). Threads, channels, sockets, files
//! and arithmetic are all it needs.

// A parameter of a `todo!()` body is unused until you write the body, and
// so are the imports the bodies will need. Delete these lines when the
// last `todo!` is gone.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod allreduce;
pub mod average;
pub mod checkpoint;
pub mod config;
pub mod ddp;
pub mod half;
pub mod model;
pub mod precision;
pub mod rng;
pub mod shard;
pub mod tcp;
pub mod train;
pub mod transport;

pub use allreduce::{Algorithm, all_reduce, chunk};
pub use average::{Replica, Weighting, average, data_parallel_step, mean_loss};
pub use checkpoint::{CheckpointError, decode, encode, load, save, train_resumable};
pub use config::{Config, State};
pub use ddp::{Finished, Rank, train};
pub use model::{DataSet, PARAMS, fingerprint, largest_difference};
pub use precision::{exchange, update_scale};
pub use shard::DistributedSampler;
pub use tcp::{Tcp, tcp_mesh, tcp_mesh_with_limit};
pub use train::{
    Gradient, Sgd, Trainer, batch_gradient, batch_positions, batches_in_epoch, epoch_order,
    gradient_sum, take_batches,
};
pub use transport::{Counters, InMemory, Slowed, Transport, Wire, in_memory};
