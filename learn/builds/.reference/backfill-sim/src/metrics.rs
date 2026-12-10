//! Milestone 8: what a run is measured by.
//!
//! For each job that ran: its wait (start − submit), its response (end −
//! submit) and its bounded slowdown. Slowdown is response over run time;
//! a job of a second that waited a minute would have a slowdown of 61 and
//! swamp every mean, so bounded slowdown divides by the run time or a
//! threshold, whichever is larger, and is never below 1:
//!
//! ```text
//! bounded slowdown = max(1, (wait + run) / max(run, threshold))
//! ```
//!
//! with run = end − start, the time it really held its nodes, and a
//! threshold of 10 s. The name and idea are from Feitelson, Rudolph,
//! Schwiegelshohn, Sevcik and Wong, "Theory and practice in parallel job
//! scheduling" (JSSPP 1997, LNCS 1291); the form with max(…, 1) and the
//! 10 s threshold are from Feitelson, "Metrics for parallel job scheduling
//! and their convergence" (JSSPP 2001, LNCS 2221), which tried 10 s, 1 min
//! and 10 min, and 10 s is the threshold Mu'alem and Feitelson used (IEEE
//! TPDS 12(6), 2001).
//!
//! For the run as a whole: the makespan, from the first submission to the
//! last end, and the utilisation, the core-seconds the jobs held over the
//! cluster's cores times the makespan.

use crate::Time;
use crate::model::Cluster;
use crate::sim::JobRecord;

/// The threshold of bounded slowdown, in seconds.
pub const BSLD_THRESHOLD: Time = 10;

/// `max(1, (wait + run) / max(run, threshold))`.
pub fn bounded_slowdown(wait: Time, run: Time, threshold: Time) -> f64 {
    let bound = run.max(threshold).max(1);
    ((wait + run) as f64 / bound as f64).max(1.0)
}

/// A run, summed up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    /// Jobs that ended.
    pub jobs: usize,
    /// Jobs that never ended (never started, or still running).
    pub unfinished: usize,
    /// Jobs that ended at their limit.
    pub timeouts: usize,
    pub mean_wait: f64,
    pub max_wait: Time,
    pub mean_response: f64,
    pub mean_bsld: f64,
    /// From the earliest submission to the latest end, over the jobs that
    /// ended (0 if none did).
    pub makespan: Time,
    /// Core-seconds held by the jobs that ended, over the cluster's cores
    /// times the makespan (0 if the makespan is 0).
    pub utilisation: f64,
}

/// Sums up `records` on `cluster`, with [`BSLD_THRESHOLD`].
pub fn summarise(records: &[&JobRecord], cluster: &Cluster) -> Summary {
    let mut s = Summary::default();
    let (mut wait, mut response, mut bsld, mut held) = (0.0, 0.0, 0.0, 0.0);
    let (mut first, mut last) = (Time::MAX, 0);
    for r in records {
        let (Some(start), Some(end)) = (r.start, r.end) else {
            s.unfinished += 1;
            continue;
        };
        let submit = r.job.submit;
        s.jobs += 1;
        if r.state == crate::sim::State::Timeout {
            s.timeouts += 1;
        }
        wait += (start - submit) as f64;
        response += (end - submit) as f64;
        bsld += bounded_slowdown(start - submit, end - start, BSLD_THRESHOLD);
        held += r.cores as f64 * (end - start) as f64;
        s.max_wait = s.max_wait.max(start - submit);
        first = first.min(submit);
        last = last.max(end);
    }
    if s.jobs > 0 {
        let n = s.jobs as f64;
        s.mean_wait = wait / n;
        s.mean_response = response / n;
        s.mean_bsld = bsld / n;
        s.makespan = last - first;
    }
    if s.makespan > 0 {
        s.utilisation = held / (cluster.total_cores() as f64 * s.makespan as f64);
    }
    s
}
