//! Folders that clean up after themselves, for tests. Given.

use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static MADE: AtomicU64 = AtomicU64::new(0);

/// A new, empty folder under the system's temporary folder, with a name no
/// other test of any process uses, removed with everything in it when the
/// value is dropped (also when a test panics).
#[derive(Debug)]
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    /// A folder named `platform-<label>-<process>-<count>-<nanoseconds>`.
    pub fn new(label: &str) -> TempDir {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let path = std::env::temp_dir().join(format!(
            "platform-{label}-{}-{}-{nanos}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&path).expect("a temporary folder");
        TempDir { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A part under test, with the folder it keeps its files in, if any: the
/// folder lives as long as the part. The contract tests take one of these,
/// so that the same test runs on a part in memory and on one in a folder.
#[derive(Debug)]
pub struct Held<T> {
    value: T,
    dir: Option<TempDir>,
}

impl<T> Held<T> {
    /// A part that keeps nothing on disk.
    pub fn new(value: T) -> Held<T> {
        Held { value, dir: None }
    }

    /// A part made in a new temporary folder by `make`, which is given the
    /// folder's path.
    pub fn in_dir<E: std::fmt::Debug>(
        label: &str,
        make: impl FnOnce(&Path) -> Result<T, E>,
    ) -> Held<T> {
        let dir = TempDir::new(label);
        let value = make(dir.path()).expect("the part is made in its folder");
        Held {
            value,
            dir: Some(dir),
        }
    }

    /// The folder, if the part has one.
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_ref().map(TempDir::path)
    }
}

impl<T> Deref for Held<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for Held<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}
