//! Milestone 4: training in parts, arrows (4) and (5) up to the gate.
//!
//! The training lesson's average is a map and a reduce. Each part reads
//! some of the snapshot's files and emits a [`Partial`]: the check-ins it
//! counted for each key. [`Merge`] adds the partials, keeping one entry for
//! each part, so that a part sent twice, by a retry, replaces itself
//! instead of adding. The hours of each hour of the week come from the
//! range alone, and the model divides once, at the end. All sums are whole
//! numbers, so the model is the same to the last bit for every split.
//!
//! The trait is the seam: [`Average`] is the course's model; an adapter
//! around the workers of "Data-parallel training, by hand and then with
//! DDP" implements the same trait and passes the same contract tests
//! ([`crate::trainer_contract`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::error::Error;
use crate::record::{CheckIn, Key, Kind, Lineage, Model, TimeRange};
use crate::table::Table;
use crate::week::{hour_of_week, hours_of_week};

/// What one part of a training run emits: the files it read, and the
/// check-ins it counted for each key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Partial {
    pub files: BTreeSet<String>,
    pub checkins: BTreeMap<Key, u64>,
}

/// One worker of a training run.
///
/// The contract, which [`crate::contract::trainer`] checks: `fit_part`
/// returns a partial naming exactly the files it was given, whose counts
/// depend only on the rows and not on how they are ordered or split, so
/// that the partials of any split of the rows add up to the partial of all
/// of them. It may be called again with the same input, and must give the
/// same partial.
pub trait Trainer {
    /// The partial of `rows`, the rows of the range in `files`.
    fn fit_part(&mut self, files: &[String], rows: &[CheckIn]) -> Result<Partial, Error>;
}

/// Drukte's first model: count the check-ins of kind `in` for each station
/// and hour of the week ([`hour_of_week`] of the event time). Rows of kind
/// `out` are read and not counted.
#[derive(Clone, Copy, Debug, Default)]
pub struct Average;

impl Trainer for Average {
    fn fit_part(&mut self, files: &[String], rows: &[CheckIn]) -> Result<Partial, Error> {
        let mut checkins = BTreeMap::new();
        for row in rows.iter().filter(|r| r.kind == Kind::In) {
            *checkins
                .entry((row.station_id, hour_of_week(row.event_time)))
                .or_insert(0) += 1;
        }
        Ok(Partial {
            files: files.iter().cloned().collect(),
            checkins,
        })
    }
}

/// The reduce: the partials taken so far, one for each set of files.
#[derive(Clone, Debug, Default)]
pub struct Merge {
    parts: BTreeMap<BTreeSet<String>, BTreeMap<Key, u64>>,
}

impl Merge {
    pub fn new() -> Merge {
        Merge::default()
    }

    /// Take a part's partial. A partial for exactly the files of one taken
    /// before replaces it: a retried part counts once. A partial that
    /// shares some files with another taken before, but not all, would
    /// count those files twice, and is [`Error::Conflict`]; so is one that
    /// names no file.
    pub fn take(&mut self, part: Partial) -> Result<(), Error> {
        if part.files.is_empty() {
            return Err(Error::Conflict("a part of no files".to_owned()));
        }
        if let Some(other) = self
            .parts
            .keys()
            .find(|files| **files != part.files && !files.is_disjoint(&part.files))
        {
            return Err(Error::Conflict(format!(
                "the part of {:?} overlaps the part of {:?}",
                part.files, other
            )));
        }
        self.parts.insert(part.files, part.checkins);
        Ok(())
    }

    /// Every file the partials taken so far cover.
    pub fn covered(&self) -> BTreeSet<String> {
        self.parts.keys().flatten().cloned().collect()
    }

    /// The model: the check-ins of every key summed over the parts, and the
    /// hours of `range` ([`hours_of_week`]).
    pub fn model(&self, range: TimeRange) -> Result<Model, Error> {
        let mut checkins: BTreeMap<Key, u64> = BTreeMap::new();
        for counts in self.parts.values() {
            for (key, n) in counts {
                *checkins.entry(*key).or_insert(0) += n;
            }
        }
        Ok(Model {
            checkins,
            hours: hours_of_week(range)?,
        })
    }
}

/// The files cut into at most `workers` parts, in order, none empty, whose
/// sizes differ by at most one, the larger parts first: 7 files over 3
/// workers are 3, 2 and 2. No files make no parts; 0 workers are taken as 1.
pub fn split(files: &[String], workers: usize) -> Vec<Vec<String>> {
    let parts = workers.max(1).min(files.len());
    let mut out = Vec::with_capacity(parts);
    let mut at = 0;
    for i in 0..parts {
        let size = files.len() / parts + usize::from(i < files.len() % parts);
        out.push(files[at..at + size].to_vec());
        at += size;
    }
    out
}

/// A training run's settings: what to read, how to split it, and what the
/// lineage records.
#[derive(Clone, Debug, PartialEq)]
pub struct TrainPlan {
    /// The table's name, for the lineage: `trips_events`.
    pub table: String,
    pub version: u64,
    pub range: TimeRange,
    pub workers: usize,
    /// Attempts for each part, at least 1.
    pub attempts: u32,
    pub code: String,
    pub config: String,
    pub seed: u64,
}

/// Fit a model on version `plan.version` of `table`: [`split`] the
/// snapshot's files over the workers; for each part, scan its files for the
/// range and [`Trainer::fit_part`] their rows, trying a part again, up to
/// `plan.attempts` times in all, when a scan or the fit fails; [`Merge`]
/// the partials. A part that fails every attempt fails the run with its
/// last error, and no model. The lineage names the table, the version and
/// its time, the range, the files and the rows of the range read, and the
/// plan's code, configuration and seed; its three errors are left `None`
/// for the gate.
pub fn train<T: Table + ?Sized, R: Trainer + ?Sized>(
    table: &T,
    trainer: &mut R,
    plan: &TrainPlan,
) -> Result<(Model, Lineage), Error> {
    // Check the range before any work.
    hours_of_week(plan.range)?;
    let snapshot = table.snapshot(plan.version)?;
    let mut merge = Merge::new();
    let mut rows_read = 0;
    for files in split(&snapshot.files, plan.workers) {
        let mut attempt = 0;
        loop {
            attempt += 1;
            let tried = fit_files(table, trainer, &snapshot, &files, plan.range);
            match tried {
                Ok((partial, rows)) => {
                    merge.take(partial)?;
                    rows_read += rows;
                    break;
                }
                Err(e) if attempt >= plan.attempts.max(1) => return Err(e),
                Err(_) => {}
            }
        }
    }
    if merge.covered().len() != snapshot.files.len() {
        return Err(Error::Conflict(
            "the parts do not cover the snapshot".to_owned(),
        ));
    }
    let model = merge.model(plan.range)?;
    let lineage = Lineage {
        table: plan.table.clone(),
        version: snapshot.version,
        snapshot_ms: snapshot.at_ms,
        from: plan.range.from,
        to: plan.range.to,
        files: snapshot.files.len() as u64,
        rows: rows_read,
        code: plan.code.clone(),
        config: plan.config.clone(),
        seed: plan.seed,
        mae: None,
        in_service_mae: None,
        baseline_mae: None,
    };
    Ok((model, lineage))
}

/// One attempt at one part: scan its files for the range and fit their
/// rows. Returns the partial and the rows read.
fn fit_files<T: Table + ?Sized, R: Trainer + ?Sized>(
    table: &T,
    trainer: &mut R,
    snapshot: &crate::table::Snapshot,
    files: &[String],
    range: TimeRange,
) -> Result<(Partial, u64), Error> {
    let mut rows = Vec::new();
    for file in files {
        rows.extend(table.scan(snapshot, file, range)?);
    }
    Ok((trainer.fit_part(files, &rows)?, rows.len() as u64))
}
