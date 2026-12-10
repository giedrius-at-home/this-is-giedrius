//! Milestones 1 to 7: the simulator.
//!
//! [`Sim`] holds the cluster, the queue and the time. It moves from one
//! instant to the next at which something happens, and at each it does,
//! in this order:
//!
//! 1. every event of that second, in the order of [`EventQueue`]: jobs
//!    that finish (their run is over, or their limit is reached), wakes,
//!    then jobs that arrive;
//! 2. if fair share is on (milestone 6) and the second is a multiple of
//!    `PriorityCalcPeriod`: the charge and decay of usage;
//! 3. one scheduling pass, if a job is waiting and an event happened in
//!    that second or the second is a multiple of `bf_interval`.
//!
//! The instants are the events' times, the multiples of `bf_interval`
//! while a job waits, and the multiples of `PriorityCalcPeriod` while fair
//! share is on. Under `Conservative`, the start of every reservation a job
//! is given is a wake too. Slurm runs its main scheduler at events and its backfill
//! scheduler every `bf_interval`, independently; this simulator runs one
//! pass of the configured policy at each such instant.
//!
//! # The queue
//!
//! At each pass the waiting jobs are sorted: jobs that ask for an advance
//! reservation first, then the higher priority, then the earlier
//! submission, then the lower job id. With every weight 0, the default,
//! every priority is 1, and the queue is first in, first out.
//!
//! # A pass
//!
//! The pass builds a [`Profile`] from now: every running job holds what it
//! takes on its nodes from its start until r(start + limit). r rounds up
//! to `bf_resolution` for the backfill policies; for `Fcfs` it is exact.
//! Then it takes the waiting jobs in queue order and, for each, asks the
//! profile for its earliest start (on the job's eligible nodes, lowest
//! first). A job whose earliest start is now starts now, on those nodes,
//! and is inserted. Otherwise, by policy:
//!
//! - `Fcfs`: nothing is planned; the job's partition is closed for the
//!   rest of the pass (a job with a reservation never closes it). Only
//!   jobs that fit now are looked at.
//! - `Easy`: the first job of each partition that cannot start gets a
//!   reservation (inserted), if its earliest start is within `bf_window`
//!   minutes; the others get none. Reservations are made afresh at every
//!   pass.
//! - `Replan`: every job that cannot start gets a reservation, if its
//!   earliest start is within `bf_window` minutes. Made afresh at every
//!   pass, in queue order.
//! - `Conservative`: as `Replan`, but a job keeps its reservation from pass
//!   to pass: the pass inserts every kept reservation first; then, when it
//!   comes to a job that holds one, it removes it, asks again, and takes
//!   the new earliest start, which can only be the same or sooner.
//!
//! The backfill policies test the first `bf_max_job_test` jobs of the
//! queue; the rest wait for a later pass. `Conservative` also tests, past
//! that depth, every job that holds a kept reservation, so that no kept
//! reservation goes stale: a job given a reservation never starts later
//! than it. A reservation holds its nodes over [t, r(t + limit)).
//!
//! A job that starts runs until start + min(run, limit). If its run is
//! longer than its limit it ends at the limit as `Timeout`; a run equal to
//! the limit completes.
//!
//! # Advance reservations (milestone 7)
//!
//! A reservation's nodes are blocked, for every job that does not ask for
//! it, over its window, widened to the resolution for the backfill
//! policies (start rounded down, end up). A job that asks for it runs only
//! on its nodes (and its partition's), starts no earlier than its start,
//! and must end, by its limit, no later than its end, exactly: "The job
//! must be contained completely within the named reservation"
//! (`reservations.html`). Its start and its end are wakes.

use std::collections::{BTreeMap, BTreeSet};

use crate::Time;
use crate::cluster::{Admitted, Refusal, admit};
use crate::config::{Algorithm, Config, Policy};
use crate::event::{Event, EventQueue, Kind};
use crate::model::{Cluster, Job, Reservation};
use crate::priority::{self, Assoc, Factors};
use crate::profile::{Block, Profile};

/// Where a job is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Submitted (or to be submitted at its submit time), not started.
    Pending,
    Running,
    /// Ended within its limit.
    Completed,
    /// Ended at its limit, its run unfinished.
    Timeout,
}

/// What the simulator knows of a job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobRecord {
    pub job: Job,
    /// The limit it runs under (see [`admit`]).
    pub limit: Time,
    pub state: State,
    pub start: Option<Time>,
    pub end: Option<Time>,
    /// The nodes it runs on, from its start; empty before.
    pub nodes: Vec<usize>,
    /// Cores it holds, over all its nodes, from its start; 0 before.
    pub cores: u64,
    /// While it waits: the start of the reservation it holds now, if any.
    pub planned: Option<Time>,
    /// The nodes of that reservation.
    pub planned_nodes: Vec<usize>,
    /// The start of the first reservation it was ever given.
    pub first_planned: Option<Time>,
}

/// Why an advance reservation is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResvError {
    /// Its end is not after its start, or it has no nodes.
    Empty,
    /// A node index the cluster does not have.
    UnknownNode(usize),
    /// It starts before now.
    Past,
    /// A reservation of that name exists.
    Duplicate(String),
    /// It shares a node and some time with this reservation.
    Overlaps(String),
    /// This running job may still be on one of its nodes when it starts
    /// (its limit ends after the start).
    Busy(u64),
}

/// The simulator.
#[derive(Clone, Debug)]
pub struct Sim {
    // Your fields. It needs the cluster and the config, the time now,
    // the event queue, every job's record with what `admit` said of it,
    // which jobs wait and which run, the reservations, each
    // association's usage and what it used since the last
    // `PriorityCalcPeriod`, the instants of the passes, and the wakes
    // queued at kept reservations' starts.
}

impl Sim {
    /// A simulation of `cluster` under `config`, at time 0, with nothing
    /// submitted.
    pub fn new(cluster: Cluster, config: Config) -> Sim {
        todo!()
    }

    pub fn now(&self) -> Time {
        todo!()
    }

    pub fn cluster(&self) -> &Cluster {
        todo!()
    }

    pub fn config(&self) -> &Config {
        todo!()
    }

    /// Hands `job` to the simulator, to arrive at its submit time. Refused
    /// as [`admit`] says, and also when its id was used already, its submit
    /// time is before now, its association is not in a fair-share tree
    /// that has accounts (milestone 6), or its reservation does not exist,
    /// is not for its account, or is shorter than its limit (milestone 7).
    /// A refused job leaves no record.
    pub fn submit(&mut self, job: Job) -> Result<(), Refusal> {
        todo!()
    }

    /// Adds an advance reservation, refused as [`ResvError`] says. Its
    /// start and end become wakes.
    pub fn reserve(&mut self, resv: Reservation) -> Result<(), ResvError> {
        todo!()
    }

    /// Moves to the next instant and does what is due there (see the
    /// module's documentation). Returns that instant, or `None` (and does
    /// nothing) if nothing is left to happen.
    pub fn step(&mut self) -> Option<Time> {
        todo!()
    }

    /// Does everything due up to and including `t`, then sets the time
    /// to `t` (if it is later than now).
    pub fn run_until(&mut self, t: Time) {
        todo!()
    }

    /// Runs until no event is left and no job runs. The cluster then stays
    /// as it is, and the last pass tested the first `bf_max_job_test` jobs
    /// and every job holding a kept reservation: a job still waiting then
    /// waits for good.
    pub fn run(&mut self) {
        todo!()
    }

    pub fn job(&self, id: u64) -> Option<&JobRecord> {
        todo!()
    }

    /// Every job's record, by id.
    pub fn records(&self) -> Vec<&JobRecord> {
        todo!()
    }

    /// The instants at which a pass ran, in order.
    pub fn passes(&self) -> &[Time] {
        todo!()
    }

    /// The waiting jobs (arrived, not started) in queue order, now.
    pub fn queue(&self) -> Vec<u64> {
        todo!()
    }

    /// The decayed usage of an association, in core-seconds, as of the
    /// last `PriorityCalcPeriod`.
    pub fn usage(&self, account: &str, user: &str) -> f64 {
        todo!()
    }

    /// The fair-share factor of an association, now.
    pub fn fairshare(&self, account: &str, user: &str) -> f64 {
        todo!()
    }

    /// The factors of a job that has arrived and not started, now.
    pub fn factors(&self, id: u64) -> Option<Factors> {
        todo!()
    }

    /// The priority of a job that has arrived and not started, now.
    pub fn priority(&self, id: u64) -> Option<u32> {
        todo!()
    }
}
