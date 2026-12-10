//! Milestone 6: deletes and updates, by copy-on-write.
//!
//! A data file is never changed: to delete one row, a writer reads the
//! file that holds it, writes a new file without the row, and commits a
//! `remove` of the old file and an `add` of the new one. Readers pay
//! nothing; the writer pays a whole file for one row. That is
//! copy-on-write, the first of the two answers of the lesson *Updates and
//! deletes: rewrite the file or mark the row* (the other, deletion
//! vectors, is not in this build).
//!
//! # A delete, step by step
//!
//! [`Table::delete`] begins a transaction and:
//!
//! 1. scans the version read for the predicate ([`crate::Transaction::scan`]):
//!    the files whose partition values and statistics cannot match are
//!    **skipped**, never opened;
//! 2. reads every file the scan kept, in order of path. A file with no
//!    matching row is left as it is;
//! 3. for a file with at least one matching row: removes it
//!    (`dataChange` true) and, unless every row matched, writes its other
//!    rows, in their order, to a new file ([`crate::Transaction::write`],
//!    `dataChange` true);
//! 4. commits with the operation `"DELETE"`, unless no file had a match:
//!    then it commits nothing.
//!
//! [`Table::update`] is the same with the operation `"UPDATE"`, except
//! that a file with a match is written again whole, in its order, with
//! the columns of `set` given their new values in every matching row. An
//! update of a partition column moves the rows: `write` puts them in the
//! files of their new partition.
//!
//! A row-level change is a transaction like any other: it read the
//! predicate and the files of the scan, so a concurrent append into a
//! partition it read, or the removal of a file it read, makes it fail
//! with a conflict, and anything else makes it retry.

use crate::action::AddFile;
use crate::error::Error;
use crate::predicate::Predicate;
use crate::rows::Row;
use crate::table::Table;

/// What a delete or an update did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowChange {
    /// The version it committed, or `None` when no row matched and
    /// nothing was committed.
    pub version: Option<u64>,
    /// The live files the scan skipped without opening them.
    pub files_skipped: usize,
    /// The files it opened and read.
    pub files_read: usize,
    /// The files it removed because they held a match.
    pub files_rewritten: usize,
    /// The rows that matched: deleted, or updated.
    pub rows_changed: u64,
    /// The bytes of the data files it wrote.
    pub bytes_written: u64,
}

impl Table {
    /// Deletes the rows that match `predicate`.
    ///
    /// # Errors
    ///
    /// As [`crate::Transaction::commit`], and the errors of reading and
    /// writing data files.
    pub fn delete(&self, predicate: &Predicate) -> Result<RowChange, Error> {
        self.change(predicate, None, "DELETE")
    }

    /// Gives the columns of `set` their values in the rows that match
    /// `predicate`.
    ///
    /// # Errors
    ///
    /// As [`Table::delete`], and [`Error::BadRow`] when a row matches and
    /// `set` names a column the schema lacks or gives one a value of the
    /// wrong type (then nothing is committed).
    pub fn update(&self, predicate: &Predicate, set: &Row) -> Result<RowChange, Error> {
        self.change(predicate, Some(set), "UPDATE")
    }

    fn change(
        &self,
        predicate: &Predicate,
        set: Option<&Row>,
        operation: &str,
    ) -> Result<RowChange, Error> {
        let mut tx = self.begin()?;
        let live = tx.snapshot().files().count();
        let candidates: Vec<AddFile> = tx.scan(predicate);
        let mut report = RowChange {
            files_skipped: live - candidates.len(),
            files_read: candidates.len(),
            ..RowChange::default()
        };
        for file in &candidates {
            let rows = tx.read_file(file)?;
            let matched = rows.iter().filter(|row| predicate.matches(row)).count();
            if matched == 0 {
                continue;
            }
            report.rows_changed += matched as u64;
            report.files_rewritten += 1;
            tx.remove(&file.path, true)?;
            let kept: Vec<Row> = match set {
                None => rows
                    .into_iter()
                    .filter(|row| !predicate.matches(row))
                    .collect(),
                Some(set) => rows
                    .into_iter()
                    .map(|mut row| {
                        if predicate.matches(&row) {
                            row.extend(set.iter().map(|(k, v)| (k.clone(), v.clone())));
                        }
                        row
                    })
                    .collect(),
            };
            for add in tx.write(&kept, true)? {
                report.bytes_written += add.size as u64;
            }
        }
        if report.files_rewritten > 0 {
            report.version = Some(tx.commit(operation)?.version);
        }
        Ok(report)
    }
}
