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

#[derive(Clone, Debug)]
struct Series {
    labels: Labels,
    chunks: Vec<Chunk>,
    last: Option<(i64, u64)>,
}

/// The time-series store.
#[derive(Clone, Debug, Default)]
pub struct Store {
    series: Vec<Series>,
    by_labels: HashMap<Labels, SeriesId>,
    postings: HashMap<(String, String), Vec<SeriesId>>,
    samples: u64,
}

impl Store {
    pub fn new() -> Store {
        Store::default()
    }

    /// Appends one sample to the series named by `labels`, creating the
    /// series (and its postings) the first time.
    pub fn append(&mut self, labels: &Labels, t: i64, v: f64) -> Result<SeriesId, AppendError> {
        let id = match self.by_labels.get(labels) {
            Some(id) => *id,
            None => {
                let id = self.series.len() as SeriesId;
                for (name, value) in labels.iter() {
                    self.postings
                        .entry((name.to_owned(), value.to_owned()))
                        .or_default()
                        .push(id);
                }
                self.by_labels.insert(labels.clone(), id);
                self.series.push(Series {
                    labels: labels.clone(),
                    chunks: Vec::new(),
                    last: None,
                });
                id
            }
        };
        let series = &mut self.series[id as usize];
        if let Some((last_t, last_v)) = series.last {
            if t < last_t {
                return Err(AppendError::OutOfOrder);
            }
            if t == last_t {
                return if last_v == v.to_bits() {
                    Ok(id)
                } else {
                    Err(AppendError::Duplicate)
                };
            }
        }
        if series
            .chunks
            .last()
            .is_none_or(|c| c.len() >= crate::chunk::MAX_SAMPLES)
        {
            series.chunks.push(Chunk::new());
        }
        series
            .chunks
            .last_mut()
            .expect("a chunk was just made")
            .append(t, v)
            .expect("in order and not full");
        series.last = Some((t, v.to_bits()));
        self.samples += 1;
        Ok(id)
    }

    /// The id of the series with exactly these labels.
    pub fn lookup(&self, labels: &Labels) -> Option<SeriesId> {
        self.by_labels.get(labels).copied()
    }

    /// A series' labels.
    pub fn labels(&self, id: SeriesId) -> &Labels {
        &self.series[id as usize].labels
    }

    /// The postings of `name="value"`: the ids of the series with that
    /// label, in increasing order (empty if none).
    pub fn postings(&self, name: &str, value: &str) -> &[SeriesId] {
        self.postings
            .get(&(name.to_owned(), value.to_owned()))
            .map_or(&[], Vec::as_slice)
    }

    /// The series every matcher matches, in increasing order of id.
    pub fn select(&self, matchers: &[Matcher]) -> Vec<SeriesId> {
        let mut candidates: Option<Vec<SeriesId>> = None;
        for m in matchers
            .iter()
            .filter(|m| m.op == MatchOp::Equal && !m.value.is_empty())
        {
            let list = self.postings(&m.name, &m.value);
            candidates = Some(match candidates {
                None => list.to_vec(),
                Some(c) => intersect(&c, list),
            });
        }
        let candidates = candidates.unwrap_or_else(|| (0..self.series.len() as SeriesId).collect());
        candidates
            .into_iter()
            .filter(|id| {
                let labels = self.labels(*id);
                matchers.iter().all(|m| m.matches_labels(labels))
            })
            .collect()
    }

    /// A series' samples with `mint < t <= maxt`, in time order, stale
    /// markers included.
    pub fn samples(&self, id: SeriesId, mint: i64, maxt: i64) -> Vec<(i64, f64)> {
        let mut out = Vec::new();
        for chunk in &self.series[id as usize].chunks {
            let (Some(lo), Some(hi)) = (chunk.min_time(), chunk.max_time()) else {
                continue;
            };
            if hi <= mint || lo > maxt {
                continue;
            }
            out.extend(
                chunk
                    .samples()
                    .into_iter()
                    .filter(|(t, _)| *t > mint && *t <= maxt),
            );
        }
        out
    }

    /// Drops every chunk whose last sample is older than `t` (a retention
    /// of `now − t`). The series and the index stay.
    pub fn truncate_before(&mut self, t: i64) {
        for series in &mut self.series {
            let keep = series.chunks.len().saturating_sub(1);
            let mut at = 0;
            series.chunks.retain(|c| {
                at += 1;
                at > keep || c.max_time().is_some_and(|m| m >= t)
            });
        }
    }

    /// The number of series.
    pub fn len(&self) -> usize {
        self.series.len()
    }

    pub fn is_empty(&self) -> bool {
        self.series.is_empty()
    }

    /// Series, samples appended, chunks and their bytes.
    pub fn stats(&self) -> StoreStats {
        let mut stats = StoreStats {
            series: self.series.len(),
            samples: self.samples,
            ..StoreStats::default()
        };
        for s in &self.series {
            stats.chunks += s.chunks.len();
            stats.chunk_bytes += s.chunks.iter().map(|c| c.bytes().len() as u64).sum::<u64>();
        }
        stats
    }
}

/// The ids in both sorted lists.
fn intersect(a: &[SeriesId], b: &[SeriesId]) -> Vec<SeriesId> {
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                out.push(a[i]);
                i += 1;
                j += 1;
            }
        }
    }
    out
}
