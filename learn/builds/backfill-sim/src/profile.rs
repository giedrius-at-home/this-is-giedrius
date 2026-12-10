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
    // Your fields. It needs each node's size, the resolution, and the
    // steps: breakpoints in ascending time, each with what every node has
    // free from it until the next.
}

impl Profile {
    /// Every node of `nodes` wholly free from `now` on. A `resolution` of
    /// 0 counts as 1.
    pub fn new(nodes: &[NodeSpec], now: Time, resolution: Time) -> Profile {
        todo!()
    }

    /// When the profile starts.
    pub fn start(&self) -> Time {
        todo!()
    }

    /// `t` rounded up to a multiple of the resolution.
    pub fn round(&self, t: Time) -> Time {
        todo!()
    }

    /// Takes `take` from `node` over [from, to). Before the start nothing
    /// is recorded. The node must have `take` free all that time.
    pub fn insert(&mut self, from: Time, to: Time, node: usize, take: Res) {
        todo!()
    }

    /// Gives back what an [`insert`](Profile::insert) with the same
    /// arguments took.
    pub fn remove(&mut self, from: Time, to: Time, node: usize, take: Res) {
        todo!()
    }

    /// What is free on `node` at `t`; before the start, what is free at it.
    pub fn free(&self, t: Time, node: usize) -> Res {
        todo!()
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
        todo!()
    }
}
