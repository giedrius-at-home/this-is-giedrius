//! GIVEN: the scheduler's settings. You do not write this module.
//!
//! The names and the units are those of Slurm 26.11's `slurm.conf`:
//! `SchedulerParameters=bf_interval=30,bf_window=1440,bf_resolution=60,bf_max_job_test=500`
//! and the `Priority*` parameters. [`Config::default`] and
//! [`PriorityConfig::default`] hold the defaults as `slurm.conf.html`
//! (26.11) gives them, read on 10 December 2026. [`Config::exact`] turns
//! the rounding off, for tests that count seconds.

use crate::Time;

/// How the scheduler starts jobs and how many it plans for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// First come, first served: jobs in queue order; the first that
    /// cannot start stops its partition, as Slurm's main scheduler does
    /// ("once any job ... in a partition is left pending, no other jobs in
    /// that partition will be scheduled"). No plan, no backfill.
    Fcfs,
    /// EASY backfill: a reservation for the first job of each partition
    /// that cannot start; any other job starts if it fits now without
    /// touching a reservation. Slurm's `bf_job_part_count_reserve=1`.
    Easy,
    /// Conservative backfill as Mu'alem and Feitelson describe it: every
    /// job tested gets a reservation, keeps it, and at each pass may only
    /// move it earlier. No job starts later than the first reservation it
    /// was given.
    Conservative,
    /// Slurm's default, `bf_job_part_count_reserve=0`: every job tested
    /// gets a reservation, and every pass plans all of them again from
    /// nothing, in priority order. A reservation may move later.
    Replan,
}

impl Policy {
    /// The policy named `fcfs`, `easy`, `conservative` or `replan`.
    pub fn parse(name: &str) -> Option<Policy> {
        match name {
            "fcfs" => Some(Policy::Fcfs),
            "easy" => Some(Policy::Easy),
            "conservative" => Some(Policy::Conservative),
            "replan" => Some(Policy::Replan),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Policy::Fcfs => "fcfs",
            Policy::Easy => "easy",
            Policy::Conservative => "conservative",
            Policy::Replan => "replan",
        }
    }
}

/// The scheduler's settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub policy: Policy,
    /// `bf_interval`: a pass runs at every multiple of this many seconds
    /// while a job waits, besides the passes at events. 0: passes at
    /// events only. Slurm's default: 30.
    pub bf_interval: Time,
    /// `bf_window`, in MINUTES as in `slurm.conf`: a job whose earliest
    /// start is more than this far ahead gets no reservation. Default 1440.
    pub bf_window: Time,
    /// `bf_resolution`, in seconds: the ends of jobs and reservations in
    /// the plan are rounded up to a multiple of it. 1: exact. Default 60.
    pub bf_resolution: Time,
    /// `bf_max_job_test`: how many jobs a backfill pass tests, from the
    /// top of the queue. Default 500.
    pub bf_max_job_test: usize,
    pub priority: PriorityConfig,
}

impl Default for Config {
    /// Slurm 26.11's defaults: `Replan` (`bf_job_part_count_reserve=0`),
    /// `bf_interval=30`, `bf_window=1440`, `bf_resolution=60`,
    /// `bf_max_job_test=500`, and [`PriorityConfig::default`].
    fn default() -> Config {
        Config {
            policy: Policy::Replan,
            bf_interval: 30,
            bf_window: 1440,
            bf_resolution: 60,
            bf_max_job_test: 500,
            priority: PriorityConfig::default(),
        }
    }
}

impl Config {
    /// `policy` with passes at events only, exact times
    /// (`bf_resolution=1`), a window of 30 days (43 200 minutes, the
    /// largest `slurm.conf` allows) and the default depth.
    pub fn exact(policy: Policy) -> Config {
        Config {
            policy,
            bf_interval: 0,
            bf_window: 43_200,
            bf_resolution: 1,
            ..Config::default()
        }
    }
}

/// `PriorityWeight*`. Each defaults to 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Weights {
    pub age: u32,
    pub fairshare: u32,
    pub job_size: u32,
    pub partition: u32,
}

/// Which fair-share algorithm: Fair Tree, Slurm's default since 19.05, or
/// the classic one (`PriorityFlags=NO_FAIR_TREE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    FairTree,
    Classic,
}

/// An account of the fair-share tree: its shares (`fairshare=` in
/// `sacctmgr`) and its users, each with their shares. The tree has two
/// levels: accounts under the root, users under the accounts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub shares: u32,
    pub users: Vec<(String, u32)>,
}

impl Account {
    pub fn new(name: &str, shares: u32) -> Account {
        Account {
            name: name.to_owned(),
            shares,
            users: Vec::new(),
        }
    }

    #[must_use]
    pub fn user(mut self, name: &str, shares: u32) -> Account {
        self.users.push((name.to_owned(), shares));
        self
    }
}

/// `priority/multifactor`'s settings.
#[derive(Clone, Debug, PartialEq)]
pub struct PriorityConfig {
    pub weights: Weights,
    /// `PriorityMaxAge`: the wait at which the age factor reaches 1.
    /// Default 7 days.
    pub max_age: Time,
    /// `PriorityDecayHalfLife`: usage halves over this time; 0: no decay.
    /// Default 7 days.
    pub half_life: Time,
    /// `PriorityCalcPeriod`, in SECONDS here (minutes in `slurm.conf`):
    /// usage is charged and decayed at every multiple of it. Default 300.
    pub calc_period: Time,
    pub algorithm: Algorithm,
    /// The fair-share tree. Empty: no associations, every fair-share
    /// factor 0, and any account and user may submit.
    pub accounts: Vec<Account>,
}

impl Default for PriorityConfig {
    fn default() -> PriorityConfig {
        PriorityConfig {
            weights: Weights::default(),
            max_age: 7 * 86_400,
            half_life: 7 * 86_400,
            calc_period: 300,
            algorithm: Algorithm::FairTree,
            accounts: Vec::new(),
        }
    }
}
