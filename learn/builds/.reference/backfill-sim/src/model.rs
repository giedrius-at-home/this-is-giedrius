//! GIVEN: what the simulator is given. You do not write this module.
//!
//! A [`Job`] is what a user submits: who, when, where, how much of each
//! node, for how long at most, and (known only to the simulator) how long
//! it really runs. A [`Cluster`] is nodes and partitions, as `NodeName`
//! and `PartitionName` lines of `slurm.conf` describe them. A
//! [`Reservation`] is an advance reservation, as `scontrol create
//! reservation` makes one.
//!
//! Memory is in MiB, as `RealMemory` and `--mem` are in Slurm. Times are
//! in seconds ([`Time`]).

use crate::Time;

/// A job, as it is submitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    /// Its id, unique in a simulation. Equal priorities are broken by the
    /// earlier submission, then by the lower id.
    pub id: u64,
    /// Its name, as `--job-name` sets it.
    pub name: String,
    pub user: String,
    /// The account it is charged to, as `--account` sets it.
    pub account: String,
    /// When it is submitted.
    pub submit: Time,
    /// The partition it asks for, as `--partition` sets it.
    pub partition: String,
    /// How many nodes, as `--nodes`.
    pub nodes: u32,
    /// Cores on each node.
    pub cores: u32,
    /// Memory on each node, in MiB, as `--mem`.
    pub mem: u64,
    /// GPUs on each node, as `--gres=gpu:N`.
    pub gpus: u32,
    /// Its time limit, as `--time`; `None` when it gives none, and the
    /// partition decides (milestone 2).
    pub limit: Option<Time>,
    /// How long it really runs if nothing stops it. The scheduler never
    /// looks at this: only the end of the job tells it.
    pub run: Time,
    /// The advance reservation it asks for, as `--reservation`
    /// (milestone 7).
    pub reservation: Option<String>,
}

impl Job {
    /// A job of `nodes` nodes with one core each, a time limit of `limit`
    /// and a real run time of `run`, submitted at `submit` to the
    /// partition `batch` by user `u1` of account `a1`, named `job`.
    pub fn new(id: u64, submit: Time, nodes: u32, limit: Time, run: Time) -> Job {
        Job {
            id,
            name: "job".to_owned(),
            user: "u1".to_owned(),
            account: "a1".to_owned(),
            submit,
            partition: "batch".to_owned(),
            nodes,
            cores: 1,
            mem: 0,
            gpus: 0,
            limit: Some(limit),
            run,
            reservation: None,
        }
    }

    #[must_use]
    pub fn cores(mut self, cores: u32) -> Job {
        self.cores = cores;
        self
    }

    /// Memory on each node, in MiB.
    #[must_use]
    pub fn mem(mut self, mib: u64) -> Job {
        self.mem = mib;
        self
    }

    #[must_use]
    pub fn gpus(mut self, gpus: u32) -> Job {
        self.gpus = gpus;
        self
    }

    /// Charged to `account`, submitted by `user`.
    #[must_use]
    pub fn by(mut self, account: &str, user: &str) -> Job {
        account.clone_into(&mut self.account);
        user.clone_into(&mut self.user);
        self
    }

    #[must_use]
    pub fn partition(mut self, partition: &str) -> Job {
        partition.clone_into(&mut self.partition);
        self
    }

    /// No `--time`: the partition's `DefaultTime` or `MaxTime` applies.
    #[must_use]
    pub fn no_limit(mut self) -> Job {
        self.limit = None;
        self
    }

    #[must_use]
    pub fn reservation(mut self, name: &str) -> Job {
        self.reservation = Some(name.to_owned());
        self
    }

    #[must_use]
    pub fn named(mut self, name: &str) -> Job {
        name.clone_into(&mut self.name);
        self
    }
}

/// A node: its name and what it offers jobs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeSpec {
    pub name: String,
    pub cores: u32,
    /// Memory for jobs, in MiB (`RealMemory`).
    pub mem: u64,
    pub gpus: u32,
}

/// A partition: a named set of nodes with its limits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partition {
    pub name: String,
    /// Its nodes, as indices into [`Cluster::nodes`].
    pub nodes: Vec<usize>,
    /// `MaxTime`: the longest limit a job may have here; `None` is
    /// `UNLIMITED`.
    pub max_time: Option<Time>,
    /// `DefaultTime`: the limit of a job that gives none.
    pub default_time: Option<Time>,
    /// Whole nodes only (`OverSubscribe=EXCLUSIVE`): a job is given every
    /// core, all the memory and every GPU of each of its nodes.
    pub exclusive: bool,
    /// `PriorityJobFactor`, for the partition factor of milestone 6.
    pub job_factor: u32,
}

impl Partition {
    /// A partition over `nodes`, with no limits, shared nodes and a
    /// `PriorityJobFactor` of 1.
    pub fn new(name: &str, nodes: Vec<usize>) -> Partition {
        Partition {
            name: name.to_owned(),
            nodes,
            max_time: None,
            default_time: None,
            exclusive: false,
            job_factor: 1,
        }
    }

    #[must_use]
    pub fn max_time(mut self, t: Time) -> Partition {
        self.max_time = Some(t);
        self
    }

    #[must_use]
    pub fn default_time(mut self, t: Time) -> Partition {
        self.default_time = Some(t);
        self
    }

    #[must_use]
    pub fn exclusive(mut self) -> Partition {
        self.exclusive = true;
        self
    }

    #[must_use]
    pub fn job_factor(mut self, f: u32) -> Partition {
        self.job_factor = f;
        self
    }
}

/// Nodes and partitions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cluster {
    pub nodes: Vec<NodeSpec>,
    pub partitions: Vec<Partition>,
}

impl Cluster {
    /// No nodes and no partitions yet.
    pub fn new() -> Cluster {
        Cluster::default()
    }

    /// `count` identical nodes named `n1`, `n2`, ..., and one partition,
    /// `batch`, over all of them.
    pub fn uniform(count: usize, cores: u32, mem: u64, gpus: u32) -> Cluster {
        let cluster = Cluster::new().nodes("n", count, cores, mem, gpus);
        let all = (0..count).collect();
        cluster.partition(Partition::new("batch", all))
    }

    /// Adds `count` identical nodes named `prefix1` to `prefixN`.
    #[must_use]
    pub fn nodes(mut self, prefix: &str, count: usize, cores: u32, mem: u64, gpus: u32) -> Cluster {
        for k in 1..=count {
            self.nodes.push(NodeSpec {
                name: format!("{prefix}{k}"),
                cores,
                mem,
                gpus,
            });
        }
        self
    }

    #[must_use]
    pub fn partition(mut self, partition: Partition) -> Cluster {
        self.partitions.push(partition);
        self
    }

    /// The index of the node named `name`.
    pub fn node_index(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    /// The index of the partition named `name`.
    pub fn partition_index(&self, name: &str) -> Option<usize> {
        self.partitions.iter().position(|p| p.name == name)
    }

    /// Every core of every node.
    pub fn total_cores(&self) -> u64 {
        self.nodes.iter().map(|n| u64::from(n.cores)).sum()
    }
}

/// An advance reservation: nodes held for a window of time, for the jobs
/// of named accounts that ask for it by name. With no accounts it is held
/// for no one: a maintenance window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reservation {
    pub name: String,
    pub start: Time,
    /// Its end; the window is [start, end).
    pub end: Time,
    /// Its nodes, as indices into [`Cluster::nodes`].
    pub nodes: Vec<usize>,
    /// The accounts whose jobs may use it.
    pub accounts: Vec<String>,
}

impl Reservation {
    /// A reservation of `nodes` over [`start`, `end`) for no one.
    pub fn new(name: &str, start: Time, end: Time, nodes: Vec<usize>) -> Reservation {
        Reservation {
            name: name.to_owned(),
            start,
            end,
            nodes,
            accounts: Vec::new(),
        }
    }

    /// Lets the jobs of `account` use it.
    #[must_use]
    pub fn account(mut self, account: &str) -> Reservation {
        self.accounts.push(account.to_owned());
        self
    }
}
