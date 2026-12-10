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
use std::sync::{Mutex, MutexGuard};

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
    root: PathBuf,
    /// The file appended to last, kept open: a log appends to one file
    /// again and again, and an `open` for each append would cost more
    /// than the write.
    appending: Mutex<Option<(String, File)>>,
    /// The file read last, kept open for the same reason.
    reading: Mutex<Option<(String, File)>>,
}

/// Locks a mutex, whether or not a thread panicked while holding it: a
/// file handle cannot be left half changed.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Disk {
    fn full(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    /// Makes the folder a file of `path` needs.
    fn make_parent(&self, path: &str) -> io::Result<()> {
        match self.full(path).parent() {
            Some(parent) => fs::create_dir_all(parent),
            None => Ok(()),
        }
    }

    /// Closes the kept handles of `path`: it is about to be replaced,
    /// cut or deleted, and a handle open on the old file would read or
    /// write the wrong one.
    fn forget(&self, path: &str) {
        for kept in [&self.appending, &self.reading] {
            let mut kept = lock(kept);
            if kept.as_ref().is_some_and(|(name, _)| name == path) {
                *kept = None;
            }
        }
    }
}

impl Disk {
    /// A storage rooted at `root`, which is made if it does not exist.
    ///
    /// # Errors
    ///
    /// When the folder cannot be made.
    pub fn new(root: impl AsRef<Path>) -> io::Result<Disk> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(&root)?;
        Ok(Disk {
            root,
            appending: Mutex::new(None),
            reading: Mutex::new(None),
        })
    }

    /// The folder the storage stands on.
    pub fn root(&self) -> &Path {
        &self.root
    }
}

impl Storage for Disk {
    fn list(&self, dir: &str) -> io::Result<Vec<String>> {
        let entries = match fs::read_dir(self.full(dir)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        names.sort();
        Ok(names)
    }

    fn len(&self, path: &str) -> io::Result<u64> {
        Ok(fs::metadata(self.full(path))?.len())
    }

    fn read_at(&self, path: &str, pos: u64, buf: &mut [u8]) -> io::Result<usize> {
        let mut kept = lock(&self.reading);
        if kept.as_ref().is_none_or(|(name, _)| name != path) {
            *kept = Some((path.to_owned(), File::open(self.full(path))?));
        }
        let (_, file) = kept.as_mut().expect("a file just opened");
        file.seek(SeekFrom::Start(pos))?;
        let mut read = 0;
        while read < buf.len() {
            match file.read(&mut buf[read..]) {
                Ok(0) => break,
                Ok(n) => read += n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        Ok(read)
    }

    fn append(&self, path: &str, data: &[u8]) -> io::Result<()> {
        let mut kept = lock(&self.appending);
        if kept.as_ref().is_none_or(|(name, _)| name != path) {
            self.make_parent(path)?;
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.full(path))?;
            *kept = Some((path.to_owned(), file));
        }
        let (_, file) = kept.as_mut().expect("a file just opened");
        file.write_all(data)
    }

    fn write(&self, path: &str, data: &[u8]) -> io::Result<()> {
        self.forget(path);
        self.make_parent(path)?;
        fs::write(self.full(path), data)
    }

    fn truncate(&self, path: &str, len: u64) -> io::Result<()> {
        self.forget(path);
        OpenOptions::new()
            .write(true)
            .open(self.full(path))?
            .set_len(len)
    }

    fn sync(&self, path: &str) -> io::Result<()> {
        // Any handle of the file will do: fsync writes out the file's pages,
        // whoever wrote them.
        File::open(self.full(path))?.sync_all()
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        self.forget(from);
        self.forget(to);
        self.make_parent(to)?;
        fs::rename(self.full(from), self.full(to))
    }

    fn remove(&self, path: &str) -> io::Result<()> {
        self.forget(path);
        fs::remove_file(self.full(path))
    }
}
