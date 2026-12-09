//! What the milestones' tests share: numbers that are the same on every
//! run, folders that clean up after themselves, and three storages of the
//! tests' own that wrap the real one: one that counts what is read and
//! synced, one that stops at an exact call as a process would stop
//! there, and nothing else.
//!
//! Every test file uses some of this and none uses all of it.
#![allow(dead_code)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use stream_log::{Disk, Record, Storage};

/// Numbers that look random and are the same on every run (xorshift64*).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        // A xorshift generator must not start at zero.
        Rng(seed.max(1))
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// A number from 0 to `n` − 1.
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// A folder of the test's own under the system's temporary folder,
/// removed with everything in it when the value is dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(what: &str) -> TempDir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("stream-log-test-{}-{what}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a temporary folder");
        TempDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// A real storage on the folder.
    pub fn disk(&self) -> Arc<dyn Storage> {
        Arc::new(Disk::new(&self.0).expect("a storage on the folder"))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A storage that passes every call on, and counts the bytes read from
/// `.log` files and every sync, by path.
pub struct Counting {
    inner: Arc<dyn Storage>,
    log_bytes: AtomicU64,
    syncs: Mutex<Vec<String>>,
}

impl Counting {
    pub fn new(inner: Arc<dyn Storage>) -> Arc<Counting> {
        Arc::new(Counting {
            inner,
            log_bytes: AtomicU64::new(0),
            syncs: Mutex::new(Vec::new()),
        })
    }

    /// The bytes read from `.log` files since the last call, and starts
    /// counting again.
    pub fn take_log_bytes(&self) -> u64 {
        self.log_bytes.swap(0, Ordering::SeqCst)
    }

    /// The paths synced since the last call, in order, and starts again.
    pub fn take_syncs(&self) -> Vec<String> {
        std::mem::take(&mut *self.syncs.lock().unwrap())
    }
}

impl Storage for Counting {
    fn list(&self, dir: &str) -> io::Result<Vec<String>> {
        self.inner.list(dir)
    }

    fn len(&self, path: &str) -> io::Result<u64> {
        self.inner.len(path)
    }

    fn read_at(&self, path: &str, pos: u64, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.inner.read_at(path, pos, buf)?;
        if path.ends_with(".log") {
            self.log_bytes.fetch_add(read as u64, Ordering::SeqCst);
        }
        Ok(read)
    }

    fn append(&self, path: &str, data: &[u8]) -> io::Result<()> {
        self.inner.append(path, data)
    }

    fn write(&self, path: &str, data: &[u8]) -> io::Result<()> {
        self.inner.write(path, data)
    }

    fn truncate(&self, path: &str, len: u64) -> io::Result<()> {
        self.inner.truncate(path, len)
    }

    fn sync(&self, path: &str) -> io::Result<()> {
        self.syncs.lock().unwrap().push(path.to_owned());
        self.inner.sync(path)
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        self.inner.rename(from, to)
    }

    fn remove(&self, path: &str) -> io::Result<()> {
        self.inner.remove(path)
    }
}

/// A storage that passes calls on until call number `stop_at` (counting
/// from 1, every method alike), which fails, as does every call after it:
/// the process has stopped there. The call that stops does nothing,
/// except a `write` or an `append`, which writes the first half of its
/// bytes first, as a process stopped in the middle of a write leaves it.
/// `stop_at` 0 never stops, and only counts.
pub struct Stopping {
    inner: Arc<dyn Storage>,
    calls: AtomicU64,
    stop_at: u64,
}

impl Stopping {
    pub fn new(inner: Arc<dyn Storage>, stop_at: u64) -> Arc<Stopping> {
        Arc::new(Stopping {
            inner,
            calls: AtomicU64::new(0),
            stop_at,
        })
    }

    /// The calls made so far, the failed ones included.
    pub fn calls(&self) -> u64 {
        self.calls.load(Ordering::SeqCst)
    }

    /// Whether the storage has stopped.
    pub fn stopped(&self) -> bool {
        self.stop_at != 0 && self.calls() >= self.stop_at
    }

    fn call(&self) -> io::Result<()> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if self.stop_at != 0 && n >= self.stop_at {
            return Err(io::Error::other(format!("stopped by the test at call {n}")));
        }
        Ok(())
    }
}

impl Storage for Stopping {
    fn list(&self, dir: &str) -> io::Result<Vec<String>> {
        self.call()?;
        self.inner.list(dir)
    }

    fn len(&self, path: &str) -> io::Result<u64> {
        self.call()?;
        self.inner.len(path)
    }

    fn read_at(&self, path: &str, pos: u64, buf: &mut [u8]) -> io::Result<usize> {
        self.call()?;
        self.inner.read_at(path, pos, buf)
    }

    fn append(&self, path: &str, data: &[u8]) -> io::Result<()> {
        if let Err(stop) = self.call() {
            if self.calls() == self.stop_at {
                self.inner.append(path, &data[..data.len() / 2])?;
            }
            return Err(stop);
        }
        self.inner.append(path, data)
    }

    fn write(&self, path: &str, data: &[u8]) -> io::Result<()> {
        if let Err(stop) = self.call() {
            if self.calls() == self.stop_at {
                self.inner.write(path, &data[..data.len() / 2])?;
            }
            return Err(stop);
        }
        self.inner.write(path, data)
    }

    fn truncate(&self, path: &str, len: u64) -> io::Result<()> {
        self.call()?;
        self.inner.truncate(path, len)
    }

    fn sync(&self, path: &str) -> io::Result<()> {
        self.call()?;
        self.inner.sync(path)
    }

    fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        self.call()?;
        self.inner.rename(from, to)
    }

    fn remove(&self, path: &str) -> io::Result<()> {
        self.call()?;
        self.inner.remove(path)
    }
}

/// Closes a log, a group or a job: the files it holds are let go, and
/// another may open them.
pub fn close<T>(_value: T) {}

/// `n` records of keys from `k0` to `k{keys − 1}`, values that say which
/// record each is (`v0`, `v1`, …) and timestamps from `t0` a second
/// apart.
pub fn keyed(n: usize, keys: u64, t0: i64, seed: u64) -> Vec<Record> {
    let mut rng = Rng::new(seed);
    (0..n)
        .map(|i| {
            Record::new(
                t0 + i as i64 * 1000,
                format!("k{}", rng.below(keys)),
                format!("v{i}"),
            )
        })
        .collect()
}

/// `n` records of values of 10 to 300 bytes, some with a key and some
/// without, so that batches of them come in many sizes.
pub fn varied(n: usize, seed: u64) -> Vec<Record> {
    let mut rng = Rng::new(seed);
    (0..n)
        .map(|i| {
            let value = vec![b'a' + (i % 26) as u8; 10 + rng.below(291) as usize];
            if rng.below(4) == 0 {
                Record::keyless(i as i64, value)
            } else {
                Record::new(i as i64, format!("key-{}", rng.below(50)), value)
            }
        })
        .collect()
}

/// Every record of a log from `from`, with its offset, read with reads of
/// at most `max_bytes`, skipping the records before `from` that a batch
/// may hold.
pub fn read_all(log: &stream_log::Log, from: u64, max_bytes: u64) -> Vec<(u64, Record)> {
    let mut out: Vec<(u64, Record)> = Vec::new();
    let mut next = from;
    while next < log.next_offset() {
        let batches = log.read(next, max_bytes).expect("a read");
        if batches.is_empty() {
            break;
        }
        let before = next;
        for (offset, record) in batches.into_iter().flat_map(|b| b.records) {
            if offset >= next {
                next = offset + 1;
                out.push((offset, record));
            }
        }
        // A read that gives nothing new would make this loop for ever.
        assert!(
            next > before,
            "a read at offset {before} answered no record at or after it"
        );
    }
    out
}

/// The windowed count of `src/windows.rs`, written the plainest way: a
/// list of open counts searched from end to end, which the tests set
/// beside yours. A model, slow on purpose: write your own from the docs
/// in `src/windows.rs`.
pub struct Model {
    size: i64,
    allowance: i64,
    largest: Vec<(u32, Option<i64>)>,
    counts: Vec<(i64, Vec<u8>, u64)>,
    pub late: u64,
}

impl Model {
    pub fn new(size: i64, allowance: i64, partitions: &[u32]) -> Model {
        Model {
            size,
            allowance,
            largest: partitions.iter().map(|&p| (p, None)).collect(),
            counts: Vec::new(),
            late: 0,
        }
    }

    pub fn watermark(&self) -> Option<i64> {
        let mut lowest: Option<i64> = None;
        for (_, largest) in &self.largest {
            let watermark = (*largest)? - self.allowance;
            lowest = Some(lowest.map_or(watermark, |l| l.min(watermark)));
        }
        lowest
    }

    pub fn open_windows(&self) -> usize {
        self.counts.len()
    }

    /// One record: the results it closes, as `WindowResult`s.
    pub fn process(&mut self, partition: u32, record: &Record) -> Vec<stream_log::WindowResult> {
        let t = record.timestamp;
        let start = t - t.rem_euclid(self.size);
        let end = start + self.size;
        if self.watermark().is_some_and(|watermark| end <= watermark) {
            self.late += 1;
            return Vec::new();
        }
        let key = record.key.clone().unwrap_or_default();
        match self
            .counts
            .iter_mut()
            .find(|(s, k, _)| *s == start && *k == key)
        {
            Some((_, _, count)) => *count += 1,
            None => self.counts.push((start, key, 1)),
        }
        for (p, largest) in &mut self.largest {
            if *p == partition && largest.is_none_or(|l| t > l) {
                *largest = Some(t);
            }
        }
        let Some(watermark) = self.watermark() else {
            return Vec::new();
        };
        let mut closed: Vec<stream_log::WindowResult> = Vec::new();
        self.counts.retain(|(start, key, count)| {
            if start + self.size <= watermark {
                closed.push(stream_log::WindowResult {
                    start: *start,
                    end: start + self.size,
                    key: key.clone(),
                    count: *count,
                });
                false
            } else {
                true
            }
        });
        closed.sort_by(|a, b| (a.start, &a.key).cmp(&(b.start, &b.key)));
        closed
    }
}

/// Check-ins at `stations` stations over `partitions` partitions, in the
/// order they arrive: each a second of event time after the last, most
/// arriving 2 to 40 s late and one in ten 1 to 12 minutes late, as the
/// lesson on event time models them. Answers (partition, record) in
/// arrival order; the key is the station.
pub fn checkins(n: usize, stations: u64, partitions: u32, seed: u64) -> Vec<(u32, Record)> {
    let mut rng = Rng::new(seed);
    let mut arrivals: Vec<(i64, u32, Record)> = (0..n)
        .map(|i| {
            let t = 1_796_626_800_000 + i as i64 * 1_000;
            let delay = if rng.below(10) == 0 {
                60_000 + rng.below(660_000)
            } else {
                2_000 + rng.below(38_000)
            } as i64;
            let station = rng.below(stations);
            let partition = (station % u64::from(partitions)) as u32;
            (
                t + delay,
                partition,
                Record::new(
                    t,
                    format!("station-{station:03}"),
                    format!("card {}", rng.below(1000)),
                ),
            )
        })
        .collect();
    arrivals.sort_by_key(|(arrival, _, _)| *arrival);
    arrivals.into_iter().map(|(_, p, r)| (p, r)).collect()
}
