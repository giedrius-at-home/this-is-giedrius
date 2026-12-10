//! What the milestones' tests share: numbers that are the same on every
//! run, folders that clean up after themselves, the `trips` table of the
//! course, and ways to write and read a log by hand, around the store in
//! memory that `src/memory.rs` gives.
//!
//! Every test file uses some of this and none uses all of it.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use table_log::{
    Action, AddFile, CommitInfo, Field, Kind, ManualClock, Memory, Op, RemoveFile, Request, Row,
    Schema, Snapshot, Store, Table, Value, commit_path, encode_commit, parse_commit, row,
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

/// A folder of the test's own under the system's temporary folder,
/// removed with everything in it when the value is dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(what: &str) -> TempDir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("table-log-test-{}-{what}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("a temporary folder");
        TempDir(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// 2026-12-08 20:00:00 UTC, in milliseconds: the evening of the lesson's
/// small table.
pub const T0: i64 = 1_796_760_000_000;
pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

pub const DAY_07: &str = "2026-12-07";
pub const DAY_08: &str = "2026-12-08";
pub const DAY_09: &str = "2026-12-09";

/// The columns of `trips`: a trip, the card that made it, the station it
/// started at, its fare and its day, the partition column.
pub fn trips_schema() -> Schema {
    Schema::new(vec![
        Field::new("trip_id", Kind::Long),
        Field::new("card_id", Kind::String),
        Field::new("station", Kind::String),
        Field::new("fare_cents", Kind::Long),
        Field::new("dt", Kind::String),
    ])
}

/// A row of `trips`.
pub fn trip(id: i64, card: &str, station: &str, fare: i64, dt: &str) -> Row {
    row([
        ("trip_id", Value::Int(id)),
        ("card_id", Value::from(card)),
        ("station", Value::from(station)),
        ("fare_cents", Value::Int(fare)),
        ("dt", Value::from(dt)),
    ])
}

const STATIONS: [&str; 6] = [
    "Amersfoort",
    "Amsterdam Centraal",
    "Delft",
    "Gouda",
    "Leiden Centraal",
    "Utrecht Centraal",
];

/// `n` trips from `first` on, in day `dt`, with cards and stations and
/// fares that vary.
pub fn trips(first: i64, n: i64, dt: &str, rng: &mut Rng) -> Vec<Row> {
    (first..first + n)
        .map(|id| {
            let card = format!("c{:02}", rng.below(50));
            let station = STATIONS[rng.below(STATIONS.len() as u64) as usize];
            let fare = 90 + rng.below(800) as i64;
            trip(id, &card, station, fare, dt)
        })
        .collect()
}

/// A clock, a store in memory on it, and a table to test.
pub struct Setup {
    pub clock: Arc<ManualClock>,
    pub store: Arc<Memory>,
    pub table: Table,
}

impl Setup {
    /// An empty store, with no table on it yet.
    pub fn empty() -> Setup {
        let clock = Arc::new(ManualClock::new(T0));
        let store = Arc::new(Memory::new(clock.clone()));
        let table = Table::open(store.clone(), clock.clone());
        Setup {
            clock,
            store,
            table,
        }
    }

    /// `trips`, partitioned by `dt`, created at `T0`.
    pub fn trips() -> Setup {
        Setup::trips_with(&[])
    }

    /// `trips` with these table properties.
    pub fn trips_with(configuration: &[(&str, &str)]) -> Setup {
        let setup = Setup::empty();
        let configuration: BTreeMap<String, String> = configuration
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Table::create(
            setup.store.clone(),
            setup.clock.clone(),
            trips_schema(),
            &["dt"],
            configuration,
        )
        .expect("a new table");
        setup
    }

    /// Another client of the same table: what a second cluster is.
    pub fn other(&self) -> Table {
        Table::open(self.store.clone(), self.clock.clone())
    }

    /// The actions of the commit of `version`, read without a request.
    pub fn commit(&self, version: u64) -> Vec<Action> {
        let path = commit_path(version);
        let bytes = self
            .store
            .peek(&path)
            .unwrap_or_else(|| panic!("no commit {path}"));
        parse_commit(&path, &bytes).expect("a commit that parses")
    }

    /// The versions of every commit on the store, in order.
    pub fn versions(&self) -> Vec<u64> {
        self.store
            .paths()
            .iter()
            .filter_map(|p| match table_log::parse_log_path(p) {
                Some(table_log::LogFile::Commit(v)) => Some(v),
                _ => None,
            })
            .collect()
    }

    /// The table at `version`, replayed from the commits by the test
    /// itself, with no request to the store.
    pub fn replayed(&self, version: u64) -> Snapshot {
        Snapshot::replay((0..=version).map(|v| (v, self.commit(v)))).expect("a log that replays")
    }

    /// The data files on the store: every object outside `_delta_log/`.
    pub fn data_files(&self) -> Vec<String> {
        self.store
            .paths()
            .into_iter()
            .filter(|p| !p.starts_with("_delta_log/"))
            .collect()
    }

    /// Every row of the newest version, sorted.
    pub fn rows(&self) -> Vec<Row> {
        let snapshot = self.table.snapshot().expect("the newest version");
        let mut rows = self
            .table
            .read(&snapshot, &table_log::Predicate::True)
            .expect("the rows");
        rows.sort();
        rows
    }

    /// Writes a commit by hand.
    pub fn put_commit(&self, version: u64, actions: &[Action]) {
        self.store
            .put_if_absent(&commit_path(version), &encode_commit(actions))
            .expect("a new commit");
    }
}

/// A `commitInfo` by hand.
pub fn info(timestamp: i64, operation: &str) -> Action {
    Action::CommitInfo(CommitInfo {
        timestamp,
        operation: operation.to_owned(),
        read_version: None,
        is_blind_append: false,
    })
}

/// An `add` by hand, of a file in day `dt`, with no statistics.
pub fn add(path: &str, dt: &str, size: i64) -> Action {
    Action::Add(AddFile {
        path: path.to_owned(),
        partition_values: [("dt".to_owned(), dt.to_owned())].into(),
        size,
        modification_time: T0,
        data_change: true,
        stats: None,
    })
}

/// A `remove` by hand.
pub fn remove(path: &str, at: i64) -> Action {
    Action::Remove(RemoveFile {
        path: path.to_owned(),
        deletion_timestamp: Some(at),
        data_change: true,
    })
}

/// The `add`s of a commit.
pub fn adds(actions: &[Action]) -> Vec<&AddFile> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::Add(add) => Some(add),
            _ => None,
        })
        .collect()
}

/// The paths of the `remove`s of a commit.
pub fn removes(actions: &[Action]) -> Vec<&str> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::Remove(r) => Some(r.path.as_str()),
            _ => None,
        })
        .collect()
}

/// The `commitInfo` of a commit.
pub fn commit_info(actions: &[Action]) -> &CommitInfo {
    actions
        .iter()
        .find_map(|a| match a {
            Action::CommitInfo(c) => Some(c),
            _ => None,
        })
        .expect("a commitInfo")
}

/// The requests of kind `op` among `requests`.
pub fn count(requests: &[Request], op: Op) -> usize {
    requests.iter().filter(|r| r.op == op).count()
}
