//! Milestone 2: files, behind a trait.
//!
//! The log, the group and the job never touch `std::fs` themselves:
//! every read, write and sync goes through a [`Storage`]. [`Disk`] is
//! the real one, a directory on disk. The tests wrap it in storages of
//! their own that count the bytes read and the syncs, or that fail at an
//! exact call as if the process had stopped there. That is how a test
//! can say "this read scanned at most 4 KiB" or "stop after the plan is
//! written and before the sink is told", on every run, on any machine.
//!
//! A path is relative to the storage's root, its parts separated by `/`
//! (`checkins-0/00000000000000000000.log`). A storage creates the
//! folders a path needs when a file is written to it.
//!
//! Every method takes `&self`, so that one storage can be shared, in an
//! `Arc`, by a topic's logs, a group and a job. A storage that keeps
//! state of its own (an open file, a counter) keeps it behind a `Mutex`
//! or an atomic. One that keeps files open lets go of a path's file when
//! `write`, `truncate`, `rename` or `remove` replaces or deletes it, so
//! that the next call reaches the file now under that name.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Files under one root.
pub trait Storage: Send + Sync {
    /// The names of the files in the folder `dir` (`""` for the root),
    /// sorted, without the folder; folders inside it are left out. A
    /// folder that does not exist has no files.
    fn list(&self, dir: &str) -> io::Result<Vec<String>>;

    /// The length of a file. An error of kind `NotFound` when there is
    /// no such file.
    fn len(&self, path: &str) -> io::Result<u64>;

    /// Reads from byte `pos` of a file into `buf`, and answers how many
    /// bytes it read: all of `buf`, unless the file ends first.
    fn read_at(&self, path: &str, pos: u64, buf: &mut [u8]) -> io::Result<usize>;

    /// Adds `data` at the end of a file, making the file if there is
    /// none.
    fn append(&self, path: &str, data: &[u8]) -> io::Result<()>;

    /// Makes the file hold exactly `data`, replacing what it held. This
    /// is not atomic: a stop in the middle can leave part of it.
    fn write(&self, path: &str, data: &[u8]) -> io::Result<()>;

    /// Cuts a file to its first `len` bytes.
    fn truncate(&self, path: &str, len: u64) -> io::Result<()>;

    /// Waits until what was written to a file is on the disk itself, not
    /// only in the page cache (`fsync`).
    fn sync(&self, path: &str) -> io::Result<()>;

    /// Renames a file, replacing any file of the new name. Atomic: a
    /// reader sees the old file or the new one under the name, never a
    /// part of either.
    fn rename(&self, from: &str, to: &str) -> io::Result<()>;

    /// Deletes a file.
    fn remove(&self, path: &str) -> io::Result<()>;

    /// The whole of a file. Written in terms of the methods above; a
    /// storage need not write it.
    fn read_all(&self, path: &str) -> io::Result<Vec<u8>> {
        let len = self.len(path)?;
        let mut buf = vec![0; len as usize];
        let read = self.read_at(path, 0, &mut buf)?;
        buf.truncate(read);
        Ok(buf)
    }
}

/// The real storage: files under a folder on disk.
#[derive(Debug)]
pub struct Disk {
    // Yours to choose: the root, and any files you keep open.
}

impl Disk {
    /// A storage rooted at `root`, which is made if it does not exist.
    ///
    /// # Errors
    ///
    /// When the folder cannot be made.
    pub fn new(root: impl AsRef<Path>) -> io::Result<Disk> {
        todo!()
    }

    /// The folder the storage stands on.
    pub fn root(&self) -> &Path {
        todo!()
    }
}

impl Storage for Disk {
    fn list(&self, dir: &str) -> io::Result<Vec<String>> {
        todo!()
    }

    fn len(&self, path: &str) -> io::Result<u64> {
        todo!()
    }

    fn read_at(&self, path: &str, pos: u64, buf: &mut [u8]) -> io::Result<usize> {
        todo!()
    }

    fn append(&self, path: &str, data: &[u8]) -> io::Result<()> {
        todo!()
    }

    fn write(&self, path: &str, data: &[u8]) -> io::Result<()> {
        todo!()
    }

    fn truncate(&self, path: &str, len: u64) -> io::Result<()> {
        todo!()
    }

    fn sync(&self, path: &str) -> io::Result<()> {
        todo!()
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        todo!()
    }

    fn remove(&self, path: &str) -> io::Result<()> {
        todo!()
    }
}
