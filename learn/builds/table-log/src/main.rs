//! `table-log`: the build's program. It makes a `trips` table in a folder
//! and changes it by hand, shows its history and its files at any
//! version, compacts and vacuums it, and takes the measurements.
//! `README.md` shows how.
//!
//! This file comes with the starter and needs no changes: it stands on
//! the library you write, and works once the milestones it uses pass.
//! It is the only place that reads the system's clock.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use table_log::{
    Action, AddFile, Clock, CommitInfo, Field, Kind, Local, ManualClock, Predicate, Row, Schema,
    Stats, Store, SystemClock, Table, Value, clock::HOUR_MS, commit_path, encode_commit, row,
};

const USAGE: &str = "usage:
  table-log init --dir DIR [--checkpoint-interval K]
  table-log append --dir DIR [--rows N] [--dt YYYY-MM-DD] [--seed N]
  table-log delete --dir DIR --where COLUMN=VALUE
  table-log update --dir DIR --where COLUMN=VALUE --set COLUMN=VALUE
  table-log history --dir DIR
  table-log files --dir DIR [--version V | --timestamp MS]
  table-log read --dir DIR [--version V] [--where COLUMN=VALUE] [--max N]
  table-log optimize --dir DIR [--target BYTES]
  table-log vacuum --dir DIR [--retention-hours H] [--force]
  table-log bench-commits --dir DIR --writers N [--seconds S]
  table-log bench-load --dir DIR [--commits N]
  table-log bench-delete --dir DIR [--files N] [--mib M]
  table-log bench-history --dir DIR --retention-hours H [--files N] [--mib M] [--hours N]

A --where is COLUMN=VALUE, COLUMN<VALUE or COLUMN>VALUE; a VALUE that is a
whole number is a number, anything else a string.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("table-log: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let Some(command) = args.first() else {
        return Err(USAGE.to_owned());
    };
    let options = Options::parse(&args[1..])?;
    match command.as_str() {
        "init" => init(&options),
        "append" => append(&options),
        "delete" => delete(&options),
        "update" => update(&options),
        "history" => history(&options),
        "files" => files(&options),
        "read" => read(&options),
        "optimize" => optimize(&options),
        "vacuum" => vacuum(&options),
        "bench-commits" => bench_commits(&options),
        "bench-load" => bench_load(&options),
        "bench-delete" => bench_delete(&options),
        "bench-history" => bench_history(&options),
        _ => Err(USAGE.to_owned()),
    }
}

fn text<E: std::fmt::Display>(error: E) -> String {
    error.to_string()
}

/// The table in `--dir`, on the system's clock.
fn open(options: &Options) -> Result<Table, String> {
    let store: Arc<dyn Store> = Arc::new(Local::new(options.need("dir")?).map_err(text)?);
    Ok(Table::open(store, Arc::new(SystemClock)))
}

/// The columns of `trips`, partitioned by `dt`.
fn trips_schema() -> Schema {
    Schema::new(vec![
        Field::new("trip_id", Kind::Long),
        Field::new("card_id", Kind::String),
        Field::new("station", Kind::String),
        Field::new("fare_cents", Kind::Long),
        Field::new("dt", Kind::String),
    ])
}

fn create(store: Arc<dyn Store>, clock: Arc<dyn Clock>, interval: u64) -> Result<Table, String> {
    let configuration: BTreeMap<String, String> =
        [("delta.checkpointInterval".to_owned(), interval.to_string())].into();
    Table::create(store, clock, trips_schema(), &["dt"], configuration).map_err(text)
}

/// Numbers that look random and are the same on every run (xorshift64*).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) % n
    }
}

const STATIONS: [&str; 8] = [
    "Amersfoort",
    "Amsterdam Centraal",
    "Delft",
    "Eindhoven Centraal",
    "Gouda",
    "Leiden Centraal",
    "Rotterdam Centraal",
    "Utrecht Centraal",
];

/// `n` check-ins from trip `first` on, in day `dt`.
fn trips(first: i64, n: i64, dt: &str, rng: &mut Rng) -> Vec<Row> {
    (first..first + n)
        .map(|id| {
            row([
                ("trip_id", Value::Int(id)),
                ("card_id", Value::from(format!("c{:05}", rng.below(20_000)))),
                (
                    "station",
                    Value::from(STATIONS[rng.below(STATIONS.len() as u64) as usize]),
                ),
                ("fare_cents", Value::Int(90 + rng.below(900) as i64)),
                ("dt", Value::from(dt)),
            ])
        })
        .collect()
}

/// A value of a `--where` or a `--set`: a number if it is one.
fn value(text: &str) -> Value {
    text.parse::<i64>()
        .map_or_else(|_| Value::from(text), Value::Int)
}

fn predicate(text: &str) -> Result<Predicate, String> {
    for (sign, make) in [
        ('=', Predicate::Eq as fn(String, Value) -> Predicate),
        ('<', Predicate::Lt),
        ('>', Predicate::Gt),
    ] {
        if let Some((column, v)) = text.split_once(sign) {
            return Ok(make(column.to_owned(), value(v)));
        }
    }
    Err(format!(
        "--where {text}: write COLUMN=VALUE, COLUMN<VALUE or COLUMN>VALUE"
    ))
}

fn init(options: &Options) -> Result<(), String> {
    let store: Arc<dyn Store> = Arc::new(Local::new(options.need("dir")?).map_err(text)?);
    create(
        store,
        Arc::new(SystemClock),
        options.number("checkpoint-interval", 10)?,
    )?;
    println!("created trips, version 0");
    Ok(())
}

fn append(options: &Options) -> Result<(), String> {
    let table = open(options)?;
    let first = table
        .snapshot()
        .map_err(text)?
        .files()
        .filter_map(|f| f.stats.as_ref()?.max_values.get("trip_id")?.as_i64())
        .max()
        .map_or(1, |max| max + 1);
    let mut rng = Rng(options.number("seed", 1)? | 1);
    let rows = trips(
        first,
        options.number("rows", 1_000)?,
        options.get("dt").unwrap_or("2026-12-08"),
        &mut rng,
    );
    let commit = table.append(&rows).map_err(text)?;
    println!(
        "appended trips {first} to {} as version {} ({} attempts)",
        first + rows.len() as i64 - 1,
        commit.version,
        commit.attempts
    );
    Ok(())
}

fn report(change: &table_log::RowChange) {
    match change.version {
        Some(version) => println!("version {version}"),
        None => println!("no row matched: nothing committed"),
    }
    println!(
        "{} rows changed; files: {} skipped by their statistics, {} read, {} rewritten; {} bytes written",
        change.rows_changed,
        change.files_skipped,
        change.files_read,
        change.files_rewritten,
        change.bytes_written
    );
}

fn delete(options: &Options) -> Result<(), String> {
    let table = open(options)?;
    let change = table
        .delete(&predicate(options.need("where")?)?)
        .map_err(text)?;
    report(&change);
    Ok(())
}

fn update(options: &Options) -> Result<(), String> {
    let table = open(options)?;
    let set = options.need("set")?;
    let Some((column, v)) = set.split_once('=') else {
        return Err(format!("--set {set}: write COLUMN=VALUE"));
    };
    let change = table
        .update(
            &predicate(options.need("where")?)?,
            &row([(column, value(v))]),
        )
        .map_err(text)?;
    report(&change);
    Ok(())
}

fn history(options: &Options) -> Result<(), String> {
    let table = open(options)?;
    println!("version  timestamp      read  blind  operation");
    for (version, info) in table.history().map_err(text)? {
        let read = info
            .read_version
            .map_or_else(|| "-".to_owned(), |v| v.to_string());
        println!(
            "{version:>7}  {}  {read:>4}  {:>5}  {}",
            info.timestamp, info.is_blind_append, info.operation
        );
    }
    Ok(())
}

fn snapshot_of(table: &Table, options: &Options) -> Result<table_log::Snapshot, String> {
    match (options.get("version"), options.get("timestamp")) {
        (Some(_), _) => table.snapshot_at(options.number("version", 0)?),
        (None, Some(_)) => table.snapshot_as_of(options.number("timestamp", 0)?),
        (None, None) => table.snapshot(),
    }
    .map_err(text)
}

fn files(options: &Options) -> Result<(), String> {
    let table = open(options)?;
    let snapshot = snapshot_of(&table, options)?;
    let mut bytes = 0;
    let mut rows = 0;
    for file in snapshot.files() {
        let n = file.stats.as_ref().map_or(0, |s| s.num_records);
        println!("{:>10} bytes {n:>8} rows  {}", file.size, file.path);
        bytes += file.size;
        rows += n;
    }
    println!(
        "version {} at {}: {} live files, {bytes} bytes, {rows} rows; {} tombstones",
        snapshot.version(),
        snapshot.timestamp(),
        snapshot.files().count(),
        snapshot.tombstones().count()
    );
    Ok(())
}

fn read(options: &Options) -> Result<(), String> {
    let table = open(options)?;
    let snapshot = snapshot_of(&table, options)?;
    let predicate = match options.get("where") {
        Some(text) => predicate(text)?,
        None => Predicate::True,
    };
    let rows = table.read(&snapshot, &predicate).map_err(text)?;
    for row in rows.iter().take(options.number("max", 20)?) {
        let cells: Vec<String> = row
            .iter()
            .map(|(k, v)| format!("{k}={}", v.to_json()))
            .collect();
        println!("{}", cells.join(" "));
    }
    println!("{} rows at version {}", rows.len(), snapshot.version());
    Ok(())
}

fn optimize(options: &Options) -> Result<(), String> {
    let table = open(options)?;
    let done = table
        .optimize(options.number("target", 128 << 20)?)
        .map_err(text)?;
    match done.version {
        Some(v) => println!(
            "version {v}: {} files packed into {}, {} bytes written",
            done.files_removed, done.files_added, done.bytes_written
        ),
        None => println!("nothing to pack"),
    }
    Ok(())
}

fn vacuum(options: &Options) -> Result<(), String> {
    let table = open(options)?;
    let hours: i64 = options.number("retention-hours", 168)?;
    let done = table
        .vacuum(hours * HOUR_MS, options.flag("force"))
        .map_err(text)?;
    for path in &done.deleted {
        println!("deleted {path}");
    }
    println!(
        "{} files deleted, {} bytes freed",
        done.deleted.len(),
        done.bytes_freed
    );
    Ok(())
}

/// A folder of the program's own under `--dir`, emptied first.
fn fresh(options: &Options, name: &str) -> Result<PathBuf, String> {
    let dir = Path::new(options.need("dir")?).join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(text)?;
    }
    Ok(dir)
}

fn bench_commits(options: &Options) -> Result<(), String> {
    let writers: u64 = options.number("writers", 1)?;
    let seconds: u64 = options.number("seconds", 10)?;
    let dir = fresh(options, &format!("commits-{writers}"))?;
    let store: Arc<dyn Store> = Arc::new(Local::new(&dir).map_err(text)?);
    let table = create(store, Arc::new(SystemClock), 10)?;
    let commits = Arc::new(AtomicU64::new(0));
    let attempts = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let start = Instant::now();
    let handles: Vec<_> = (0..writers)
        .map(|w| {
            let (table, commits, attempts, stop) = (
                table.clone(),
                commits.clone(),
                attempts.clone(),
                stop.clone(),
            );
            thread::spawn(move || -> Result<(), String> {
                let mut rng = Rng(w * 2 + 1);
                let mut n = 0;
                while !stop.load(Ordering::Relaxed) {
                    let rows = trips((w * 1_000_000 + n) as i64, 1, "2026-12-08", &mut rng);
                    let commit = table.append(&rows).map_err(text)?;
                    commits.fetch_add(1, Ordering::Relaxed);
                    attempts.fetch_add(u64::from(commit.attempts), Ordering::Relaxed);
                    n += 1;
                }
                Ok(())
            })
        })
        .collect();
    thread::sleep(Duration::from_secs(seconds));
    stop.store(true, Ordering::Relaxed);
    for handle in handles {
        handle
            .join()
            .map_err(|_| "a writer panicked".to_owned())??;
    }
    let elapsed = start.elapsed().as_secs_f64();
    let commits = commits.load(Ordering::Relaxed);
    let attempts = attempts.load(Ordering::Relaxed);
    println!(
        "{writers} writers, {elapsed:.1} s: {commits} commits, {:.0} a minute; {} attempts, {:.2} retries a commit",
        commits as f64 / elapsed * 60.0,
        attempts,
        (attempts - commits) as f64 / commits.max(1) as f64
    );
    fs::remove_dir_all(&dir).map_err(text)?;
    Ok(())
}

/// The best of three loads of the newest version, in milliseconds.
fn time_load(table: &Table) -> Result<(f64, u64), String> {
    let mut best = f64::MAX;
    let mut version = 0;
    for _ in 0..3 {
        let start = Instant::now();
        version = table.snapshot().map_err(text)?.version();
        best = best.min(start.elapsed().as_secs_f64() * 1e3);
    }
    Ok((best, version))
}

fn bench_load(options: &Options) -> Result<(), String> {
    let n: u64 = options.number("commits", 10_000)?;
    let dir = Path::new(options.need("dir")?).join(format!("load-{n}"));
    let store: Arc<dyn Store> = Arc::new(Local::new(&dir).map_err(text)?);
    let table = Table::open(store.clone(), Arc::new(SystemClock));
    // The log is written once and kept, so that the loads can be run again.
    if table.latest_version().ok() != Some(n) {
        fs::remove_dir_all(&dir).map_err(text)?;
        let store: Arc<dyn Store> = Arc::new(Local::new(&dir).map_err(text)?);
        create(store.clone(), Arc::new(SystemClock), 1_000_000_000)?;
        println!("writing {n} commits of one file each, as a stream would ...");
        let start = Instant::now();
        let mut rng = Rng(7);
        let base = SystemClock.now_ms();
        let fields: Vec<Field> = trips_schema().fields.into_iter().take(4).collect();
        for v in 1..=n {
            let rows = trips(v as i64 * 100, 100, "2026-12-08", &mut rng);
            let time = base + v as i64;
            let actions = [
                Action::CommitInfo(CommitInfo {
                    timestamp: time,
                    operation: "STREAMING UPDATE".to_owned(),
                    read_version: Some(v - 1),
                    is_blind_append: true,
                }),
                Action::Add(AddFile {
                    path: format!("dt=2026-12-08/part-{v:08}.jsonl"),
                    partition_values: [("dt".to_owned(), "2026-12-08".to_owned())].into(),
                    size: 8_000,
                    modification_time: time,
                    data_change: true,
                    stats: Some(Stats::of(&rows, &fields)),
                }),
            ];
            store
                .put_if_absent(&commit_path(v), &encode_commit(&actions))
                .map_err(text)?;
        }
        println!("written in {:.1} s", start.elapsed().as_secs_f64());
    }
    let (without, version) = time_load(&table)?;
    println!("version {version} without a checkpoint: {without:.1} ms");
    let checkpoint = n / 10 * 10;
    table.checkpoint(checkpoint).map_err(text)?;
    let (with, _) = time_load(&table)?;
    println!(
        "with the checkpoint of {checkpoint} and {} commits after it: {with:.1} ms",
        n - checkpoint
    );
    // Leave the log as it was written, for the next run.
    store
        .delete(&table_log::checkpoint_path(checkpoint))
        .map_err(text)?;
    store.delete(table_log::LAST_CHECKPOINT).map_err(text)?;
    Ok(())
}

/// A table of `files` files of about `mib` MiB each in one day, trip ids
/// in order, so that each file's statistics hold a range of its own.
fn big_table(
    store: Arc<dyn Store>,
    clock: Arc<dyn Clock>,
    files: i64,
    mib: i64,
) -> Result<(Table, i64), String> {
    let table = create(store, clock, 10)?;
    let mut rng = Rng(11);
    // A row of trips is about 78 bytes as a line of JSON.
    let rows = mib * (1 << 20) / 78;
    for f in 0..files {
        table
            .append(&trips(f * rows, rows, "2026-12-08", &mut rng))
            .map_err(text)?;
    }
    Ok((table, rows))
}

fn data_bytes(store: &dyn Store) -> Result<u64, String> {
    Ok(store
        .list("", None)
        .map_err(text)?
        .iter()
        .filter(|o| !o.path.starts_with("_delta_log/"))
        .map(|o| o.size)
        .sum())
}

fn bench_delete(options: &Options) -> Result<(), String> {
    let files: i64 = options.number("files", 8)?;
    let mib: i64 = options.number("mib", 8)?;
    let dir = fresh(options, "delete")?;
    let store: Arc<dyn Store> = Arc::new(Local::new(&dir).map_err(text)?);
    let (table, rows) = big_table(store.clone(), Arc::new(SystemClock), files, mib)?;
    let before = data_bytes(store.as_ref())?;
    let victim = rows / 2;
    let start = Instant::now();
    let change = table
        .delete(&Predicate::Eq("trip_id".to_owned(), Value::Int(victim)))
        .map_err(text)?;
    let elapsed = start.elapsed().as_secs_f64() * 1e3;
    let log = store
        .get(&commit_path(change.version.unwrap_or(0)))
        .map_err(text)?
        .len();
    println!("{files} files, {before} bytes of rows; deleted trip {victim} in {elapsed:.0} ms");
    report(&change);
    println!(
        "bytes written: {} of data and {log} of commit, for one row",
        change.bytes_written
    );
    fs::remove_dir_all(&dir).map_err(text)?;
    Ok(())
}

fn bench_history(options: &Options) -> Result<(), String> {
    let hours_kept: i64 = options.number("retention-hours", 168)?;
    let files: i64 = options.number("files", 10)?;
    let mib: i64 = options.number("mib", 1)?;
    let hours: i64 = options.number("hours", 24)?;
    let dir = fresh(options, &format!("history-{hours_kept}"))?;
    let store: Arc<dyn Store> = Arc::new(Local::new(&dir).map_err(text)?);
    let clock = Arc::new(ManualClock::new(SystemClock.now_ms()));
    let (table, rows) = big_table(store.clone(), clock.clone(), files, mib)?;
    let live = data_bytes(store.as_ref())?;
    // Every hour, an update rewrites one file of the table.
    for hour in 1..=hours {
        clock.advance(HOUR_MS);
        let file = hour % files;
        table
            .update(
                &Predicate::Eq("trip_id".to_owned(), Value::Int(file * rows)),
                &row([("fare_cents", Value::Int(hour))]),
            )
            .map_err(text)?;
    }
    let before = data_bytes(store.as_ref())?;
    let done = table.vacuum(hours_kept * HOUR_MS, true).map_err(text)?;
    let after = data_bytes(store.as_ref())?;
    println!(
        "{hours} hourly rewrites of 1 file in {files}; a vacuum with a retention of {hours_kept} h"
    );
    println!(
        "live data {live} bytes; on storage before the vacuum {before} ({:.2} x), after {after} ({:.2} x); {} files deleted",
        before as f64 / live as f64,
        after as f64 / live as f64,
        done.deleted.len()
    );
    fs::remove_dir_all(&dir).map_err(text)?;
    Ok(())
}

struct Options {
    named: Vec<(String, Option<String>)>,
}

impl Options {
    /// The flags that take no value.
    const FLAGS: [&str; 1] = ["force"];

    fn parse(args: &[String]) -> Result<Options, String> {
        let mut options = Options { named: Vec::new() };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let Some(name) = arg.strip_prefix("--") else {
                return Err(format!("{arg}?\n\n{USAGE}"));
            };
            if Self::FLAGS.contains(&name) {
                options.named.push((name.to_owned(), None));
            } else {
                let value = args
                    .next()
                    .ok_or_else(|| format!("--{name} needs a value"))?;
                options.named.push((name.to_owned(), Some(value.clone())));
            }
        }
        Ok(options)
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.named
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| v.as_deref())
    }

    fn flag(&self, name: &str) -> bool {
        self.named.iter().any(|(n, _)| n == name)
    }

    fn need(&self, name: &str) -> Result<&str, String> {
        self.get(name)
            .ok_or_else(|| format!("--{name} is needed\n\n{USAGE}"))
    }

    fn number<T: std::str::FromStr>(&self, name: &str, default: T) -> Result<T, String> {
        match self.get(name) {
            None => Ok(default),
            Some(value) => value
                .parse()
                .map_err(|_| format!("--{name} {value}: not a number")),
        }
    }
}
