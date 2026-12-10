//! `parquet-reader`: the build's program. It prints a file's schema and
//! footer, its first rows, counts the rows that match a predicate with the
//! bytes it fetched to find them, and times the decoding of a column.
//! `README.md` shows how.
//!
//! This file comes with the starter and needs no changes: it stands on
//! the library you write, and works once the milestones it uses pass.
//! It is the only place that reads the clock.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use parquet_reader::{
    Array, Codec, Column, Counted, FileSource, LogicalType, Op, PageType, ParquetFile,
    PhysicalType, Predicate, Scalar, Source, TimeUnit, Value, decompress, parse_page_header,
};

const USAGE: &str = "usage:
  parquet-reader schema FILE
  parquet-reader meta FILE
  parquet-reader head FILE [-n ROWS] [COLUMN...]
  parquet-reader count FILE [--select COLUMN,COLUMN...] where COLUMN OP VALUE
  parquet-reader bench FILE COLUMN [--runs N]

OP is one of = != < <= > >=. A VALUE for a date or a timestamp may be
written 2026-12-07 or 2026-12-07T08:30:00 (UTC); quote < and > in a shell.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("parquet-reader: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (Some(command), Some(path)) = (args.first(), args.get(1)) else {
        return Err(USAGE.to_owned());
    };
    let rest = &args[2..];
    match command.as_str() {
        "schema" => schema(&open(path)?),
        "meta" => meta(&open(path)?),
        "head" => head(&open(path)?, rest),
        "count" => count(path, rest),
        "bench" => bench(path, rest),
        _ => Err(USAGE.to_owned()),
    }
}

fn open(path: &str) -> Result<ParquetFile<FileSource>, String> {
    let source = FileSource::open(path).map_err(|e| format!("{path}: {e}"))?;
    ParquetFile::open(source).map_err(|e| format!("{path}: {e}"))
}

fn schema(file: &ParquetFile<FileSource>) -> Result<(), String> {
    println!(
        "{:<24} {:<22} {:<34} {:<9} max def",
        "column", "physical", "logical", ""
    );
    for column in &file.metadata().columns {
        let physical = match column.type_length {
            Some(len) if column.physical == PhysicalType::FixedLenByteArray => {
                format!("{:?}({len})", column.physical)
            }
            _ => format!("{:?}", column.physical),
        };
        let logical = column.logical.map_or(String::new(), |l| format!("{l:?}"));
        println!(
            "{:<24} {:<22} {:<34} {:<9} {}",
            column.name(),
            physical,
            logical,
            format!("{:?}", column.repetition),
            column.max_definition
        );
    }
    Ok(())
}

fn meta(file: &ParquetFile<FileSource>) -> Result<(), String> {
    let metadata = file.metadata();
    println!(
        "{} bytes, {} rows in {} row groups, version {}, written by {}",
        grouped(file.len()),
        grouped(metadata.num_rows as u64),
        metadata.row_groups.len(),
        metadata.version,
        metadata.created_by.as_deref().unwrap_or("?")
    );
    for (g, group) in metadata.row_groups.iter().enumerate() {
        println!(
            "\nrow group {g}: {} rows, {} bytes",
            grouped(group.num_rows as u64),
            grouped(group.total_byte_size as u64)
        );
        for (chunk, column) in group.chunks.iter().zip(&metadata.columns) {
            let (start, size) = chunk.byte_range();
            let bounds = chunk.statistics.as_ref().map_or(String::new(), |s| {
                let show = |b: &Option<Vec<u8>>| {
                    b.as_ref().map_or("?".to_owned(), |b| show_bound(column, b))
                };
                format!(
                    "  min {}  max {}  nulls {}",
                    show(&s.min),
                    show(&s.max),
                    s.null_count.map_or("?".to_owned(), |n| n.to_string())
                )
            });
            println!(
                "  {:<16} {:?} {:?} bytes {}..{} ({}){}",
                column.name(),
                chunk.codec,
                chunk.encodings,
                start,
                start + size,
                grouped(size),
                bounds
            );
        }
    }
    Ok(())
}

fn head(file: &ParquetFile<FileSource>, args: &[String]) -> Result<(), String> {
    let mut rows = 10usize;
    let mut names: Vec<String> = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "-n" {
            let n = args.next().ok_or("-n needs a number")?;
            rows = n
                .parse()
                .map_err(|_| format!("{n} is not a number of rows"))?;
        } else {
            names.push(arg.clone());
        }
    }
    let metadata = file.metadata();
    if names.is_empty() {
        names = metadata.columns.iter().map(Column::name).collect();
    }
    let columns: Vec<&Column> = names
        .iter()
        .map(|n| {
            metadata
                .column_index(n)
                .map(|i| &metadata.columns[i])
                .ok_or(format!("no column {n}"))
        })
        .collect::<Result<_, _>>()?;
    let wanted: Vec<&str> = names.iter().map(String::as_str).collect();
    println!("{}", names.join("\t"));
    let mut printed = 0;
    for g in 0..metadata.row_groups.len() {
        if printed == rows {
            break;
        }
        let arrays = file.read_row_group(g, &wanted).map_err(|e| e.to_string())?;
        let len = arrays.first().map_or(0, Array::len);
        for i in 0..len.min(rows - printed) {
            let line: Vec<String> = arrays
                .iter()
                .zip(&columns)
                .map(|(array, column)| show(column, array.get(i)))
                .collect();
            println!("{}", line.join("\t"));
            printed += 1;
        }
    }
    Ok(())
}

fn count(path: &str, args: &[String]) -> Result<(), String> {
    let mut select: Vec<String> = Vec::new();
    let mut at = 0;
    if args.first().map(String::as_str) == Some("--select") {
        let list = args.get(1).ok_or("--select needs columns")?;
        select = list.split(',').map(str::to_owned).collect();
        at = 2;
    }
    let [word, column, op, value] = &args[at..] else {
        return Err(USAGE.to_owned());
    };
    if word != "where" {
        return Err(USAGE.to_owned());
    }
    let op = Op::parse(op).ok_or(format!("{op} is not an operator"))?;
    let source = Counted::new(FileSource::open(path).map_err(|e| format!("{path}: {e}"))?);
    let file = ParquetFile::open(source).map_err(|e| format!("{path}: {e}"))?;
    let metadata = file.metadata();
    let index = metadata
        .column_index(column)
        .ok_or(format!("no column {column}"))?;
    let value = scalar(&metadata.columns[index], value)?;
    let predicate = Predicate::new(column, op, value);
    let names: Vec<&str> = select.iter().map(String::as_str).collect();
    let scan = file.scan(&names, &predicate).map_err(|e| e.to_string())?;
    let source = file.source();
    println!("rows that match   {}", grouped(scan.rows as u64));
    println!(
        "row groups        {} read, {} skipped",
        scan.row_groups_read, scan.row_groups_skipped
    );
    println!("requests          {}", source.requests());
    println!(
        "bytes fetched     {} of {} ({:.2} %)",
        grouped(source.bytes()),
        grouped(file.len()),
        100.0 * source.bytes() as f64 / file.len() as f64
    );
    Ok(())
}

fn bench(path: &str, args: &[String]) -> Result<(), String> {
    let column = args.first().ok_or(USAGE)?;
    let runs = match args.get(1..) {
        Some([flag, n]) if flag == "--runs" => n.parse().map_err(|_| format!("{n} runs?"))?,
        Some([]) => 5,
        _ => return Err(USAGE.to_owned()),
    };
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let file = ParquetFile::open(bytes).map_err(|e| format!("{path}: {e}"))?;
    let metadata = file.metadata();
    let index = metadata
        .column_index(column)
        .ok_or(format!("no column {column}"))?;
    let rows = metadata.num_rows as f64;

    let mut decode = Duration::MAX;
    let mut snappy = Duration::MAX;
    for _ in 0..runs {
        let start = Instant::now();
        let arrays = file.read_columns(&[column]).map_err(|e| e.to_string())?;
        decode = decode.min(start.elapsed());
        assert_eq!(arrays[0].len() as f64, rows);

        let start = Instant::now();
        for group in &metadata.row_groups {
            let chunk = &group.chunks[index];
            if chunk.codec != Codec::Snappy {
                continue;
            }
            let (offset, size) = chunk.byte_range();
            let bytes = file
                .source()
                .read_at(offset, size as usize)
                .map_err(|e| e.to_string())?;
            decompress_pages(&bytes)?;
        }
        snappy = snappy.min(start.elapsed());
    }
    println!(
        "{column}: {} rows in {:.1} ms, {:.1} million rows a second (best of {runs})",
        grouped(rows as u64),
        decode.as_secs_f64() * 1e3,
        rows / decode.as_secs_f64() / 1e6
    );
    println!(
        "of which Snappy alone: {:.1} ms, {:.0} % of the decoding",
        snappy.as_secs_f64() * 1e3,
        100.0 * snappy.as_secs_f64() / decode.as_secs_f64()
    );
    Ok(())
}

/// Decompresses every page of a Snappy chunk, and nothing more.
fn decompress_pages(bytes: &[u8]) -> Result<(), String> {
    let mut at = 0;
    while at < bytes.len() {
        let (header, len) = parse_page_header(&bytes[at..]).map_err(|e| e.to_string())?;
        let body = bytes
            .get(at + len..at + len + header.compressed_size)
            .ok_or("a page runs past the end of its chunk")?;
        match (header.page_type, header.data_v2) {
            (PageType::DataPageV2, Some(v2)) => {
                let levels = v2.definition_length + v2.repetition_length;
                if v2.is_compressed {
                    let values = body
                        .get(levels..)
                        .zip(header.uncompressed_size.checked_sub(levels))
                        .ok_or("a page's levels are longer than the page")?;
                    decompress(Codec::Snappy, values.0, values.1).map_err(|e| e.to_string())?;
                }
            }
            (PageType::DataPage | PageType::DictionaryPage, _) => {
                decompress(Codec::Snappy, body, header.uncompressed_size)
                    .map_err(|e| e.to_string())?;
            }
            _ => {}
        }
        at += len + header.compressed_size;
    }
    Ok(())
}

/// A value from the command line, as the column compares it.
fn scalar(column: &Column, text: &str) -> Result<Scalar, String> {
    let bad = || format!("{text} is not a value of {}", column.name());
    Ok(match (column.physical, column.logical) {
        (PhysicalType::Int32 | PhysicalType::Int64, Some(LogicalType::Date)) => {
            Scalar::Int(parse_time(text).ok_or_else(bad)?.0)
        }
        (PhysicalType::Int64, Some(LogicalType::Timestamp { unit, .. })) => {
            let (days, seconds) = parse_time(text).ok_or_else(bad)?;
            let per_second = match unit {
                TimeUnit::Millis => 1_000,
                TimeUnit::Micros => 1_000_000,
                TimeUnit::Nanos => 1_000_000_000,
            };
            Scalar::Int((days * 86_400 + seconds) * per_second)
        }
        (PhysicalType::Int32 | PhysicalType::Int64, _) => {
            Scalar::Int(text.parse().map_err(|_| bad())?)
        }
        (PhysicalType::Float | PhysicalType::Double, _) => {
            Scalar::Float(text.parse().map_err(|_| bad())?)
        }
        _ => Scalar::Bytes(text.as_bytes().to_vec()),
    })
}

/// `2026-12-07` or `2026-12-07T08:30:00` as days since 1970 and seconds
/// into the day.
fn parse_time(text: &str) -> Option<(i64, i64)> {
    let (date, time) = text.split_once('T').unwrap_or((text, "00:00:00"));
    let mut d = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.splitn(3, ':').map(|p| p.parse::<i64>().ok());
    let (h, min, s) = (t.next()??, t.next()??, t.next().flatten().unwrap_or(0));
    Some((days_from_civil(y, m, day), h * 3600 + min * 60 + s))
}

/// Days since 1970-01-01 of a date in the Gregorian calendar.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a number of days since 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// A value as a person reads it.
fn show(column: &Column, value: Value<'_>) -> String {
    match (value, column.logical) {
        (Value::Null, _) => "null".to_owned(),
        (Value::Int32(days), Some(LogicalType::Date)) => {
            let (y, m, d) = civil_from_days(i64::from(days));
            format!("{y:04}-{m:02}-{d:02}")
        }
        (Value::Int64(n), Some(LogicalType::Timestamp { unit, utc })) => {
            let per_second = match unit {
                TimeUnit::Millis => 1_000,
                TimeUnit::Micros => 1_000_000,
                TimeUnit::Nanos => 1_000_000_000,
            };
            let (seconds, part) = (n.div_euclid(per_second), n.rem_euclid(per_second));
            let (y, m, d) = civil_from_days(seconds.div_euclid(86_400));
            let s = seconds.rem_euclid(86_400);
            let digits = per_second.ilog10() as usize;
            format!(
                "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{part:0digits$}{}",
                s / 3600,
                s / 60 % 60,
                s % 60,
                if utc { "Z" } else { "" }
            )
        }
        (Value::Int32(n), Some(LogicalType::Decimal { scale, .. })) => {
            decimal(i128::from(n), scale)
        }
        (Value::Int64(n), Some(LogicalType::Decimal { scale, .. })) => {
            decimal(i128::from(n), scale)
        }
        (Value::Bytes(b), Some(LogicalType::Decimal { scale, .. })) if b.len() <= 16 => {
            let mut n: i128 = if b.first().is_some_and(|&x| x >= 0x80) {
                -1
            } else {
                0
            };
            for &x in b {
                n = (n << 8) | i128::from(x);
            }
            decimal(n, scale)
        }
        (Value::Bytes(b), Some(LogicalType::String | LogicalType::Enum | LogicalType::Json)) => {
            String::from_utf8_lossy(b).into_owned()
        }
        (Value::Bytes(b), _) => b.iter().map(|x| format!("{x:02x}")).collect(),
        (Value::Boolean(v), _) => v.to_string(),
        (Value::Int32(v), _) => v.to_string(),
        (Value::Int64(v), _) => v.to_string(),
        (Value::Float(v), _) => format!("{v:?}"),
        (Value::Double(v), _) => format!("{v:?}"),
    }
}

fn decimal(n: i128, scale: i32) -> String {
    if scale <= 0 {
        return n.to_string();
    }
    let digits = format!("{:0width$}", n.unsigned_abs(), width = scale as usize + 1);
    let (whole, part) = digits.split_at(digits.len() - scale as usize);
    format!("{}{whole}.{part}", if n < 0 { "-" } else { "" })
}

/// A bound from the footer as a person reads it.
fn show_bound(column: &Column, bytes: &[u8]) -> String {
    let value = match (column.physical, bytes.len()) {
        (PhysicalType::Int32, 4) => Value::Int32(i32::from_le_bytes(bytes.try_into().unwrap())),
        (PhysicalType::Int64, 8) => Value::Int64(i64::from_le_bytes(bytes.try_into().unwrap())),
        (PhysicalType::Float, 4) => Value::Float(f32::from_le_bytes(bytes.try_into().unwrap())),
        (PhysicalType::Double, 8) => Value::Double(f64::from_le_bytes(bytes.try_into().unwrap())),
        (PhysicalType::Boolean, 1) => Value::Boolean(bytes[0] != 0),
        _ => Value::Bytes(bytes),
    };
    show(column, value)
}

/// A number with a space between each group of three digits.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out
}
