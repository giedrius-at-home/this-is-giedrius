//! Milestone 3: the ingest loop, arrow (2) and (3): from the log to the
//! table, effectively once.
//!
//! The data lesson's writer: poll a batch from a partition, check its
//! records, drop the check-ins a gate sent twice, and commit the rest with
//! the writer id of the partition and, as the sequence, the next offset not
//! yet read. The table is where the position lives: a writer that starts,
//! or starts again after a crash at any point, reads each partition's
//! sequence from the table and goes on from there. No consumer offset is
//! needed for correctness. A batch that was committed but whose answer was
//! lost is not read again; a batch that was not committed is.

use std::collections::BTreeMap;

use crate::error::Error;
use crate::log::{EventLog, partition_for};
use crate::record::{CheckIn, Kind, TimeRange};
use crate::table::{Batch, Commit, Table};

/// How far back in event time a key is remembered to drop a check-in sent
/// twice: an hour, the data lesson's choice, since a gate retries within
/// minutes.
pub const WINDOW_S: i64 = 3600;

/// The writer id of `partition`: `drukte-writer/checkins/<partition>`.
pub fn writer_id(partition: u32) -> String {
    format!("drukte-writer/checkins/{partition}")
}

/// A record that failed the schema check, kept with where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quarantined {
    pub partition: u32,
    pub offset: u64,
    pub reason: String,
}

/// What one step did: one batch of one partition.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    /// The partition read, or `None` if every partition was caught up.
    pub partition: Option<u32>,
    /// Records read: always `rows.len() + duplicates + quarantined.len()`,
    /// the data lesson's count against the offsets.
    pub read: u64,
    /// The rows this step committed, in offset order.
    pub rows: Vec<CheckIn>,
    /// Check-ins dropped because their key was seen within the window.
    pub duplicates: u64,
    pub quarantined: Vec<Quarantined>,
    /// The table's version after the step (unchanged for a step that read
    /// nothing).
    pub version: u64,
}

/// The writer between the log and the table.
///
/// It holds, for each partition, the next offset to read, and the keys of
/// the check-ins committed at event times of at least that partition's
/// newest event time less [`WINDOW_S`] (the edge included): the window is
/// measured from the newest committed event time, not from the incoming
/// record's. Both are rebuilt from the table by [`Ingest::start`], so a
/// crashed writer is replaced by starting a new one.
#[derive(Debug)]
pub struct Ingest {
    batch: usize,
    positions: Vec<u64>,
    /// For each partition: the keys seen, with their event times.
    seen: Vec<BTreeMap<(u64, Kind), i64>>,
    /// For each partition: the newest event time seen.
    newest: Vec<i64>,
    /// The partition the next step starts looking at.
    next: u32,
}

impl Ingest {
    /// A writer that reads batches of at most `batch` records (at least 1),
    /// starting each partition of `log` at the sequence the table holds for
    /// its writer id, or at 0. The window of keys is rebuilt from the rows
    /// of the table's newest snapshot.
    pub fn start<L: EventLog + ?Sized, T: Table + ?Sized>(
        log: &L,
        table: &T,
        batch: usize,
    ) -> Result<Ingest, Error> {
        let partitions = log.partitions();
        let mut positions = Vec::new();
        for p in 0..partitions {
            positions.push(table.sequence(&writer_id(p))?.unwrap_or(0));
        }
        let mut ingest = Ingest {
            batch: batch.max(1),
            positions,
            seen: vec![BTreeMap::new(); partitions as usize],
            newest: vec![i64::MIN; partitions as usize],
            next: 0,
        };
        let snapshot = table.snapshot(table.latest()?)?;
        for file in &snapshot.files {
            for row in table.scan(&snapshot, file, TimeRange::ALL)? {
                let p = partition_for(row.station_id, partitions);
                ingest.remember(p, &row);
            }
        }
        for p in 0..partitions {
            ingest.forget(p);
        }
        Ok(ingest)
    }

    /// The next offset to read in each partition.
    pub fn positions(&self) -> &[u64] {
        &self.positions
    }

    /// Records in the log not yet read: the sum over the partitions of the
    /// end offset minus the position. The lag of the data lesson, in
    /// records.
    pub fn lag<L: EventLog + ?Sized>(&self, log: &L) -> Result<u64, Error> {
        let mut lag = 0;
        for (p, position) in self.positions.iter().enumerate() {
            lag += log.end_offset(p as u32)?.saturating_sub(*position);
        }
        Ok(lag)
    }

    /// One batch: the first partition with records to read, looking from
    /// the one after the partition of the last step, round the partitions.
    /// Find it with `read` alone: a running writer's step makes no other
    /// call to the log or the table before its commit (milestone 8's drill
    /// counts on it).
    /// Read at most `batch` records from its position; quarantine those
    /// that fail [`CheckIn::decode`]; drop and count a check-in whose
    /// [`CheckIn::key`] was committed, or comes earlier in this batch,
    /// within the window; commit the rest as one [`Batch`] of
    /// [`writer_id`] with the sequence one past the last offset read and
    /// the time `now_ms`. Only after the commit succeeds (or is skipped,
    /// because it was in already) do the position and the window move.
    ///
    /// An error from the log or the table is returned as it is, and leaves
    /// the writer as it was before the step; the caller may step again, or
    /// drop the writer and start a new one.
    pub fn step<L: EventLog + ?Sized, T: Table + ?Sized>(
        &mut self,
        log: &L,
        table: &mut T,
        now_ms: i64,
    ) -> Result<Step, Error> {
        let partitions = self.positions.len() as u32;
        for i in 0..partitions {
            let p = (self.next + i) % partitions;
            let entries = log.read(p, self.positions[p as usize], self.batch)?;
            let Some(last) = entries.last() else {
                continue;
            };
            let sequence = last.offset + 1;
            let mut step = Step {
                partition: Some(p),
                read: entries.len() as u64,
                ..Step::default()
            };
            let mut fresh: BTreeMap<(u64, Kind), i64> = BTreeMap::new();
            for entry in &entries {
                match CheckIn::decode(&entry.value) {
                    Err(e) => step.quarantined.push(Quarantined {
                        partition: p,
                        offset: entry.offset,
                        reason: e.to_string(),
                    }),
                    Ok(row) => {
                        if self.seen[p as usize].contains_key(&row.key())
                            || fresh.contains_key(&row.key())
                        {
                            step.duplicates += 1;
                        } else {
                            fresh.insert(row.key(), row.event_time);
                            step.rows.push(row);
                        }
                    }
                }
            }
            let batch = Batch {
                writer: writer_id(p),
                sequence,
                at_ms: now_ms,
                rows: step.rows.clone(),
            };
            match table.commit(&batch)? {
                Commit::New { version } => step.version = version,
                // In already, by an earlier attempt whose answer was lost.
                Commit::Skipped { .. } => step.version = table.latest()?,
            }
            self.positions[p as usize] = sequence;
            for row in &step.rows {
                self.remember(p, row);
            }
            self.forget(p);
            self.next = (p + 1) % partitions;
            return Ok(step);
        }
        Ok(Step {
            version: table.latest()?,
            ..Step::default()
        })
    }

    /// Step until every partition is read to its end offset, at most
    /// `max_steps` steps, and return the steps that read something. Stops
    /// at the first error.
    pub fn catch_up<L: EventLog + ?Sized, T: Table + ?Sized>(
        &mut self,
        log: &L,
        table: &mut T,
        now_ms: i64,
        max_steps: usize,
    ) -> Result<Vec<Step>, Error> {
        let mut steps = Vec::new();
        for _ in 0..max_steps {
            let step = self.step(log, table, now_ms)?;
            if step.partition.is_none() {
                break;
            }
            steps.push(step);
        }
        Ok(steps)
    }

    fn remember(&mut self, p: u32, row: &CheckIn) {
        let p = p as usize;
        self.seen[p].insert(row.key(), row.event_time);
        self.newest[p] = self.newest[p].max(row.event_time);
    }

    fn forget(&mut self, p: u32) {
        let p = p as usize;
        let oldest = self.newest[p].saturating_sub(WINDOW_S);
        self.seen[p].retain(|_, t| *t >= oldest);
    }
}
