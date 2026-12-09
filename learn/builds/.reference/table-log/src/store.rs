//! Milestone 1: the object store.
//!
//! A table lives on an object store: S3, Azure's storage, Google Cloud
//! Storage, or a folder on a disk. The table touches it only through
//! [`Store`], five requests that every one of them offers in some form,
//! as the lesson *The problem: files are not a table* described them:
//! get a whole object, put a whole object, put an object only if its name
//! is free, list the names under a prefix, and delete. There is no
//! rename, no append and no lock.
//!
//! A path is relative to the store's root, its parts separated by `/`
//! (`_delta_log/00000000000000000003.json`, `dt=2026-12-08/part-….jsonl`).
//! There are no folders as such: a path names an object, and a listing
//! by prefix finds every object whose path starts with it, at any depth,
//! as S3's does.
//!
//! The store's errors are `std::io::Error`, by kind: `NotFound` for a
//! path with no object, `AlreadyExists` for a [`Store::put_if_absent`]
//! that lost, and any other kind for a store that failed.
//!
//! [`Local`] is yours to write. The starter also gives you
//! [`crate::memory::Memory`], a store in memory that the tests use
//! because they can stop it, fail it and count what it is asked.

use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::UNIX_EPOCH;

/// What a listing says of an object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectMeta {
    pub path: String,
    /// Its length in bytes.
    pub size: u64,
    /// When it was written, in milliseconds since 1970.
    pub modified_ms: i64,
}

/// An object store: whole objects under names, and nothing else.
///
/// Every method takes `&self`, so that one store can be shared, in an
/// `Arc`, by every writer and reader of a table, in as many threads as
/// you like. Each request is atomic: a reader sees an object whole as it
/// was put, or not at all, never a part of one.
pub trait Store: Send + Sync {
    /// The bytes of the object at `path`. `NotFound` when there is none.
    fn get(&self, path: &str) -> io::Result<Vec<u8>>;

    /// Makes the object at `path` hold exactly `data`, replacing any
    /// object of that name.
    fn put(&self, path: &str, data: &[u8]) -> io::Result<()>;

    /// Creates the object at `path` holding `data` only if no object has
    /// that name, and fails with `AlreadyExists` otherwise, leaving the
    /// object there as it was. Of any number of puts of one name at
    /// once, exactly one succeeds. This is the one request a transaction
    /// log needs from its store.
    fn put_if_absent(&self, path: &str, data: &[u8]) -> io::Result<()>;

    /// Every object whose path starts with `prefix` (`""` for all), and,
    /// when `start_after` is given, whose path is greater than it, sorted
    /// by path in byte order. A prefix that nothing starts with gives an
    /// empty list, not an error.
    fn list(&self, prefix: &str, start_after: Option<&str>) -> io::Result<Vec<ObjectMeta>>;

    /// Deletes the object at `path`. `NotFound` when there is none.
    fn delete(&self, path: &str) -> io::Result<()>;
}

/// A store on a folder of a local disk: the object `a/b.json` is the file
/// `<root>/a/b.json`.
///
/// # Writing a whole object, and only if absent
///
/// A file is not written in one step, so a reader that opened it in the
/// middle of the write, or a crash, would leave a part of an object
/// where the store promises all or nothing. So every put writes a
/// temporary file first, under `<root>/.tmp/`, syncs it, and then gives
/// it its name in one step:
///
/// - [`Store::put`] **renames** it to the name, which replaces a file of
///   that name atomically;
/// - [`Store::put_if_absent`] makes a **hard link** of it at the name
///   (`std::fs::hard_link`), which fails with `AlreadyExists` when the
///   name exists, and then removes the temporary name. Opening the name
///   itself with `OpenOptions::create_new` (Python's `open(name, "x")`)
///   would claim the name just as exclusively, but the file would be
///   visible, empty or half written, until its last byte was written:
///   a reader could find a commit with no actions in it.
///
/// On a file system without hard links (FAT, exFAT, some network
/// mounts) every put-if-absent fails with an error other than
/// `AlreadyExists`, so every commit fails: use a disk that has them. The
/// folder is not synced after the link, so a crash of the machine (not
/// of the process) may lose the newest commit.
///
/// The folder `.tmp` is the store's own: a listing never shows it.
/// The name of a temporary file must be unique across threads and
/// processes that share the folder.
#[derive(Debug)]
pub struct Local {
    root: PathBuf,
}

/// The store's own folder of temporary files, under the root.
const TMP: &str = ".tmp";

impl Local {
    /// A store on the folder `root`, which is made if it does not exist.
    ///
    /// # Errors
    ///
    /// When the folder cannot be made.
    pub fn new(root: impl AsRef<Path>) -> io::Result<Local> {
        let root = root.as_ref().to_path_buf();
        fs::create_dir_all(root.join(TMP))?;
        Ok(Local { root })
    }

    /// The folder the store stands on.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn file(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    /// Writes `data` to a new temporary file, synced, and answers its path.
    fn temporary(&self, data: &[u8]) -> io::Result<PathBuf> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        // A hasher with random keys gives each process its own numbers;
        // the counter makes them unique within the process.
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u64(NEXT.fetch_add(1, Ordering::Relaxed));
        let name = format!("{}-{:016x}", std::process::id(), hasher.finish());
        let tmp = self.root.join(TMP).join(name);
        let mut file = File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
        Ok(tmp)
    }

    fn make_parent(&self, path: &Path) -> io::Result<()> {
        match path.parent() {
            Some(parent) => fs::create_dir_all(parent),
            None => Ok(()),
        }
    }

    /// Adds the files under `dir` (a folder of the store, `""` or ending
    /// in `/`) to `out`, with their paths in the store.
    fn walk(&self, dir: &str, out: &mut Vec<ObjectMeta>) -> io::Result<()> {
        let entries = match fs::read_dir(self.root.join(dir)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        for entry in entries {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if dir.is_empty() && name == TMP {
                continue;
            }
            let path = format!("{dir}{name}");
            let kind = entry.file_type()?;
            if kind.is_dir() {
                self.walk(&format!("{path}/"), out)?;
            } else if kind.is_file() {
                let meta = entry.metadata()?;
                let modified_ms = meta
                    .modified()?
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
                out.push(ObjectMeta {
                    path,
                    size: meta.len(),
                    modified_ms,
                });
            }
        }
        Ok(())
    }
}

impl Store for Local {
    fn get(&self, path: &str) -> io::Result<Vec<u8>> {
        fs::read(self.file(path))
    }

    fn put(&self, path: &str, data: &[u8]) -> io::Result<()> {
        let target = self.file(path);
        self.make_parent(&target)?;
        let tmp = self.temporary(data)?;
        fs::rename(&tmp, &target).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })
    }

    fn put_if_absent(&self, path: &str, data: &[u8]) -> io::Result<()> {
        let target = self.file(path);
        self.make_parent(&target)?;
        let tmp = self.temporary(data)?;
        let linked = fs::hard_link(&tmp, &target);
        let _ = fs::remove_file(&tmp);
        linked
    }

    fn list(&self, prefix: &str, start_after: Option<&str>) -> io::Result<Vec<ObjectMeta>> {
        // Walk only the deepest folder the prefix names.
        let dir = prefix.rfind('/').map_or("", |at| &prefix[..=at]);
        let mut out = Vec::new();
        self.walk(dir, &mut out)?;
        out.retain(|meta| {
            meta.path.starts_with(prefix)
                && start_after.is_none_or(|after| meta.path.as_str() > after)
        });
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    fn delete(&self, path: &str) -> io::Result<()> {
        fs::remove_file(self.file(path))
    }
}
