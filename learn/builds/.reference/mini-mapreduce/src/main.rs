//! `mini-mapreduce`: the build's program. It makes test data, starts a
//! worker or a driver as a process of its own, or runs a whole cluster
//! in one process, and prints what a job cost. `README.md` shows how to
//! use it for the measurements.
//!
//! This file comes with the starter and needs no changes: it stands on
//! the library you write, and works once the milestones it uses pass.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use mini_mapreduce::jobs::standard;
use mini_mapreduce::{
    Driver, DriverConfig, Event, Job, Output, Record, Split, WorkerConfig, run_staged, start_worker,
};

const USAGE: &str = "usage:
  mini-mapreduce gen words FILE LINES [SEED]
  mini-mapreduce gen trips FILE ROWS STATIONS HOT_PERCENT [SEED]
  mini-mapreduce gen stations FILE STATIONS
  mini-mapreduce worker --driver ADDR --dir DIR [--listen ADDR] [--advertise ADDR]
  mini-mapreduce driver --listen ADDR --workers N JOB...
  mini-mapreduce run --workers N JOB...          a driver and N workers, as threads
  mini-mapreduce local JOB...                    every task in turn, through files

JOB:
  --job wordcount --input FILE
  --job join|broadcast|salted --trips FILE --stations FILE [--salts N]
  [--partitions R] [--split-lines N] [--combiner] [--budget BYTES]
  [--deadline SECONDS] [--out DIR] [--verbose]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mini-mapreduce: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("gen") => generate(&args[1..]),
        Some("worker") => worker(&Options::parse(&args[1..])?),
        Some("driver") => {
            let options = Options::parse(&args[1..])?;
            let driver = Driver::bind(options.need("listen")?, standard(), options.config()?)
                .map_err(|e| e.to_string())?;
            let workers: usize = options.number("workers", 1)?;
            println!("driver at {}, waiting for {workers} workers", driver.addr());
            driver
                .wait_for_workers(workers, Duration::from_secs(600))
                .map_err(|e| e.to_string())?;
            drive(&driver, &options)
        }
        Some("run") => {
            let options = Options::parse(&args[1..])?;
            let driver = Driver::bind("127.0.0.1:0", standard(), options.config()?)
                .map_err(|e| e.to_string())?;
            let scratch = Scratch::new("run")?;
            let mut handles = Vec::new();
            for n in 0..options.number("workers", 1)? {
                let handle = start_worker(WorkerConfig {
                    driver: driver.addr().to_string(),
                    listen: "127.0.0.1:0".to_owned(),
                    advertise: None,
                    dir: scratch.0.join(format!("worker-{n}")),
                    registry: standard(),
                })
                .map_err(|e| e.to_string())?;
                handles.push(handle);
            }
            drive(&driver, &options)
        }
        Some("local") => {
            let options = Options::parse(&args[1..])?;
            let job = options.job()?;
            let scratch = Scratch::new("local")?;
            let started = Instant::now();
            let output = run_staged(&job, &standard(), &scratch.0).map_err(|e| e.to_string())?;
            report(&job, &output, started.elapsed(), &options)
        }
        _ => Err(USAGE.to_owned()),
    }
}

fn worker(options: &Options) -> Result<(), String> {
    let handle = start_worker(WorkerConfig {
        driver: options.need("driver")?.to_owned(),
        listen: options.get("listen").unwrap_or("127.0.0.1:0").to_owned(),
        advertise: options.get("advertise").map(str::to_owned),
        dir: PathBuf::from(options.need("dir")?),
        registry: standard(),
    })
    .map_err(|e| e.to_string())?;
    println!("worker {} at {}", handle.id(), handle.addr());
    handle.wait();
    Ok(())
}

fn drive(driver: &Driver, options: &Options) -> Result<(), String> {
    let job = options.job()?;
    let verbose = options.flag("verbose");
    let started = Instant::now();
    let output = driver
        .run(&job, &mut |event: &Event| {
            if verbose {
                eprintln!("{:>9.3} s  {event:?}", started.elapsed().as_secs_f64());
            }
        })
        .map_err(|e| e.to_string())?;
    report(&job, &output, started.elapsed(), options)
}

/// Prints what the job cost, and writes its output if asked.
fn report(job: &Job, output: &Output, took: Duration, options: &Options) -> Result<(), String> {
    let stats = &output.stats;
    let r = job.partitions as f64;
    let largest = stats.partition_bytes.iter().copied().max().unwrap_or(0);
    let mean = stats.shuffle_bytes as f64 / r;
    let rows: usize = output.partitions.iter().map(Vec::len).sum();
    println!(
        "map tasks         {}, {} attempts",
        job.splits.len(),
        stats.map_runs
    );
    println!(
        "reduce tasks      {}, {} attempts",
        job.partitions, stats.reduce_runs
    );
    println!("time              {:.3} s", took.as_secs_f64());
    println!("  map stage       {:.3} s", stats.map_time.as_secs_f64());
    println!("  reduce stage    {:.3} s", stats.reduce_time.as_secs_f64());
    println!("input             {} bytes", stats.input_bytes);
    println!(
        "shuffle           {} bytes, {:.3} of the input",
        stats.shuffle_bytes,
        stats.shuffle_bytes as f64 / stats.input_bytes.max(1) as f64
    );
    println!(
        "partitions        largest {largest} bytes, mean {mean:.0}, largest ÷ mean {:.2}",
        largest as f64 / mean.max(1.0)
    );
    if stats.spills > 0 {
        println!("spills            {}", stats.spills);
    }
    println!("output            {rows} records");
    if let Some(dir) = options.get("out") {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        for (p, records) in output.partitions.iter().enumerate() {
            let mut text = Vec::new();
            for record in records {
                text.extend_from_slice(&record.key);
                text.push(b'\t');
                text.extend_from_slice(&record.value);
                text.push(b'\n');
            }
            let path = Path::new(dir).join(format!("part-{p:05}"));
            fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        println!("written to        {dir}/part-*");
    }
    Ok(())
}

/// `--name value` pairs, and `--flag` alone.
struct Options(Vec<(String, Option<String>)>);

impl Options {
    fn parse(args: &[String]) -> Result<Options, String> {
        let mut options = Vec::new();
        let mut args = args.iter().peekable();
        while let Some(arg) = args.next() {
            let name = arg
                .strip_prefix("--")
                .ok_or_else(|| format!("{arg:?} is not an option\n{USAGE}"))?;
            let value = args.next_if(|next| !next.starts_with("--")).cloned();
            options.push((name.to_owned(), value));
        }
        Ok(Options(options))
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| v.as_deref())
    }

    fn need(&self, name: &str) -> Result<&str, String> {
        self.get(name)
            .ok_or_else(|| format!("--{name} is needed\n{USAGE}"))
    }

    fn flag(&self, name: &str) -> bool {
        self.0.iter().any(|(n, _)| n == name)
    }

    fn number<T: std::str::FromStr>(&self, name: &str, default: T) -> Result<T, String> {
        match self.get(name) {
            None => Ok(default),
            Some(text) => text
                .parse()
                .map_err(|_| format!("--{name} {text}: not a number")),
        }
    }

    fn config(&self) -> Result<DriverConfig, String> {
        Ok(DriverConfig {
            deadline: Duration::from_secs(self.number("deadline", 30)?),
            ..DriverConfig::default()
        })
    }

    /// The job the options describe.
    fn job(&self) -> Result<Job, String> {
        let lines: usize = self.number("split-lines", 10_000)?;
        if lines == 0 {
            return Err("--split-lines must be at least 1".to_owned());
        }
        let mut job = Job {
            partitions: self.number("partitions", 8)?,
            budget: self.number("budget", 64 << 20)?,
            ..Job::default()
        };
        let kind = self.need("job")?;
        match kind {
            "wordcount" => {
                job.splits = splits(self.need("input")?, "words", lines)?;
                job.reduce = "sum".to_owned();
                if self.flag("combiner") {
                    job.combiner = Some("sum".to_owned());
                }
            }
            "join" | "broadcast" | "salted" => {
                let trips = self.need("trips")?;
                let stations = self.need("stations")?;
                match kind {
                    "join" => {
                        job.splits = splits(stations, "stations", lines)?;
                        job.splits.extend(splits(trips, "trips", lines)?);
                        job.reduce = "join".to_owned();
                    }
                    "broadcast" => {
                        for split in splits(stations, "stations", usize::MAX)? {
                            for record in split.records {
                                let line = String::from_utf8_lossy(&record.value).into_owned();
                                let (id, name) = line.split_once(',').ok_or_else(|| {
                                    format!("{stations}: {line:?} is not a station")
                                })?;
                                job.side.push(Record::new(id, name));
                            }
                        }
                        job.splits = splits(trips, "trips-broadcast", lines)?;
                        job.reduce = "identity".to_owned();
                    }
                    _ => {
                        job.splits = splits(stations, "stations-salted", lines)?;
                        job.splits.extend(splits(trips, "trips-salted", lines)?);
                        job.reduce = "join".to_owned();
                        job.args.push((
                            "salts".to_owned(),
                            self.number::<u32>("salts", 16)?.to_string(),
                        ));
                    }
                }
            }
            other => return Err(format!("no job is called {other:?}\n{USAGE}")),
        }
        Ok(job)
    }
}

/// The lines of `path` as records (the line's number as the key, the
/// line as the value), cut into splits of `lines` lines for map `map`.
fn splits(path: &str, map: &str, lines: usize) -> Result<Vec<Split>, String> {
    let text = fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let records: Vec<Record> = text
        .split(|&b| b == b'\n')
        .filter(|line| !line.is_empty())
        .enumerate()
        .map(|(n, line)| Record::new(n.to_string(), line))
        .collect();
    Ok(records
        .chunks(lines)
        .map(|chunk| Split {
            map: map.to_owned(),
            records: chunk.to_vec(),
        })
        .collect())
}

/// A directory of this process's own, removed when it is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(what: &str) -> Result<Scratch, String> {
        let dir =
            std::env::temp_dir().join(format!("mini-mapreduce-{what}-{}", std::process::id()));
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Numbers that look random and are the same on every run (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// At least 0 and less than 1.
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }
}

/// `gen`: writes test data.
fn generate(args: &[String]) -> Result<(), String> {
    let number = |at: usize, default: Option<u64>| -> Result<u64, String> {
        match args.get(at) {
            Some(text) => text.parse().map_err(|_| format!("{text}: not a number")),
            None => default.ok_or_else(|| USAGE.to_owned()),
        }
    };
    let path = args.get(1).ok_or_else(|| USAGE.to_owned())?;
    let mut text = String::new();
    match args.first().map(String::as_str) {
        Some("words") => {
            // 10 000 words whose frequencies fall off with their rank, as
            // the words of a language do: word k about 1 ÷ k as often as
            // the first.
            let mut rng = Rng(number(3, Some(1))?.max(1));
            for _ in 0..number(2, None)? {
                let words: Vec<String> = (0..12)
                    .map(|_| format!("w{}", (10_000_f64.powf(rng.unit())) as u64))
                    .collect();
                text.push_str(&words.join(" "));
                text.push('\n');
            }
        }
        Some("trips") => {
            let rows = number(2, None)?;
            let stations = number(3, None)?.max(1);
            let hot = number(4, None)? as f64 / 100.0;
            let mut rng = Rng(number(5, Some(1))?.max(1));
            for trip in 0..rows {
                let station = if rng.unit() < hot {
                    0
                } else {
                    rng.next() % stations
                };
                let fare = 100 + rng.next() % 1_900;
                text.push_str(&format!("{trip},{station},{fare}\n"));
            }
        }
        Some("stations") => {
            for station in 0..number(2, None)? {
                let name = match station {
                    0 => "Utrecht Centraal".to_owned(),
                    1 => "Amsterdam Centraal".to_owned(),
                    2 => "Rotterdam Centraal".to_owned(),
                    n => format!("Station {n}"),
                };
                text.push_str(&format!("{station},{name}\n"));
            }
        }
        _ => return Err(USAGE.to_owned()),
    }
    fs::write(path, text).map_err(|e| format!("{path}: {e}"))
}
