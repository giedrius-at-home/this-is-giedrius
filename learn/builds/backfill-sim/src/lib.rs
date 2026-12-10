//! A batch scheduler's simulator, in the manner of Slurm's `sched/backfill`
//! with `priority/multifactor`.
//!
//! Jobs arrive from a trace; the simulator holds a queue, orders it by a
//! priority, and starts jobs on the nodes of a cluster by one of four
//! policies: first come, first served; EASY backfill; conservative
//! backfill; and Slurm's way, which plans every job again at every pass.
//! Time is a whole number of seconds ([`Time`]), and nothing reads a
//! clock: a month of a cluster runs in a fraction of a second, and the
//! same trace gives the same decisions on every machine.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`swf`] and [`event`]: a reader of the Standard Workload Format, the
//!    event queue, and in [`sim`] the simulator with a first come, first
//!    served scheduler.
//! 2. [`cluster`]: cores, memory and GPUs on shared nodes, partitions,
//!    time limits, and the jobs no partition can ever hold.
//! 3. [`profile`]: the availability profile, a step function of what is
//!    free over future time.
//! 4. EASY backfill, in [`sim`].
//! 5. Conservative backfill and Slurm's replanning, with `bf_window`,
//!    `bf_resolution`, `bf_max_job_test` and `bf_interval`.
//! 6. [`priority`]: the multifactor priority, fair share with decayed
//!    usage, classic and Fair Tree.
//! 7. Advance reservations, in [`sim`].
//! 8. [`metrics`] and [`squeue`]: the measures, and the plan printed as
//!    `squeue --start` prints it.
//!
//! Five modules come finished, marked GIVEN at their top: [`rng`] (a
//! seeded generator), [`model`] (jobs, nodes, partitions and
//! reservations), [`config`] (the scheduler's settings, with Slurm's
//! defaults), [`workload`] (a workload generator and an SWF writer) and
//! [`dates`] (seconds as a calendar date). Read them; do not change them.
//! `src/main.rs` is given too.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`).

// The bodies are yours to write: until they are, their arguments are
// unused.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod cluster;
pub mod config;
pub mod dates;
pub mod event;
pub mod metrics;
pub mod model;
pub mod priority;
pub mod profile;
pub mod rng;
pub mod sim;
pub mod squeue;
pub mod swf;
pub mod workload;

/// A time, or a span of time, in whole seconds. Times in a simulation
/// count from 0, the start of its trace.
pub type Time = u64;

pub use cluster::{Admitted, Ask, Refusal, Res, UNLIMITED, admit};
pub use config::{Account, Algorithm, Config, Policy, PriorityConfig, Weights};
pub use event::{Event, EventQueue, Kind};
pub use metrics::{BSLD_THRESHOLD, Summary, bounded_slowdown, summarise};
pub use model::{Cluster, Job, NodeSpec, Partition, Reservation};
pub use priority::Factors;
pub use profile::{Block, Profile};
pub use rng::Rng;
pub use sim::{JobRecord, ResvError, Sim, State};
pub use swf::{Record, SwfError, SwfErrorKind, Trace};
