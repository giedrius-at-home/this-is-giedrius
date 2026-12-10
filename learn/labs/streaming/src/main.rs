//! `minilog`: append to the lab's log, read it, and break it.
//!
//! ```text
//! minilog append DIR COUNT [--cards K] [--flush always|never|N] [--torn] [--segment-bytes B]
//! minilog open DIR
//! minilog read DIR --offset N [--max M]
//! minilog consume DIR READER [--max M] [--reset none|earliest|latest]
//! minilog retain DIR --segments N
//! minilog tombstone DIR KEY
//! minilog compact DIR
//! minilog table DIR
//! minilog partition DIR COUNT [--partitions P] [--cards K]
//! minilog keys --partitions P KEY...
//! minilog lines COUNT [--cards K] [--from N]
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::exit;
use std::time::Instant;

use streaming_lab::log::{Log, name};
use streaming_lab::{checkin, partition_for_key};

/// The value of `--flag`, or `default`.
fn flag<'a>(args: &'a [String], flag: &str, default: &'a str) -> &'a str {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1))
        .map_or(default, String::as_str)
}

fn number(text: &str, what: &str) -> u64 {
    text.parse()
        .unwrap_or_else(|_| fail(&format!("{what}: a whole number, not {text}")))
}

fn fail(message: &str) -> ! {
    eprintln!("minilog: {message}");
    exit(2)
}

/// Opens a log, saying what recovery did.
fn open(dir: &str, create: bool, segment_bytes: Option<u64>) -> Log {
    if !create && !Path::new(dir).join("segment.bytes").exists() {
        fail(&format!("{dir}: no log here"));
    }
    let log =
        Log::open(Path::new(dir), segment_bytes).unwrap_or_else(|e| fail(&format!("{dir}: {e}")));
    if let Some(note) = &log.recovered {
        println!("{note}");
    }
    log
}

/// "1 entry", "3 entries".
fn counted(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

fn entries(n: usize) -> String {
    counted(n, "entry", "entries")
}

fn summary(log: &Log, dir: &str) {
    println!(
        "{dir}: {} segments, log start {}, next offset {}",
        log.bases.len(),
        log.start(),
        log.next
    );
}

fn append(args: &[String]) {
    let [dir, count, ..] = args else {
        fail("usage: append DIR COUNT [options]")
    };
    let count = number(count, "COUNT");
    let cards = number(flag(args, "--cards", "5"), "--cards");
    let bytes = args.iter().any(|a| a == "--segment-bytes");
    let segment = bytes.then(|| number(flag(args, "--segment-bytes", ""), "--segment-bytes"));
    let torn = args.iter().any(|a| a == "--torn");
    let every = match flag(args, "--flush", "never") {
        "never" => 0,
        "always" => 1,
        n => number(n, "--flush"),
    };
    let mut log = open(dir, true, segment);
    let first = log.next;
    let (mut flushes, clock) = (0, Instant::now());
    for i in 0..count {
        let (key, value) = checkin(log.next, cards);
        let tear = torn && i + 1 == count;
        let offset = log.append(&key, Some(&value), tear).expect("append");
        if tear {
            println!(
                "stopped in the middle of offset {offset}: wrote half of its bytes and returned (--torn)"
            );
        } else if every > 0 && (i + 1) % every == 0 {
            log.flush().expect("flush");
            flushes += 1;
        }
    }
    let seconds = clock.elapsed().as_secs_f64();
    if first < log.next {
        println!("appended offsets {first} to {}", log.next - 1);
    }
    if args.iter().any(|a| a == "--flush") {
        println!(
            "{} records in {seconds:.3} s with {flushes} flushes",
            log.next - first
        );
    }
    summary(&log, dir);
}

fn read(args: &[String]) {
    let [dir, ..] = args else {
        fail("usage: read DIR --offset N [--max M]")
    };
    let offset = number(flag(args, "--offset", "0"), "--offset");
    let max = number(flag(args, "--max", "1"), "--max") as usize;
    let log = open(dir, false, None);
    if offset < log.start() {
        fail(&format!(
            "offset {offset} is before the log start, {}",
            log.start()
        ));
    }
    if offset >= log.next {
        fail(&format!(
            "offset {offset} is not written yet: the next offset is {}",
            log.next
        ));
    }
    let found = log.find(offset).expect("find");
    println!(
        "segment {}: the last base offset at or below {offset}",
        name(found.base, "log")
    );
    match found.entry {
        Some((o, pos)) => println!(
            "index {}: {}; the last at or below {offset} is offset {o} at byte {pos}",
            name(found.base, "index"),
            entries(found.entries)
        ),
        None => println!(
            "index {}: {}, none at or below {offset}: scan from byte 0",
            name(found.base, "index"),
            entries(found.entries)
        ),
    }
    match &found.record {
        Some((record, base, pos)) if *base == found.base => println!(
            "scan: read {} from there; offset {} starts at byte {pos}",
            counted(found.headers, "record header", "record headers"),
            record.offset
        ),
        Some((record, base, pos)) => println!(
            "scan: read {} and reached the end of the segment; the next record is offset {} at byte {pos} of {}",
            counted(found.headers, "record header", "record headers"),
            record.offset,
            name(*base, "log")
        ),
        None => println!("scan: no record at or after {offset}"),
    }
    for record in log.read(offset, max) {
        println!("{}", record.line());
    }
}

fn consume(args: &[String]) {
    let [dir, reader, ..] = args else {
        fail("usage: consume DIR READER [--max M] [--reset R]")
    };
    let max = number(flag(args, "--max", "10"), "--max") as usize;
    let log = open(dir, false, None);
    let file = Path::new(dir).join("readers").join(reader);
    let mut at = match fs::read_to_string(&file) {
        Ok(text) => number(text.trim(), "the reader's offset"),
        Err(_) => {
            println!(
                "reader {reader} is new: it starts at the log start, {}",
                log.start()
            );
            log.start()
        }
    };
    // An offset the log does not hold, below its start or past its end, is
    // out of range: `--reset` decides, as `auto.offset.reset` does.
    if at < log.start() || at > log.next {
        let why = if at < log.start() {
            format!(
                "is before the log start, {}: records {at} to {} were deleted",
                log.start(),
                log.start() - 1
            )
        } else {
            format!("is past the end of the log, {}", log.next)
        };
        match flag(args, "--reset", "none") {
            "earliest" => {
                println!(
                    "reader {reader}: offset {at} {why}; --reset earliest: from {}",
                    log.start()
                );
                at = log.start();
            }
            "latest" => {
                println!(
                    "reader {reader}: offset {at} {why}; --reset latest: from {}",
                    log.next
                );
                at = log.next;
            }
            _ => {
                eprintln!("reader {reader}: offset {at} {why}");
                eprintln!(
                    "run again with --reset earliest or --reset latest to choose where to go"
                );
                exit(1);
            }
        }
    }
    let records = log.read(at, max);
    for record in &records {
        println!("{}", record.line());
    }
    let next = records.last().map_or(at, |r| r.offset + 1);
    fs::create_dir_all(file.parent().unwrap()).expect("readers");
    fs::write(&file, format!("{next}\n")).expect("save the offset");
    println!(
        "reader {reader}: {} records; saved next offset {next} in {}; lag {}",
        records.len(),
        file.display(),
        log.next - next
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = args.split_first() else {
        fail("usage: see src/main.rs")
    };
    match command.as_str() {
        "append" => append(rest),
        "read" => read(rest),
        "consume" => consume(rest),
        "open" => {
            let [dir, ..] = rest else {
                fail("usage: open DIR")
            };
            let log = open(dir, false, None);
            summary(&log, dir);
        }
        "retain" => {
            let [dir, ..] = rest else {
                fail("usage: retain DIR --segments N")
            };
            let keep = number(flag(rest, "--segments", "1"), "--segments") as usize;
            let mut log = open(dir, false, None);
            for base in log.retain(keep).expect("retain") {
                println!("deleted {} and {}", name(base, "log"), name(base, "index"));
            }
            summary(&log, dir);
        }
        "tombstone" => {
            let [dir, key, ..] = rest else {
                fail("usage: tombstone DIR KEY")
            };
            let mut log = open(dir, false, None);
            let offset = log.append(key, None, false).expect("append");
            println!("appended a tombstone for {key} at offset {offset}");
        }
        "compact" => {
            let [dir, ..] = rest else {
                fail("usage: compact DIR")
            };
            let log = open(dir, false, None);
            for (base, before, after) in log.compact().expect("compact") {
                println!("{}: {before} records, kept {after}", name(base, "log"));
            }
            println!(
                "{}: the active segment, not cleaned",
                name(*log.bases.last().unwrap(), "log")
            );
        }
        "table" => {
            let [dir, ..] = rest else {
                fail("usage: table DIR")
            };
            let log = open(dir, false, None);
            let mut table = BTreeMap::new();
            for record in log.read(log.start(), usize::MAX) {
                match record.value {
                    Some(value) => table.insert(record.key, (record.offset, value)),
                    None => table.remove(&record.key),
                };
            }
            for (key, (offset, value)) in &table {
                println!("{key}  {value}  (offset {offset})");
            }
            println!("{} keys", table.len());
        }
        "partition" => {
            let [dir, count, ..] = rest else {
                fail("usage: partition DIR COUNT [--partitions P]")
            };
            let count = number(count, "COUNT");
            let n = number(flag(rest, "--partitions", "3"), "--partitions") as u32;
            let cards = number(flag(rest, "--cards", "5"), "--cards");
            let dirs: Vec<String> = (0..n).map(|p| format!("{dir}/checkins-{p}")).collect();
            let mut logs: Vec<Log> = dirs.iter().map(|d| open(d, true, None)).collect();
            // The check-ins already written, in all partitions, come first.
            let first: u64 = logs.iter().map(|l| l.next).sum();
            for i in first..first + count {
                let (key, value) = checkin(i, cards);
                let p = partition_for_key(key.as_bytes(), n) as usize;
                logs[p].append(&key, Some(&value), false).expect("append");
            }
            for (p, log) in logs.iter().enumerate() {
                let keys: Vec<String> = (1..=cards)
                    .map(|c| format!("card-{c:04}"))
                    .filter(|k| partition_for_key(k.as_bytes(), n) as usize == p)
                    .collect();
                println!("{}: {} records, keys {}", dirs[p], log.next, keys.join(" "));
            }
        }
        "lines" => {
            // Check-ins as `key,value` lines, for Kafka's console producer.
            let [count, ..] = rest else {
                fail("usage: lines COUNT [--cards K] [--from N]")
            };
            let count = number(count, "COUNT");
            let cards = number(flag(rest, "--cards", "5"), "--cards");
            let from = number(flag(rest, "--from", "0"), "--from");
            for i in from..from + count {
                let (key, value) = checkin(i, cards);
                println!("{key},{value}");
            }
        }
        "keys" => {
            let n = number(flag(rest, "--partitions", "3"), "--partitions") as u32;
            for key in rest.iter().skip(2) {
                println!("{key}  partition {}", partition_for_key(key.as_bytes(), n));
            }
        }
        other => fail(&format!("no command {other}: see src/main.rs")),
    }
}
