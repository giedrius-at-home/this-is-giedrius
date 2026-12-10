//! Milestone 3: the availability profile.
//!
//! What is free on each node, as a step function of future time: from the
//! profile's start (`now`) every node is wholly free until something is
//! inserted. A backfill pass builds one from the running jobs, each held
//! until the end of its TIME LIMIT (start + limit, not now + limit, and
//! not its real end, which no scheduler knows), then asks it, job by job,
//! for the earliest time a job fits, and inserts each reservation it makes.
//!
//! Intervals are half-open: something inserted over [from, to) is gone at
//! `to`, so a job may start in the very second another ends.
//!
//! The profile has a resolution, `bf_resolution`: the window a search
//! tests for a job of limit L starting at t is [t, r(t + L)), where r
//! rounds up to a multiple of the resolution (counted from time 0). With
//! a resolution of 1 the window is exact. Insertions are not rounded: the
//! caller rounds what it inserts.

use crate::Time;
use crate::cluster::{Ask, Res};
use crate::model::NodeSpec;

/// Nodes that a job may not use over [from, to), unless it holds the
/// advance reservation they belong to (milestone 7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub from: Time,
    pub to: Time,
    pub nodes: Vec<usize>,
}

/// Free cores, memory and GPUs on each node over future time.
#[derive(Clone, Debug)]
pub struct Profile {
    caps: Vec<NodeSpec>,
    resolution: Time,
    /// Breakpoints in ascending time: from each one's time until the next
    /// one's, each node has this free. The first is at the start.
    steps: Vec<(Time, Vec<Res>)>,
}

impl Profile {
    /// Every node of `nodes` wholly free from `now` on. A `resolution` of
    /// 0 counts as 1.
    pub fn new(nodes: &[NodeSpec], now: Time, resolution: Time) -> Profile {
        Profile {
            caps: nodes.to_vec(),
            resolution: resolution.max(1),
            steps: vec![(now, nodes.iter().map(Res::of).collect())],
        }
    }

    /// When the profile starts.
    pub fn start(&self) -> Time {
        self.steps[0].0
    }

    /// `t` rounded up to a multiple of the resolution.
    pub fn round(&self, t: Time) -> Time {
        t.div_ceil(self.resolution) * self.resolution
    }

    /// The index of the step that holds `t` (`t` at or after the start),
    /// splitting a step there if none begins at `t`.
    fn split(&mut self, t: Time) -> usize {
        let at = self.steps.partition_point(|(time, _)| *time <= t) - 1;
        if self.steps[at].0 == t {
            return at;
        }
        let free = self.steps[at].1.clone();
        self.steps.insert(at + 1, (t, free));
        at + 1
    }

    /// Applies `change` to `node` over [from, to), clamped to the start.
    fn change(&mut self, from: Time, to: Time, node: usize, change: impl Fn(&Res) -> Res) {
        let from = from.max(self.start());
        if to <= from {
            return;
        }
        let first = self.split(from);
        let last = self.split(to);
        for (_, free) in &mut self.steps[first..last] {
            free[node] = change(&free[node]);
        }
    }

    /// Takes `take` from `node` over [from, to). Before the start nothing
    /// is recorded. The node must have `take` free all that time.
    pub fn insert(&mut self, from: Time, to: Time, node: usize, take: Res) {
        self.change(from, to, node, |free| free.minus(&take));
    }

    /// Gives back what an [`insert`](Profile::insert) with the same
    /// arguments took.
    pub fn remove(&mut self, from: Time, to: Time, node: usize, take: Res) {
        self.change(from, to, node, |free| free.plus(&take));
    }

    /// What is free on `node` at `t`; before the start, what is free at it.
    pub fn free(&self, t: Time, node: usize) -> Res {
        let at = self.steps.partition_point(|(time, _)| *time <= t).max(1) - 1;
        self.steps[at].1[node]
    }

    /// For each step, the index of the first step at or after it in which
    /// `node` does not have `need` free (the number of steps if none).
    fn first_short(&self, node: usize, need: &Res) -> Vec<usize> {
        let n = self.steps.len();
        let mut next = vec![n; n + 1];
        for i in (0..n).rev() {
            next[i] = if self.steps[i].1[node].covers(need) {
                next[i + 1]
            } else {
                i
            };
        }
        next
    }

    /// The earliest time t, with `after` ≤ t ≤ `latest`, at which `ask`
    /// fits for `limit` seconds: `ask.nodes` of the `nodes` given each
    /// have what the job takes on it free over [t, r(t + limit)) and none
    /// of them is in a block that overlaps that window. Returns t and the
    /// first such nodes in the order of `nodes`.
    ///
    /// The times tried are `after` (or the start, if `after` is before
    /// it), every breakpoint and every block end after it, in order; no
    /// other time can be the earliest. `None` if no time up to `latest`
    /// fits.
    pub fn earliest(
        &self,
        ask: &Ask,
        limit: Time,
        nodes: &[usize],
        after: Time,
        latest: Time,
        blocks: &[Block],
    ) -> Option<(Time, Vec<usize>)> {
        let after = after.max(self.start());
        let mut times: Vec<Time> = self
            .steps
            .iter()
            .map(|(t, _)| *t)
            .chain(blocks.iter().map(|b| b.to))
            .filter(|&t| t > after && t <= latest)
            .collect();
        times.push(after);
        times.sort_unstable();
        times.dedup();
        // Worked out once for the whole search: where each node offered
        // first falls short of what the job takes on it, from each step.
        let short: Vec<Vec<usize>> = nodes
            .iter()
            .map(|&n| self.first_short(n, &ask.take_on(&self.caps[n])))
            .collect();
        for t in times.into_iter().filter(|&t| t <= latest) {
            let end = self.round(t + limit);
            let at = self.steps.partition_point(|(time, _)| *time <= t) - 1;
            let chosen: Vec<usize> = nodes
                .iter()
                .zip(&short)
                .filter(|&(n, short)| {
                    // Free over [t, end): no step from t's up to end falls
                    // short, and no block covers the node in that window.
                    let fits = self
                        .steps
                        .get(short[at])
                        .is_none_or(|(time, _)| *time >= end);
                    fits && !blocks
                        .iter()
                        .any(|b| b.from < end && b.to > t && b.nodes.contains(n))
                })
                .map(|(&n, _)| n)
                .take(ask.nodes as usize)
                .collect();
            if chosen.len() == ask.nodes as usize {
                return Some((t, chosen));
            }
        }
        None
    }
}
