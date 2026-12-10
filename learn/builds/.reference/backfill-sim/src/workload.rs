//! GIVEN: a workload generator, and a writer of the Standard Workload
//! Format. You do not write this module.
//!
//! [`generate`] makes a stream of jobs from a seed, by these stated rules,
//! so that a measurement names its workload by a seed and a size:
//!
//! - arrivals are a Poisson process: the gaps are exponential with mean
//!   [`Workload::mean_gap`], and the first job arrives at 0;
//! - with probability 0.4 a job is one node with 1, 2, 4, ... cores (a
//!   power of two up to the node's cores, each equally likely); otherwise
//!   it takes whole nodes, 2, 4, ... up to half the cluster, each power
//!   equally likely;
//! - its time limit is one of [`Workload::limits`], each equally likely;
//! - with probability [`Workload::timeout_share`] it would run 10 minutes
//!   past its limit (and so ends in `TIMEOUT`); otherwise it runs a
//!   fraction of its limit drawn uniformly from 5% to 100%, at least 1 s;
//! - its user is one of `u1` to `uN`, each equally likely, and user `uk`
//!   charges account `g((k − 1) mod A + 1)`.
//!
//! The draws are made in that order, job by job, so the same seed and
//! the same [`Workload`] give the same jobs.

use crate::Time;
use crate::model::Job;
use crate::rng::Rng;

/// What to generate.
#[derive(Clone, Debug, PartialEq)]
pub struct Workload {
    pub jobs: usize,
    /// The cluster's nodes and cores per node, which bound job sizes.
    pub nodes: u32,
    pub cores: u32,
    /// The mean gap between arrivals.
    pub mean_gap: Time,
    pub users: u32,
    pub accounts: u32,
    /// The time limits to draw from.
    pub limits: Vec<Time>,
    /// The share of jobs that run past their limit.
    pub timeout_share: f64,
}

impl Default for Workload {
    /// 2 000 jobs for 32 nodes of 64 cores, a mean gap of 40 minutes, 8
    /// users in 2 accounts, limits of 30 minutes to a day, 5% timeouts.
    fn default() -> Workload {
        Workload {
            jobs: 2000,
            nodes: 32,
            cores: 64,
            mean_gap: 2400,
            users: 8,
            accounts: 2,
            limits: vec![1800, 3600, 7200, 14_400, 28_800, 86_400],
            timeout_share: 0.05,
        }
    }
}

/// The largest k with 2^k ≤ n (0 for n ≤ 1).
fn log2(n: u32) -> u32 {
    if n <= 1 { 0 } else { 31 - n.leading_zeros() }
}

/// The jobs of `workload`, made from `seed`, with ids 1, 2, 3, ...
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn generate(workload: &Workload, seed: u64) -> Vec<Job> {
    let mut rng = Rng::new(seed);
    let mut submit = 0;
    let mut jobs = Vec::with_capacity(workload.jobs);
    for i in 0..workload.jobs {
        if i > 0 {
            submit += rng.exponential(workload.mean_gap);
        }
        let (nodes, cores) = if rng.chance(0.4) || workload.nodes < 4 {
            let k = rng.below(u64::from(log2(workload.cores)) + 1) as u32;
            (1, (1u32 << k).min(workload.cores))
        } else {
            let k = 1 + rng.below(u64::from(log2(workload.nodes) - 1)) as u32;
            (1u32 << k, workload.cores)
        };
        let limit = workload.limits[rng.below(workload.limits.len() as u64) as usize];
        let run = if rng.chance(workload.timeout_share) {
            limit + 600
        } else {
            let f = 0.05 + 0.95 * rng.next_f64();
            ((limit as f64 * f).round() as Time).max(1)
        };
        let user = 1 + rng.below(u64::from(workload.users)) as u32;
        let account = (user - 1) % workload.accounts + 1;
        let id = i as u64 + 1;
        jobs.push(
            Job::new(id, submit, nodes, limit, run)
                .cores(cores)
                .by(&format!("g{account}"), &format!("u{user}"))
                .named(&format!("j{id}")),
        );
    }
    jobs
}

/// How the time limits of a workload are set for a measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limits {
    /// As the jobs give them.
    Given,
    /// Equal to each job's run time: perfect estimates, and no timeouts.
    Honest,
    /// Twice what the jobs give.
    Doubled,
}

/// The same jobs with their limits set as `limits` says.
pub fn with_limits(jobs: &[Job], limits: Limits) -> Vec<Job> {
    jobs.iter()
        .map(|job| {
            let mut job = job.clone();
            job.limit = match limits {
                Limits::Given => job.limit,
                Limits::Honest => Some(job.run.max(1)),
                Limits::Doubled => job.limit.map(|l| 2 * l),
            };
            job
        })
        .collect()
}

/// `jobs` as a Standard Workload Format file: header comments, then one
/// line of 18 fields a job. A job's processors are its nodes times its
/// cores; wait, CPU time, memory, executable, queue, partition and the
/// two dependency fields are unknown (-1). The user and the account must
/// be `u<number>` and `g<number>`, as [`generate`] names them.
pub fn to_swf(jobs: &[Job], note: &str) -> String {
    let number = |s: &str| s[1..].parse::<i64>().unwrap_or(-1);
    let mut out = String::new();
    out.push_str("; Version: 2.2\n");
    out.push_str("; Computer: backfill-sim generator\n");
    out.push_str(&format!("; MaxJobs: {}\n", jobs.len()));
    out.push_str(&format!("; Note: {note}\n"));
    for job in jobs {
        let procs = u64::from(job.nodes) * u64::from(job.cores);
        let limit = job.limit.map_or(-1, |l| l as i64);
        out.push_str(&format!(
            "{} {} -1 {} {procs} -1 -1 {procs} {limit} -1 1 {} {} -1 -1 -1 -1 -1\n",
            job.id,
            job.submit,
            job.run,
            number(&job.user),
            number(&job.account),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log2_of_powers() {
        assert_eq!([1, 2, 3, 4, 64, 100].map(log2), [0, 1, 1, 2, 6, 6]);
    }
}
