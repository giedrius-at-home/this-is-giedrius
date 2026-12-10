//! Milestone 2: what a job takes on a node, and which jobs a cluster can
//! ever hold.
//!
//! A node is shared as `select/cons_tres` with `CR_Core_Memory` shares it:
//! each job holds its own cores, its own memory and its own GPUs, and a job
//! starts on a node only if the node has all three free. In a partition
//! with `exclusive`, a job takes whole nodes: every core, all the memory
//! and every GPU of each node it runs on, whatever it asked for.
//!
//! [`admit`] decides, when a job is submitted, whether any partition can
//! ever hold it, and what limit it runs under. The rules, in the order
//! they are checked:
//!
//! 1. a job of 0 nodes, 0 cores or a limit of 0 is [`Refusal::Empty`];
//! 2. its partition must exist: [`Refusal::NoSuchPartition`];
//! 3. its limit is its own, else the partition's `DefaultTime`, else the
//!    partition's `MaxTime`, else [`UNLIMITED`];
//! 4. a limit over `MaxTime` is [`Refusal::OverMaxTime`]. (Slurm 26.11's
//!    default, `EnforcePartLimits=NO`, would accept the job and leave it
//!    pending with the reason `PartitionTimeLimit` for good; the
//!    simulator refuses it, as `EnforcePartLimits=ALL` does.)
//! 5. the nodes of the partition whose size covers the job's cores,
//!    memory and GPUs per node are the job's eligible nodes, in ascending
//!    order; fewer than it asks for is [`Refusal::TooBig`].

use crate::Time;
use crate::model::{Cluster, Job, NodeSpec};

/// The limit of a job that gives none, in a partition with neither
/// `DefaultTime` nor `MaxTime`: 365 days, the simulator's stand-in for
/// Slurm's `UNLIMITED`.
pub const UNLIMITED: Time = 365 * 86_400;

/// Cores, memory (MiB) and GPUs: what a node has, what is free on it, or
/// what a job takes on it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Res {
    pub cores: u32,
    pub mem: u64,
    pub gpus: u32,
}

impl Res {
    /// All of a node.
    pub fn of(node: &NodeSpec) -> Res {
        todo!()
    }

    /// Whether `self` has at least `need` of all three.
    pub fn covers(&self, need: &Res) -> bool {
        todo!()
    }

    /// `self` less `other`, which it must cover.
    pub fn minus(&self, other: &Res) -> Res {
        todo!()
    }

    pub fn plus(&self, other: &Res) -> Res {
        todo!()
    }
}

/// What a job asks of each of its nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub nodes: u32,
    /// Cores, memory and GPUs on each node, as the job asked.
    pub per_node: Res,
    /// Whole nodes: the job takes all of every node it runs on.
    pub whole: bool,
}

impl Ask {
    /// What `job` asks, in a partition that is `exclusive` or not.
    pub fn of(job: &Job, exclusive: bool) -> Ask {
        todo!()
    }

    /// What the job takes on `node`: all of it for a whole-node job, else
    /// what it asked.
    pub fn take_on(&self, node: &NodeSpec) -> Res {
        todo!()
    }

    /// Whether `node`, empty, could hold the job's share of it.
    pub fn can_ever_fit(&self, node: &NodeSpec) -> bool {
        todo!()
    }
}

/// Why a job is refused at submission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 0 nodes, 0 cores, or a limit of 0.
    Empty,
    NoSuchPartition(String),
    /// Its limit is over the partition's `MaxTime`.
    OverMaxTime {
        limit: Time,
        max: Time,
    },
    /// Fewer nodes of its partition could ever hold it than it asks for.
    TooBig {
        asked: u32,
        eligible: usize,
    },
    /// A job with this id was submitted already.
    DuplicateId(u64),
    /// Its submit time is before the simulation's present.
    Late {
        submit: Time,
        now: Time,
    },
    /// Milestone 6: the fair-share tree has accounts, and not this
    /// account and user.
    NoAssociation {
        account: String,
        user: String,
    },
    /// Milestone 7: it asks for a reservation that does not exist.
    NoSuchReservation(String),
    /// Milestone 7: its account may not use that reservation.
    NotPermitted(String),
    /// Milestone 7: its limit is longer than that reservation.
    OutlastsReservation(String),
}

/// A job the cluster can hold, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Admitted {
    /// The index of its partition.
    pub partition: usize,
    /// The limit it runs under.
    pub limit: Time,
    pub ask: Ask,
    /// The partition's nodes that could ever hold it, ascending.
    pub eligible: Vec<usize>,
}

/// Whether `cluster` can ever hold `job`, by the rules above.
pub fn admit(cluster: &Cluster, job: &Job) -> Result<Admitted, Refusal> {
    todo!()
}
