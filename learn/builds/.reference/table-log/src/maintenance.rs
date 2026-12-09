//! Milestone 7: compaction and vacuum.
//!
//! Two jobs every Delta table needs and that the lesson *Compaction,
//! clustering and data skipping* and the lesson *Snapshots and time
//! travel* explain: packing small files into large ones (`OPTIMIZE`), and
//! deleting the files no version that is still kept needs (`VACUUM`).
//!
//! # Compaction
//!
//! [`Table::optimize`] begins a transaction and, partition by partition
//! (in order of partition values), takes the live files smaller than
//! `target_bytes`, in order of path, and packs them into **bins**: a bin
//! takes the next file unless the bin holds a file already and the
//! file's size would take the bin's total over `target_bytes`, in which
//! case a new bin starts with it. A bin of one file is left alone. Each
//! bin of two files or more is read ([`crate::Transaction::read_file`],
//! which records its files as read), its rows written, in the order of
//! its files, to one new file with `dataChange` false, and its files
//! removed with `dataChange` false. The commit's operation is
//! `"OPTIMIZE"`; with no bin to pack, nothing is committed.
//!
//! Because every rows' line is written as it was, the new file is exactly
//! as large as the files it replaces together. And because the commit
//! changes no data, it skips the check of concurrent appends: a stream
//! appending while it runs does not stop it, while a delete of one of its
//! files does ([`crate::ConflictKind::ConcurrentDeleteRead`]).
//!
//! # Vacuum
//!
//! A `remove` deletes nothing: the file stays for the readers of older
//! versions and for time travel. [`Table::vacuum`] deletes, of the
//! objects the store lists outside `_delta_log/`, those that:
//!
//! - are not live in the newest version, and
//! - are a **tombstone** of the newest version whose `deletionTimestamp`
//!   (0 when it has none) is before the horizon, the clock's time less
//!   the retention, or
//! - are named by **no action** of the log at all (a file of a writer
//!   that failed, or of one still writing), and were modified before the
//!   horizon.
//!
//! "Before" is strictly before: a file removed exactly at the horizon is
//! kept. So every version whose commit's timestamp is at or after the
//! horizon can still be read whole: a file it needs was removed after it,
//! hence after the horizon. And a file a writer is writing now is young,
//! so the retention keeps it out of reach until it is committed or
//! abandoned.
//!
//! A retention under [`MIN_RETENTION_MS`], a week (Delta's default
//! `delta.deletedFileRetentionDuration`, `interval 1 week`), is refused
//! with [`Error::RetentionTooShort`] unless `force` is given. That is
//! this table's own rule. Delta 4.4.1 ignores `VACUUM … RETAIN n HOURS`
//! unless n is 0, uses the table's `delta.deletedFileRetentionDuration`
//! instead, and refuses `RETAIN 0 HOURS` while
//! `spark.databricks.delta.retentionDurationCheck.enabled` is on; a short
//! table property is not checked. Here the argument stands for that
//! property. The log itself is never touched.

use std::collections::BTreeMap;

use crate::action::LOG_DIR;
use crate::error::Error;
use crate::table::Table;

/// The shortest retention a vacuum accepts without `force`: one week, in
/// milliseconds.
pub const MIN_RETENTION_MS: i64 = 7 * 24 * 3_600_000;

/// What a compaction did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Compaction {
    /// The version it committed, or `None` when there was nothing to pack.
    pub version: Option<u64>,
    pub files_removed: usize,
    pub files_added: usize,
    /// The bytes of the files it wrote.
    pub bytes_written: u64,
}

/// What a vacuum did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Vacuum {
    /// The paths it deleted, in order.
    pub deleted: Vec<String>,
    /// Their bytes, together.
    pub bytes_freed: u64,
}

impl Table {
    /// Packs the small files of each partition, as the module's
    /// documentation says.
    ///
    /// # Errors
    ///
    /// As [`crate::Transaction::commit`], and the errors of reading and
    /// writing data files.
    pub fn optimize(&self, target_bytes: u64) -> Result<Compaction, Error> {
        let mut tx = self.begin()?;
        let mut partitions: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for file in tx.snapshot().files() {
            if (file.size as u64) < target_bytes {
                partitions
                    .entry(file.partition_values.clone())
                    .or_default()
                    .push(file.clone());
            }
        }
        let mut report = Compaction::default();
        for files in partitions.into_values() {
            let mut bins: Vec<Vec<_>> = Vec::new();
            let mut total = 0;
            for file in files {
                let size = file.size as u64;
                match bins.last_mut() {
                    Some(bin) if total + size <= target_bytes => bin.push(file),
                    _ => {
                        total = 0;
                        bins.push(vec![file]);
                    }
                }
                total += size;
            }
            for bin in bins.into_iter().filter(|bin| bin.len() >= 2) {
                let mut rows = Vec::new();
                for file in &bin {
                    rows.extend(tx.read_file(file)?);
                    tx.remove(&file.path, false)?;
                }
                for add in tx.write(&rows, false)? {
                    report.bytes_written += add.size as u64;
                    report.files_added += 1;
                }
                report.files_removed += bin.len();
            }
        }
        if report.files_removed > 0 {
            report.version = Some(tx.commit("OPTIMIZE")?.version);
        }
        Ok(report)
    }

    /// Deletes the files no kept version needs, as the module's
    /// documentation says, with a retention of `retention_ms`.
    ///
    /// # Errors
    ///
    /// [`Error::RetentionTooShort`] when the retention is under
    /// [`MIN_RETENTION_MS`] and `force` is false; the errors of loading
    /// the newest version; [`Error::Io`].
    pub fn vacuum(&self, retention_ms: i64, force: bool) -> Result<Vacuum, Error> {
        if retention_ms < MIN_RETENTION_MS && !force {
            return Err(Error::RetentionTooShort {
                retention_ms,
                minimum_ms: MIN_RETENTION_MS,
            });
        }
        let snapshot = self.snapshot()?;
        let horizon = self.clock().now_ms() - retention_ms;
        let mut report = Vacuum::default();
        for meta in self.store().list("", None)? {
            if meta.path.starts_with(LOG_DIR) || snapshot.file(&meta.path).is_some() {
                continue;
            }
            let old = match snapshot.tombstone(&meta.path) {
                Some(tombstone) => tombstone.deletion_timestamp.unwrap_or(0) < horizon,
                None => meta.modified_ms < horizon,
            };
            if old {
                self.store().delete(&meta.path)?;
                report.deleted.push(meta.path);
                report.bytes_freed += meta.size;
            }
        }
        Ok(report)
    }
}
