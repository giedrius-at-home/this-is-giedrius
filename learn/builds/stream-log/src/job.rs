//! Milestone 7: a windowed count whose totals are exact after a crash.
//!
//! [`crate::run_windows`] commits its offsets while its counts live
//! only in memory: a stop loses the open windows' counts, or repeats
//! results. A [`Job`] fixes both with the three parts of the lesson
//! *Exactly once: what it means and what it costs*: a source it can
//! read again (the log), its state and its input offsets written
//! together in a **checkpoint** (the lesson *State, checkpoints and
//! recovery*), and a sink that is told each checkpoint's number, so that
//! it can refuse results it has already taken.
//!
//! Like Spark's Kafka source, a job keeps its offsets in its own
//! checkpoint and commits nothing to a group: it reads every partition
//! of the topic itself. The first time it starts at the log's start
//! (Spark's `startingOffsets` is `latest` by default for a streaming
//! query).
//!
//! # A step
//!
//! [`Job::step`] runs one numbered batch, n = the last checkpoint's
//! number + 1, in this order:
//!
//! 1. **Plan.** If the file `plan` holds number n, its end offsets are
//!    the batch's: a step before this one planned batch n and stopped.
//!    Otherwise the batch is up to `max_records` records of each
//!    partition from the job's offsets, and each partition's end offset
//!    is the offset after the last record taken (or the job's offset in
//!    it, unchanged, if it took none). If that is no record at all, the
//!    step ends here: it writes nothing, tells the sink nothing, and
//!    answers 0. Otherwise the job writes the plan, n and the end
//!    offsets.
//! 2. **Process.** The records from the job's offsets up to the end
//!    offsets go to [`Windows::process`] partition by partition, in
//!    ascending order, each partition's in offset order.
//! 3. **Sink.** The windows that closed go to [`Sink::take`] with the
//!    number n, in the order they closed, even when there are none.
//! 4. **Checkpoint.** The job writes the checkpoint: n, the end offsets,
//!    and the state ([`Windows::to_bytes`]). Batch n is done.
//!
//! A stop anywhere in a step leaves the last checkpoint as it was, and
//! the plan of n either as it was or written; the next step after
//! [`Job::open`] runs batch n again on exactly the same records, from
//! exactly the same state, and hands the sink the same results under
//! the same number. Because the plan is written before anything reaches
//! the sink, records appended in between cannot change a batch the sink
//! may have taken.
//!
//! # Files
//!
//! A job's files are in its folder of the storage: `plan` and
//! `checkpoint`, in layouts of your own. Each is written as Spark's and
//! Hadoop's committers write (the lesson *Files on object storage*): to
//! `plan.tmp` or `checkpoint.tmp` first ([`Storage::write`]), synced,
//! and then renamed over the real name ([`Storage::rename`]), so that
//! the name always holds a whole file, the old one or the new. After a
//! step that finished, the folder holds `plan` and `checkpoint` and
//! nothing else. (A real job would also sync the folder after the
//! rename, so that the rename survives a power failure; [`Storage`] has
//! no call for that, and a stop of the process does not need it.)
//!
//! A stop can leave `plan.tmp` or `checkpoint.tmp` behind, whole or in
//! part: [`Job::open`] ignores them, and the next write replaces them. A
//! file that is not there shows as an error of kind `NotFound`, and that
//! alone means absent; any other error of the storage is returned at
//! once, wherever it happens.

use std::io;
use std::sync::Arc;

use crate::error::Error;
use crate::storage::Storage;
use crate::topic::Topic;
use crate::windows::{WindowResult, Windows};

/// Where a job's results go: a table, a topic, a file. It is told the
/// number of the checkpoint the results belong to.
///
/// A sink that remembers the last number it took, and takes nothing
/// under a number it has seen, sees every result exactly once, because
/// the job hands it the same results under the same number however
/// often a stop makes it repeat a batch. That is the sink's half of the
/// bargain; the tests' sink keeps it.
pub trait Sink {
    /// Takes the results of checkpoint `number`.
    ///
    /// # Errors
    ///
    /// When the sink fails. The job then stops with [`Error::Io`]; the
    /// sink may or may not have taken the results.
    fn take(&mut self, number: u64, results: &[WindowResult]) -> io::Result<()>;
}

/// The settings of a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobConfig {
    /// The windows' size.
    pub window_ms: i64,
    /// The watermark's allowance.
    pub allowance_ms: i64,
    /// The most records a step takes from each partition, at least 1.
    pub max_records: usize,
}

/// A windowed count over every partition of a topic, with checkpoints.
pub struct Job {
    // Yours to choose: the storage, the folder, the configuration, the
    // last checkpoint's number, the offsets, and the windows.
}

impl Job {
    /// Opens the job whose files are in the folder `dir` of `storage`,
    /// reading `topic`. With a checkpoint, the job starts from its number,
    /// offsets and state; without one, from number 0, each partition's
    /// start offset, and empty windows over all the topic's partitions.
    ///
    /// # Errors
    ///
    /// [`Error::BadCheckpoint`] when the checkpoint cannot be read back;
    /// [`Error::Io`] when the storage fails.
    pub fn open(
        storage: Arc<dyn Storage>,
        dir: &str,
        topic: &Topic,
        config: JobConfig,
    ) -> Result<Job, Error> {
        todo!()
    }

    /// Runs one step, as this module's documentation says, and answers
    /// the number of records it processed: 0 when there was nothing to
    /// read.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] when the storage or the sink fails;
    /// [`Error::BadCheckpoint`] when the plan cannot be read back; what
    /// [`Topic::read`] answers. After an error the job must be opened
    /// again: it stands for a process that has stopped.
    pub fn step(&mut self, topic: &Topic, sink: &mut dyn Sink) -> Result<usize, Error> {
        todo!()
    }

    /// The number of the last checkpoint: 0 before the first.
    pub fn checkpoint(&self) -> u64 {
        todo!()
    }

    /// The offset the job reads next in each partition, in order of
    /// partition.
    pub fn offsets(&self) -> Vec<u64> {
        todo!()
    }

    /// The job's windows.
    pub fn windows(&self) -> &Windows {
        todo!()
    }
}
