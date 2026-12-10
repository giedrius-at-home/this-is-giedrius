//! `stream-log`: the build's program. It appends to a topic and reads it
//! by hand, consumes it as a group, makes test data, runs the windowed
//! count, and takes the measurements. `README.md` shows how.
//!
//! This file comes with the starter and needs no changes: it stands on
//! the library you write, and works once the milestones it uses pass.
//! It is the only place that reads the clock.

use std::fs;
use std::io;
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use stream_log::{
    Disk, Flush, Group, Job, JobConfig, Log, LogConfig, OffsetReset, Record, Sink, Storage, Topic,
    TopicConfig, WindowResult,
};

const USAGE: &str = "usage:
  stream-log append --dir DIR --topic T [--key K] [--time MS] VALUE...
  stream-log read --dir DIR --topic T [--partition N] [--from OFFSET] [--max N]
  stream-log groups --dir DIR --topic T --group G [--member M] [--max N]
                    [--reset earliest|latest|none] [--commit]
  stream-log gen --dir DIR --topic T --events N [--stations N] [--rate PER_S]
                 [--tunnel PERCENT] [--seed N]
  stream-log run-windows --dir DIR --topic T --window MS --allowance MS
                         [--job NAME] [--max N] [--print]
  stream-log bench-append --dir DIR --records N [--size BYTES] [--batch N]
                          [--flush every|never|N]
  stream-log bench-read --dir DIR --mib N
  stream-log bench-recover --dir DIR --mib N

Every command on a topic also takes [--partitions P], 4 by default: give
the same number every time.";

/// The start of the generated check-ins: Monday 7 December 2026, 08:00
/// in Amsterdam (07:00 UTC), in milliseconds since 1970.
const GEN_START_MS: i64 = 1_796_626_800_000;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("stream-log: {error}");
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
        "append" => append(&options),
        "read" => read(&options),
        "groups" => groups(&options),
        "gen" => generate(&options),
        "run-windows" => run_windows(&options),
        "bench-append" => bench_append(&options),
        "bench-read" => bench_read(&options),
        "bench-recover" => bench_recover(&options),
        _ => Err(USAGE.to_owned()),
    }
}

fn text<E: std::fmt::Display>(error: E) -> String {
    error.to_string()
}

fn storage(options: &Options) -> Result<Arc<dyn Storage>, String> {
    Ok(Arc::new(Disk::new(options.need("dir")?).map_err(text)?))
}

fn open_topic(options: &Options, storage: Arc<dyn Storage>) -> Result<Topic, String> {
    let config = TopicConfig {
        partitions: options.number("partitions", 4)?,
        ..TopicConfig::default()
    };
    Topic::open(storage, options.need("topic")?, config).map_err(text)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// A key or a value as text, for a terminal.
fn show(bytes: &Option<Vec<u8>>) -> String {
    match bytes {
        None => "(none)".to_owned(),
        Some(bytes) => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn append(options: &Options) -> Result<(), String> {
    let mut topic = open_topic(options, storage(options)?)?;
    let time = options.number("time", now_ms())?;
    let records: Vec<Record> = options
        .free
        .iter()
        .map(|value| Record {
            timestamp: time,
            key: options.get("key").map(|k| k.as_bytes().to_vec()),
            value: Some(value.as_bytes().to_vec()),
        })
        .collect();
    if records.is_empty() {
        return Err("nothing to append: give one or more values".to_owned());
    }
    for (partition, offset) in topic.send(records).map_err(text)? {
        println!("partition {partition} offset {offset}");
    }
    Ok(())
}

fn read(options: &Options) -> Result<(), String> {
    let topic = open_topic(options, storage(options)?)?;
    let max: usize = options.number("max", 20)?;
    let partitions: Vec<u32> = match options.get("partition") {
        Some(p) => vec![p.parse().map_err(|_| format!("--partition {p}?"))?],
        None => (0..topic.partitions()).collect(),
    };
    for partition in partitions {
        let log = topic.log(partition);
        println!(
            "partition {partition}: offsets {} up to {}, {} segments, {} bytes",
            log.start_offset(),
            log.next_offset(),
            log.segments().len(),
            log.size_bytes()
        );
        let mut from = options.number("from", log.start_offset())?;
        let mut shown = 0;
        while shown < max && from < log.next_offset() {
            let batches = log.read(from, 1 << 20).map_err(text)?;
            if batches.is_empty() {
                break;
            }
            for (offset, record) in batches.into_iter().flat_map(|b| b.records) {
                if offset >= from && shown < max {
                    println!(
                        "  {offset:>8}  {}  {}  {}",
                        record.timestamp,
                        show(&record.key),
                        show(&record.value)
                    );
                    shown += 1;
                }
                from = from.max(offset + 1);
            }
        }
    }
    Ok(())
}

fn groups(options: &Options) -> Result<(), String> {
    let storage = storage(options)?;
    let topic = open_topic(options, Arc::clone(&storage))?;
    let reset = match options.get("reset").unwrap_or("earliest") {
        "earliest" => OffsetReset::Earliest,
        "latest" => OffsetReset::Latest,
        "none" => OffsetReset::None,
        other => return Err(format!("--reset {other}?")),
    };
    let name = options.need("group")?;
    let mut group =
        Group::open(storage, name, topic.name(), topic.partitions(), reset).map_err(text)?;
    let member = options.get("member").unwrap_or("console");
    let generation = group.join(member).map_err(text)?;
    let messages = group
        .poll(&topic, member, generation, options.number("max", 10)?)
        .map_err(text)?;
    for message in &messages {
        println!(
            "partition {} offset {:>8}  {}  {}",
            message.partition,
            message.offset,
            show(&message.record.key),
            show(&message.record.value)
        );
    }
    if options.flag("commit") {
        group.commit(member, generation).map_err(text)?;
    }
    for partition in 0..topic.partitions() {
        let end = topic.log(partition).next_offset();
        match group.committed(partition) {
            Some(offset) => println!(
                "group {name}, partition {partition}: committed {offset}, lag {}",
                end.saturating_sub(offset)
            ),
            None => println!("group {name}, partition {partition}: nothing committed"),
        }
    }
    Ok(())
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

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Check-ins at stations, produced in the order they arrive: most a few
/// seconds after the gate saw the card, the share held in a tunnel 1 to
/// 12 minutes after, as in the lesson on event time.
fn generate(options: &Options) -> Result<(), String> {
    let mut topic = open_topic(options, storage(options)?)?;
    let events: u64 = options.number("events", 0)?;
    let stations: u64 = options.number("stations", 400)?;
    let rate: u64 = options.number("rate", 100)?;
    let tunnel: u64 = options.number("tunnel", 5)?;
    let mut rng = Rng(options.number::<u64>("seed", 1)?.max(1));
    let mut arrivals: Vec<(i64, Record)> = (0..events)
        .map(|n| {
            let event_time = GEN_START_MS + (n * 1000 / rate.max(1)) as i64;
            let delay = if rng.below(100) < tunnel {
                60_000 + rng.below(11 * 60_000)
            } else {
                2_000 + rng.below(38_000)
            };
            let station = format!("S{:03}", rng.below(stations.max(1)));
            let card = rng.below(1_000_000);
            let value = format!("{{\"card\":{card},\"station\":\"{station}\",\"kind\":\"in\"}}");
            (
                event_time + delay as i64,
                Record::new(event_time, station, value),
            )
        })
        .collect();
    arrivals.sort_by_key(|(arrival, _)| *arrival);
    let started = Instant::now();
    let mut records = arrivals.into_iter().map(|(_, record)| record).peekable();
    while records.peek().is_some() {
        let batch: Vec<Record> = records.by_ref().take(400).collect();
        topic.send(batch).map_err(text)?;
    }
    println!(
        "{events} check-ins at {stations} stations in {} partitions, {tunnel}% held in a tunnel, in {:.2} s",
        topic.partitions(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

/// A sink that counts what it is given, and prints it if asked.
struct Console {
    print: bool,
    results: u64,
    checkins: u64,
    last: u64,
}

impl Sink for Console {
    fn take(&mut self, number: u64, results: &[WindowResult]) -> io::Result<()> {
        if number <= self.last {
            return Ok(());
        }
        self.last = number;
        for result in results {
            self.results += 1;
            self.checkins += result.count;
            if self.print {
                println!(
                    "{} {} +{} min: {}",
                    String::from_utf8_lossy(&result.key),
                    result.start,
                    (result.end - result.start) / 60_000,
                    result.count
                );
            }
        }
        Ok(())
    }
}

fn run_windows(options: &Options) -> Result<(), String> {
    let storage = storage(options)?;
    let topic = open_topic(options, Arc::clone(&storage))?;
    let config = JobConfig {
        window_ms: options.number("window", 300_000)?,
        allowance_ms: options.number("allowance", 60_000)?,
        max_records: options.number("max", 1000)?,
    };
    let dir = format!("jobs/{}", options.get("job").unwrap_or("windows"));
    let mut job = Job::open(storage, &dir, &topic, config).map_err(text)?;
    let mut sink = Console {
        print: options.flag("print"),
        results: 0,
        checkins: 0,
        last: job.checkpoint(),
    };
    let started = Instant::now();
    let (mut records, mut most) = (0, job.windows().open_windows());
    loop {
        let n = job.step(&topic, &mut sink).map_err(text)?;
        if n == 0 {
            break;
        }
        records += n;
        most = most.max(job.windows().open_windows());
    }
    println!(
        "{records} records in {:.2} s, {} checkpoints; {} results counting {} check-ins, {} late; \
         at most {most} open windows after a step, {} open now",
        started.elapsed().as_secs_f64(),
        job.checkpoint(),
        sink.results,
        sink.checkins,
        job.windows().late(),
        job.windows().open_windows()
    );
    Ok(())
}

/// A folder of the program's own inside `--dir`, emptied first.
fn fresh(options: &Options, name: &str) -> Result<Arc<dyn Storage>, String> {
    let root = Path::new(options.need("dir")?).join(name);
    if root.exists() {
        fs::remove_dir_all(&root).map_err(text)?;
    }
    Ok(Arc::new(Disk::new(root).map_err(text)?))
}

fn bench_append(options: &Options) -> Result<(), String> {
    let count: u64 = options.number("records", 0)?;
    let size: usize = options.number("size", 100)?;
    let batch: usize = options.number("batch", 1)?;
    let flush = match options.get("flush").unwrap_or("never") {
        "every" => Flush::EveryAppend,
        "never" => Flush::Never,
        n => Flush::Every(n.parse().map_err(|_| format!("--flush {n}?"))?),
    };
    let storage = fresh(options, "stream-log-bench-append")?;
    let config = LogConfig {
        segment_bytes: 64 << 20,
        flush,
        ..LogConfig::default()
    };
    let mut log = Log::open(storage, "bench-0", config).map_err(text)?;
    // The value is `size` bytes less the record's own 20.
    let value = vec![b'x'; size.saturating_sub(20)];
    let records: Vec<Record> = (0..batch)
        .map(|_| Record::keyless(0, value.clone()))
        .collect();
    let appends = count.div_ceil(batch.max(1) as u64);
    let started = Instant::now();
    for _ in 0..appends {
        log.append(&records).map_err(text)?;
    }
    let seconds = started.elapsed().as_secs_f64();
    println!(
        "{appends} appends of {batch} records of {size} bytes, flush {flush:?}: {:.2} s, \
         {:.0} appends/s, {:.1} MB/s",
        seconds,
        appends as f64 / seconds,
        log.size_bytes() as f64 / seconds / 1e6
    );
    Ok(())
}

fn bench_read(options: &Options) -> Result<(), String> {
    let mib: u64 = options.number("mib", 256)?;
    let root = Path::new(options.need("dir")?).join("stream-log-bench-read");
    let config = LogConfig {
        segment_bytes: 64 << 20,
        ..LogConfig::default()
    };
    let storage: Arc<dyn Storage> = Arc::new(Disk::new(&root).map_err(text)?);
    let mut log = Log::open(Arc::clone(&storage), "read-0", config).map_err(text)?;
    if log.size_bytes() < mib << 20 {
        // Batches of 100 records of 1 000 bytes, about 100 kB each.
        let records: Vec<Record> = (0..100)
            .map(|n| Record::keyless(n, vec![b'r'; 980]))
            .collect();
        let started = Instant::now();
        while log.size_bytes() < mib << 20 {
            log.append(&records).map_err(text)?;
        }
        log.flush().map_err(text)?;
        println!(
            "wrote {} MB in {:.2} s; to read it from the disk and not from the page cache, \
             drop the cache (README) and run this again",
            log.size_bytes() / 1_000_000,
            started.elapsed().as_secs_f64()
        );
    }
    let log = Log::open(storage, "read-0", config).map_err(text)?;
    let started = Instant::now();
    let (mut from, mut bytes) = (log.start_offset(), 0u64);
    while from < log.next_offset() {
        let batches = log.read(from, 1 << 20).map_err(text)?;
        let Some(last) = batches.last() else { break };
        from = last.last_offset() + 1;
        bytes += batches.iter().map(|b| b.encoded_len() as u64).sum::<u64>();
    }
    let seconds = started.elapsed().as_secs_f64();
    println!(
        "read {} MB in {:.2} s: {:.0} MB/s",
        bytes / 1_000_000,
        seconds,
        bytes as f64 / seconds / 1e6
    );
    Ok(())
}

fn bench_recover(options: &Options) -> Result<(), String> {
    let mib: u64 = options.number("mib", 16)?;
    let storage = fresh(options, "stream-log-bench-recover")?;
    let config = LogConfig {
        segment_bytes: (mib + 1) << 20,
        ..LogConfig::default()
    };
    let (segment, size) = {
        let mut log = Log::open(Arc::clone(&storage), "recover-0", config).map_err(text)?;
        // Batches of 10 records of 1 000 bytes, about 10 kB each.
        let records: Vec<Record> = (0..10)
            .map(|n| Record::keyless(n, vec![b'c'; 980]))
            .collect();
        while log.size_bytes() < mib << 20 {
            log.append(&records).map_err(text)?;
        }
        log.flush().map_err(text)?;
        (
            stream_log::log_path("recover-0", log.segments()[0]),
            log.size_bytes(),
        )
    };
    // A torn tail: the last batch loses its last 100 bytes.
    storage.truncate(&segment, size - 100).map_err(text)?;
    let started = Instant::now();
    let log = Log::open(storage, "recover-0", config).map_err(text)?;
    let seconds = started.elapsed().as_secs_f64();
    println!(
        "opened a log whose last segment is {:.1} MB in {:.1} ms ({:.0} MB/s); cut {} bytes",
        size as f64 / 1e6,
        seconds * 1e3,
        size as f64 / seconds / 1e6,
        log.recovery().truncated_bytes
    );
    Ok(())
}

/// `--name value` pairs, `--flag`s and the free words between them.
struct Options {
    named: Vec<(String, Option<String>)>,
    free: Vec<String>,
}

impl Options {
    /// The flags that take no value.
    const FLAGS: [&str; 2] = ["commit", "print"];

    fn parse(args: &[String]) -> Result<Options, String> {
        let mut options = Options {
            named: Vec::new(),
            free: Vec::new(),
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.strip_prefix("--") {
                Some(name) if Self::FLAGS.contains(&name) => {
                    options.named.push((name.to_owned(), None));
                }
                Some(name) => {
                    let value = args
                        .next()
                        .ok_or_else(|| format!("--{name} needs a value"))?;
                    options.named.push((name.to_owned(), Some(value.clone())));
                }
                None => options.free.push(arg.clone()),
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
