//! Milestone 2: the store, series by their labels, an inverted index, and
//! chunks.
//!
//! Each distinct label set (the metric name among the labels) is one
//! series, with a [`SeriesId`] given in the order series are first seen.
//! The inverted index maps each label pair `name="value"` to its
//! **postings**, the ids of the series that carry it, in increasing order;
//! [`Store::select`] intersects the postings of a selector's equality
//! matchers and only then checks the other matchers, so it never scans
//! every series when an equality narrows them. A matcher on a label the
//! series lacks compares against `""`, as in Prometheus: `x{a=""}` selects
//! the `x` series without `a`.
//!
//! A series' samples are kept in [`Chunk`]s: a new chunk is cut when the
//! last one holds [`crate::chunk::MAX_SAMPLES`]. (Prometheus's head also
//! cuts chunks at time boundaries; this build counts samples only.) A
//! sample older than the series' last is refused; one at the same time
//! with the same bits is a no-op, with other bits an error, as Prometheus's
//! head does it. The stale marker is stored as a sample like any other.

use std::collections::HashMap;

use crate::Labels;
use crate::chunk::Chunk;
use crate::promql::{MatchOp, Matcher};

/// A series' number in the store.
pub type SeriesId = u32;

/// Why a sample was not stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppendError {
    /// Older than the series' last sample.
    OutOfOrder,
    /// At the same time as the last sample, with another value.
    Duplicate,
}

/// What the store holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoreStats {
    pub series: usize,
    pub samples: u64,
    pub chunks: usize,
    /// The bytes of every chunk, headers included.
    pub chunk_bytes: u64,
}

/// The time-series store.
#[derive(Clone, Debug, Default)]
pub struct Store {
    // Your fields: the series, their chunks, and the postings.
}

impl Store {
    pub fn new() -> Store {
        todo!()
    }

    /// Appends one sample to the series named by `labels`, creating the
    /// series (and its postings) the first time.
    pub fn append(&mut self, labels: &Labels, t: i64, v: f64) -> Result<SeriesId, AppendError> {
        todo!()
    }

    /// The id of the series with exactly these labels.
    pub fn lookup(&self, labels: &Labels) -> Option<SeriesId> {
        todo!()
    }

    /// A series' labels.
    pub fn labels(&self, id: SeriesId) -> &Labels {
        todo!()
    }

    /// The postings of `name="value"`: the ids of the series with that
    /// label, in increasing order (empty if none).
    pub fn postings(&self, name: &str, value: &str) -> &[SeriesId] {
        todo!()
    }

    /// The series every matcher matches, in increasing order of id.
    pub fn select(&self, matchers: &[Matcher]) -> Vec<SeriesId> {
        todo!()
    }

    /// A series' samples with `mint < t <= maxt`, in time order, stale
    /// markers included.
    pub fn samples(&self, id: SeriesId, mint: i64, maxt: i64) -> Vec<(i64, f64)> {
        todo!()
    }

    /// Drops every chunk whose last sample is older than `t` (a retention
    /// of `now − t`). The series and the index stay.
    pub fn truncate_before(&mut self, t: i64) {
        todo!()
    }

    /// The number of series.
    pub fn len(&self) -> usize {
        todo!()
    }

    pub fn is_empty(&self) -> bool {
        todo!()
    }

    /// Series, samples appended, chunks and their bytes.
    pub fn stats(&self) -> StoreStats {
        todo!()
    }
}
