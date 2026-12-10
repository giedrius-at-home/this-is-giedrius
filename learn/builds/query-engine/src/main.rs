//! `qe`: the build's program. It writes the course's tables as CSV, runs
//! a query on them by hand, and takes the measurements. `README.md` shows
//! how.
//!
//! This file comes with the starter and needs no changes: it stands on
//! the library you write, and each command works once the milestones it
//! uses pass.

use std::fs::{self, File};
use std::hint::black_box;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use query_engine::{
    Agg, Batch, Bitmap, Column, ColumnData, DataType, Field, JoinKind, Plan, Schema, SortKey,
    Table, Value, col, execute, execute_parallel, lit, optimise, row_plan,
};

const USAGE: &str = "usage:
  qe gen --dir DIR [--rows N] [--seed N]
  qe query --dir DIR [--threads N]
  qe bench-volcano --dir DIR
  qe bench-groups [--rows N] [--groups N,N,...]
  qe bench-threads --dir DIR [--max N]";

/// 2026-01-01, 2026-12-01 and 2027-01-01 at 00:00 UTC, in seconds since
/// 1970: `started_at` is in these units.
const NEW_YEAR: i64 = 1_767_225_600;
const DECEMBER: i64 = 1_796_083_200;
const NEXT_YEAR: i64 = 1_798_761_600;

/// Rows of `trips` that `gen` writes unless told: 2²¹.
const ROWS: u64 = 2_097_152;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("qe: {error}");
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
        "gen" => generate(&options),
        "query" => query(&options),
        "bench-volcano" => bench_volcano(&options),
        "bench-groups" => bench_groups(&options),
        "bench-threads" => bench_threads(&options),
        _ => Err(USAGE.to_owned()),
    }
}

fn text<E: std::fmt::Display>(error: E) -> String {
    error.to_string()
}

fn trips_schema() -> Schema {
    Schema::new(vec![
        Field::new("trip_id", DataType::Int64),
        Field::new("card_id", DataType::Int64),
        Field::new("station_id", DataType::Int64),
        Field::new("started_at", DataType::Int64),
        Field::new("line", DataType::Utf8),
        Field::new("fare_cents", DataType::Int64),
        Field::new("distance_km", DataType::Float64),
    ])
}

fn stations_schema() -> Schema {
    Schema::new(vec![
        Field::new("station_id", DataType::Int64),
        Field::new("name", DataType::Utf8),
        Field::new("city", DataType::Utf8),
        Field::new("province", DataType::Utf8),
    ])
}

const PROVINCES: [&str; 12] = [
    "Utrecht",
    "Noord-Holland",
    "Zuid-Holland",
    "Noord-Brabant",
    "Gelderland",
    "Overijssel",
    "Limburg",
    "Groningen",
    "Friesland",
    "Drenthe",
    "Flevoland",
    "Zeeland",
];

/// SplitMix64, the generator of the course's lab.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// The lab's tables in a small form: 400 stations in 120 cities in the 12
/// provinces, and trips through 2026 in time order, station r drawn with
/// weight 1/r, a tenth as many cards as trips, a third of the trips
/// Intercity and long.
fn generate(options: &Options) -> Result<(), String> {
    let dir = Path::new(options.need("dir")?);
    let rows: u64 = options.number("rows", ROWS)?;
    let seed: u64 = options.number("seed", 42)?;
    fs::create_dir_all(dir).map_err(text)?;

    let mut out = BufWriter::new(File::create(dir.join("stations.csv")).map_err(text)?);
    writeln!(out, "station_id,name,city,province").map_err(text)?;
    for s in 1..=400u64 {
        let city = (s - 1) % 120 + 1;
        let province = PROVINCES[((city - 1) % 12) as usize];
        writeln!(out, "{s},Station {s},City {city},{province}").map_err(text)?;
    }
    out.flush().map_err(text)?;

    let mut cumulative = Vec::with_capacity(400);
    let mut total = 0;
    for r in 1..=400u64 {
        total += 1_000_000_000 / r;
        cumulative.push(total);
    }
    let cards = (rows / 10).max(1);
    let mut rng = Rng(seed ^ 0x7121);
    let started = Instant::now();
    let mut out = BufWriter::new(File::create(dir.join("trips.csv")).map_err(text)?);
    writeln!(
        out,
        "trip_id,card_id,station_id,started_at,line,fare_cents,distance_km"
    )
    .map_err(text)?;
    for t in 0..rows {
        let card = 1 + rng.below(cards);
        let pick = rng.below(total);
        let station = 1 + cumulative.partition_point(|&c| c <= pick) as u64;
        let day = (t * 365 / rows) as i64;
        let second = 5 * 3600 + rng.below(19 * 3600) as i64;
        let (line, tenths) = if rng.below(100) < 30 {
            ("IC", 200 + rng.below(1801))
        } else {
            ("Sprinter", 10 + rng.below(391))
        };
        let fare = 100 + tenths * 18 / 10;
        writeln!(
            out,
            "{},{card},{station},{},{line},{fare},{}.{}",
            t + 1,
            NEW_YEAR + day * 86_400 + second,
            tenths / 10,
            tenths % 10
        )
        .map_err(text)?;
    }
    out.flush().map_err(text)?;
    println!(
        "wrote {rows} trips and 400 stations to {} in {:.1} s",
        dir.display(),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

/// A table from `DIR/NAME.csv`, timed.
fn load(options: &Options, name: &str, schema: Schema) -> Result<Arc<Table>, String> {
    let path = Path::new(options.need("dir")?).join(format!("{name}.csv"));
    let file = File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let started = Instant::now();
    let table = Table::read_csv(BufReader::new(file), schema, 1024).map_err(text)?;
    eprintln!(
        "loaded {} rows of {name} in {:.2} s",
        table.num_rows(),
        started.elapsed().as_secs_f64()
    );
    Ok(Arc::new(table))
}

/// The December filter on `t.started_at`.
fn december() -> query_engine::Expr {
    col("t.started_at")
        .gt_eq(lit(DECEMBER))
        .and(col("t.started_at").lt(lit(NEXT_YEAR)))
}

fn show(value: &Value) -> String {
    match value {
        Value::Null => "NULL".to_owned(),
        Value::Int64(x) => x.to_string(),
        Value::Float64(x) => format!("{x:.3}"),
        Value::Utf8(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
    }
}

/// Fares by province for December, largest first: the course's running
/// query, through the optimiser.
fn query(options: &Options) -> Result<(), String> {
    let trips = load(options, "trips", trips_schema())?;
    let stations = load(options, "stations", stations_schema())?;
    let plan = Plan::scan("t", trips)
        .join(
            Plan::scan("s", stations),
            JoinKind::Inner,
            &[("t.station_id", "s.station_id")],
        )
        .filter(december())
        .aggregate(
            &["s.province"],
            vec![Agg::count_star("trips"), Agg::sum("t.fare_cents", "total")],
        )
        .sort(vec![SortKey::desc("total")]);
    println!("The plan as written:\n{plan}");
    let plan = optimise(plan);
    println!("The plan as optimised:\n{plan}");
    let threads = options.number("threads", 1)?;
    let started = Instant::now();
    let result = execute_parallel(&plan, threads).map_err(text)?;
    let seconds = started.elapsed().as_secs_f64();
    let names: Vec<&str> = result
        .schema()
        .fields
        .iter()
        .map(|f| f.name.as_str())
        .collect();
    println!("{}", names.join("\t"));
    for row in result.rows() {
        let row: Vec<String> = row.iter().map(show).collect();
        println!("{}", row.join("\t"));
    }
    println!("{} rows in {:.1} ms", result.num_rows(), seconds * 1e3);
    Ok(())
}

/// The best of three runs of `f`, in seconds.
fn best_of_three(mut f: impl FnMut()) -> f64 {
    (0..3)
        .map(|_| {
            let started = Instant::now();
            f();
            started.elapsed().as_secs_f64()
        })
        .fold(f64::INFINITY, f64::min)
}

fn report(what: &str, rows: usize, seconds: f64) {
    println!(
        "{what:<34} {:>7.1} ns a row  {:>8.1} M rows/s",
        seconds * 1e9 / rows as f64,
        rows as f64 / seconds / 1e6
    );
}

/// `SELECT sum(fare_cents) FROM trips WHERE started_at in December`: the
/// loop a compiler writes, one row at a time, and a batch at a time in
/// batches of several sizes.
fn bench_volcano(options: &Options) -> Result<(), String> {
    let trips = load(options, "trips", trips_schema())?;
    // Only the two columns the query reads, so that every engine reads
    // the same bytes.
    let narrow = execute(&Plan::scan("t", trips).project(vec![
        (col("t.started_at"), "started_at"),
        (col("t.fare_cents"), "fare_cents"),
    ]))
    .map_err(text)?;
    let rows = narrow.num_rows();
    let narrow = Arc::new(narrow);

    let mut fused = 0;
    let seconds = best_of_three(|| {
        let mut sum = 0i64;
        for batch in narrow.batches() {
            let (query_engine::ColumnData::Int64(at), query_engine::ColumnData::Int64(fare)) =
                (&batch.column(0).data, &batch.column(1).data)
            else {
                unreachable!("two Int64 columns");
            };
            for (&t, &f) in at.iter().zip(fare) {
                sum += if (DECEMBER..NEXT_YEAR).contains(&t) {
                    f
                } else {
                    0
                };
            }
        }
        fused = black_box(sum);
    });
    report("fused loop, as compiled", rows, seconds);

    let filtered = Plan::scan("t", Arc::clone(&narrow)).filter(december());
    let mut volcano = 0;
    let seconds = best_of_three(|| {
        let mut root = row_plan(&filtered).expect("a plan the row engine runs");
        let mut sum = 0i64;
        while let Some(row) = root.next() {
            if let Value::Int64(fare) = row[1] {
                sum += fare;
            }
        }
        volcano = black_box(sum);
    });
    report("Volcano, one row at a time", rows, seconds);

    for size in [1, 16, 64, 256, 1024] {
        let table = Arc::new(narrow.rebatch(size));
        let plan = Plan::scan("t", table)
            .filter(december())
            .aggregate(&[], vec![Agg::sum("t.fare_cents", "total")]);
        let mut vectorised = Value::Null;
        let seconds = best_of_three(|| {
            let result = execute(&plan).expect("the plan runs");
            vectorised = black_box(result.rows()[0][0].clone());
        });
        report(&format!("vectorised, batches of {size}"), rows, seconds);
        if vectorised != Value::Int64(fused) {
            return Err(format!("the sums differ: {vectorised:?} against {fused}"));
        }
    }
    if volcano != fused {
        return Err(format!("the sums differ: {volcano} against {fused}"));
    }
    println!("sum of December's fares: {fused} cents");
    Ok(())
}

/// `SELECT key, count(*), sum(fare) GROUP BY key` over rows made in
/// memory, as the number of groups grows.
fn bench_groups(options: &Options) -> Result<(), String> {
    let rows: usize = options.number("rows", ROWS as usize)?;
    let groups: Vec<u64> = match options.get("groups") {
        None => vec![16, 1_000, 10_000, 100_000, 1_000_000],
        Some(list) => list
            .split(',')
            .map(|g| g.parse().map_err(|_| format!("--groups {g}?")))
            .collect::<Result<_, _>>()?,
    };
    let schema = Schema::new(vec![
        Field::new("key", DataType::Int64),
        Field::new("fare", DataType::Int64),
    ]);
    for g in groups {
        let mut rng = Rng(7);
        let int64 = |values: Vec<i64>| Column {
            validity: Bitmap::all_valid(values.len()),
            data: ColumnData::Int64(values),
        };
        let batches = (0..rows)
            .step_by(1024)
            .map(|start| {
                let n = 1024.min(rows - start);
                let keys = (0..n).map(|_| rng.below(g.max(1)) as i64).collect();
                let fares = (0..n).map(|_| 100 + rng.below(3000) as i64).collect();
                Batch::new(vec![int64(keys), int64(fares)])
            })
            .collect();
        let table = Arc::new(Table::new(schema.clone(), batches));
        let plan = Plan::scan("t", table).aggregate(
            &["t.key"],
            vec![Agg::count_star("n"), Agg::sum("t.fare", "total")],
        );
        let mut found = 0;
        let seconds = best_of_three(|| {
            found = black_box(execute(&plan).expect("the plan runs").num_rows());
        });
        report(&format!("{g} groups ({found} found)"), rows, seconds);
    }
    Ok(())
}

/// December's trips by station on 1, 2, 3 and more threads.
fn bench_threads(options: &Options) -> Result<(), String> {
    let trips = load(options, "trips", trips_schema())?;
    let narrow = execute(&Plan::scan("t", trips).project(vec![
        (col("t.station_id"), "station_id"),
        (col("t.started_at"), "started_at"),
        (col("t.fare_cents"), "fare_cents"),
        (col("t.distance_km"), "distance_km"),
    ]))
    .map_err(text)?;
    let rows = narrow.num_rows();
    let plan = Plan::scan("t", Arc::new(narrow))
        .filter(december())
        .aggregate(
            &["t.station_id"],
            vec![
                Agg::count_star("trips"),
                Agg::sum("t.fare_cents", "fares"),
                Agg::avg("t.distance_km", "km"),
            ],
        );
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let max: usize = options.number("max", cores)?;
    let mut one = 0.0;
    for threads in 1..=max.max(1) {
        let seconds = best_of_three(|| {
            black_box(execute_parallel(&plan, threads).expect("the plan runs"));
        });
        if threads == 1 {
            one = seconds;
        }
        report(&format!("{threads} threads"), rows, seconds);
        println!("{:>34} {:>7.2}× one thread", "", one / seconds);
    }
    Ok(())
}

/// `--name value` pairs.
struct Options {
    named: Vec<(String, String)>,
}

impl Options {
    fn parse(args: &[String]) -> Result<Options, String> {
        let mut named = Vec::new();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let Some(name) = arg.strip_prefix("--") else {
                return Err(format!("{arg}?\n\n{USAGE}"));
            };
            let value = args
                .next()
                .ok_or_else(|| format!("--{name} needs a value"))?;
            named.push((name.to_owned(), value.clone()));
        }
        Ok(Options { named })
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.named
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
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
