//! Milestone 8: idempotent writers.
//!
//! A writer that dies after its commit and before it learns of it cannot
//! tell, when it is run again, whether its batch is in the table. Nor can
//! one whose store lost the answer to a `put_if_absent` that succeeded:
//! the commit is there, and the writer got an error. Writing the batch
//! again would put its rows in twice.
//!
//! Delta's answer is the `txn` action, as the lesson *The transaction
//! log* showed and the lesson *Exactly once: what it means and what it
//! costs* used for a stream's sink: the
//! writer numbers its batches, and the commit of each batch carries
//! `{"txn":{"appId":…,"version":<the batch's number>,…}}` beside its
//! files, so that the files and the number are in the table together or
//! not at all. Before it writes, the writer looks up its `appId` in the
//! version it read, and skips a batch whose number is at or below the
//! one recorded there, as Delta's sink does (`currentVersion >= version`:
//! the same number twice is skipped, not only a smaller one).
//!
//! Looking up the `appId` is a read ([`crate::Transaction::txn_version`]).
//! So two runs of one application at once conflict
//! ([`crate::ConflictKind::ConcurrentTransaction`]), and the one that
//! lost, when run again, finds its batch recorded and writes nothing.

use crate::error::Error;
use crate::rows::Row;
use crate::table::Table;
use crate::transaction::Commit;

impl Table {
    /// Appends `rows` as batch `batch` of the application `app_id`: in
    /// one transaction that looks up `app_id`, and answers `None` without
    /// writing anything when the version read records `batch` or a
    /// greater number for it; otherwise writes the rows (`dataChange`
    /// true), sets the `txn` of `app_id` to `batch`, and commits with the
    /// operation `"STREAMING UPDATE"`, a blind append.
    ///
    /// # Errors
    ///
    /// As [`crate::Transaction::write`] and [`crate::Transaction::commit`].
    pub fn append_batch(
        &self,
        app_id: &str,
        batch: i64,
        rows: &[Row],
    ) -> Result<Option<Commit>, Error> {
        let mut tx = self.begin()?;
        if tx.txn_version(app_id).is_some_and(|done| done >= batch) {
            return Ok(None);
        }
        tx.write(rows, true)?;
        tx.set_txn(app_id, batch);
        tx.commit("STREAMING UPDATE").map(Some)
    }
}
