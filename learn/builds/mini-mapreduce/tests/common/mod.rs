//! What the milestones' tests share: data that is the same on every run,
//! a few functions of the tests' own for the registry, temporary
//! directories that clean up after themselves, a small cluster on
//! 127.0.0.1, and a limit on how long a test may take.
//!
//! Every test file uses some of this and none uses all of it.
#![allow(dead_code)]

use std::fs;
use std::panic;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use mini_mapreduce::jobs::standard;
use mini_mapreduce::{
    Context, Driver, DriverConfig, Job, Record, Registry, Split, WorkerConfig, WorkerHandle,
    start_worker,
};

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

/// A directory of the test's own under the system's temporary directory,
/// removed with everything in it when the value is dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(what: &str) -> TempDir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "mini-mapreduce-test-{}-{what}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a temporary directory");
        TempDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// The names of the files in the directory, sorted.
    pub fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.0)
            .expect("the directory")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Lines of text over a small vocabulary, in which some words are much
/// more common than others, in `splits` splits of `lines` lines each.
/// The keys of the records are the lines' numbers.
pub fn text(splits: usize, lines: usize, seed: u64) -> Vec<Split> {
    const WORDS: [&str; 24] = [
        "the",
        "a",
        "trip",
        "train",
        "Utrecht",
        "Amsterdam",
        "station",
        "card",
        "fare",
        "late",
        "on",
        "time",
        "of",
        "and",
        "to",
        "Delft",
        "Zwolle",
        "night",
        "bike",
        "ferry",
        "platform",
        "Leiden",
        "Gouda",
        "check-in",
    ];
    let mut rng = Rng::new(seed);
    (0..splits)
        .map(|s| Split {
            map: "words".to_owned(),
            records: (0..lines)
                .map(|l| {
                    let count = 1 + rng.below(9) as usize;
                    let line: Vec<&str> = (0..count)
                        .map(|_| {
                            // Squaring makes the first words the common ones.
                            let r = rng.below(WORDS.len() as u64);
                            WORDS[(r * r / WORDS.len() as u64) as usize]
                        })
                        .collect();
                    Record::new(format!("{}", s * lines + l), line.join(" "))
                })
                .collect(),
        })
        .collect()
}

/// Records with keys from a small set, so that keys repeat within and
/// across splits, and values that say where each came from
/// (`split.record`), for the map function `keyed`.
pub fn keyed(splits: usize, records: usize, keys: u64, seed: u64) -> Vec<Split> {
    let mut rng = Rng::new(seed);
    (0..splits)
        .map(|s| Split {
            map: "keyed".to_owned(),
            records: (0..records)
                .map(|r| Record::new(format!("k{}", rng.below(keys)), format!("{s}.{r}")))
                .collect(),
        })
        .collect()
}

/// A map function of the tests: emits its input record as it is.
pub fn keyed_map(_: &Context, input: &Record, emit: &mut dyn FnMut(Record)) -> Result<(), String> {
    emit(input.clone());
    Ok(())
}

/// A map function of the tests: emits its input twice, the second time
/// with `+` after the value, and emits nothing for a value that starts
/// with `-`.
pub fn twice(_: &Context, input: &Record, emit: &mut dyn FnMut(Record)) -> Result<(), String> {
    if !input.value.starts_with(b"-") {
        emit(input.clone());
        emit(Record::new(
            input.key.clone(),
            [&input.value[..], b"+"].concat(),
        ));
    }
    Ok(())
}

/// A map function of the tests that always fails.
pub fn fail_map(_: &Context, _: &Record, _: &mut dyn FnMut(Record)) -> Result<(), String> {
    Err("a planned failure".to_owned())
}

/// A reduce function of the tests: emits one record, the key with its
/// values joined by `|`, in the order they came. Two runs that give the
/// values in different orders give different outputs.
pub fn concat(
    _: &Context,
    key: &[u8],
    values: &mut dyn Iterator<Item = Vec<u8>>,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    let values: Vec<Vec<u8>> = values.collect();
    emit(Record::new(key, values.join(&b'|')));
    Ok(())
}

/// A reduce function of the tests: emits the key with its first value
/// only, and leaves the rest unread.
pub fn first(
    _: &Context,
    key: &[u8],
    values: &mut dyn Iterator<Item = Vec<u8>>,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    if let Some(value) = values.next() {
        emit(Record::new(key, value));
    }
    Ok(())
}

/// A reduce function of the tests: emits, for each value, a record whose
/// key is the value and whose value is the key, so the output's keys are
/// not the partition's.
pub fn swap(
    _: &Context,
    key: &[u8],
    values: &mut dyn Iterator<Item = Vec<u8>>,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    for value in values {
        emit(Record::new(value, key));
    }
    Ok(())
}

/// A reduce function of the tests that always fails.
pub fn fail_reduce(
    _: &Context,
    _: &[u8],
    _: &mut dyn Iterator<Item = Vec<u8>>,
    _: &mut dyn FnMut(Record),
) -> Result<(), String> {
    Err("a planned failure".to_owned())
}

/// The standard registry and the tests' own functions.
pub fn registry() -> Registry {
    let mut registry = standard();
    registry.add_map("keyed", keyed_map);
    registry.add_map("twice", twice);
    registry.add_map("fail", fail_map);
    registry.add_reduce("concat", concat);
    registry.add_reduce("first", first);
    registry.add_reduce("swap", swap);
    registry.add_reduce("fail", fail_reduce);
    registry
}

/// Word count over `splits`, with or without the combiner.
pub fn word_count(splits: Vec<Split>, partitions: u32, combiner: bool) -> Job {
    Job {
        splits,
        reduce: "sum".to_owned(),
        combiner: combiner.then(|| "sum".to_owned()),
        partitions,
        ..Job::default()
    }
}

/// A job whose output keeps the order of every value: the `keyed`
/// records reduced by `concat`.
pub fn ordered(splits: Vec<Split>, partitions: u32) -> Job {
    Job {
        splits,
        reduce: "concat".to_owned(),
        partitions,
        ..Job::default()
    }
}

/// A driver and `workers` workers on 127.0.0.1, all in this process.
/// The workers are numbered in order, so `workers[n].id()` is `n`.
pub struct Cluster {
    pub driver: Driver,
    pub workers: Vec<WorkerHandle>,
    // Last, so that the workers are gone before their files.
    pub dir: TempDir,
}

pub fn cluster(workers: usize, config: DriverConfig) -> Cluster {
    let dir = TempDir::new("cluster");
    let driver = Driver::bind("127.0.0.1:0", registry(), config).expect("the driver listens");
    let workers: Vec<WorkerHandle> = (0..workers)
        .map(|n| {
            start_worker(WorkerConfig {
                driver: driver.addr().to_string(),
                listen: "127.0.0.1:0".to_owned(),
                advertise: None,
                dir: dir.path().join(format!("worker-{n}")),
                registry: registry(),
            })
            .expect("a worker starts and registers")
        })
        .collect();
    for (n, worker) in workers.iter().enumerate() {
        assert_eq!(
            worker.id(),
            n as u32,
            "workers are numbered in the order they register"
        );
    }
    driver
        .wait_for_workers(workers.len(), Duration::from_secs(20))
        .expect("the workers are registered");
    Cluster {
        driver,
        workers,
        dir,
    }
}

/// Run `body` on a thread of its own and answer what it returns, or fail
/// the test if it has not finished after `seconds`.
///
/// Code with threads and sockets that is wrong often does not fail: it
/// waits for ever. This turns "the test hangs" into "the test fails and
/// says where". (The thread that hangs stays behind until the test
/// program exits.)
pub fn within<T: Send + 'static>(
    seconds: u64,
    what: &str,
    body: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (done, result) = mpsc::channel();
    let runner = thread::spawn(move || {
        // If `body` panics, `done` is dropped unsent.
        let _ = done.send(body());
    });
    match result.recv_timeout(Duration::from_secs(seconds)) {
        Ok(value) => {
            runner.join().expect("the body has returned");
            value
        }
        Err(RecvTimeoutError::Timeout) => panic!(
            "{what} had not finished after {seconds} s: a thread that waits for ever, or a \
             connection nobody answers"
        ),
        Err(RecvTimeoutError::Disconnected) => match runner.join() {
            // The body failed an assertion: fail the test with it.
            Err(payload) => panic::resume_unwind(payload),
            Ok(()) => unreachable!("the body returned and sent nothing"),
        },
    }
}
