//! Milestone 7: a join with a skewed key, made to finish.
//!
//! Run with `cargo test --test m7_skew`.
//!
//! The data is the course's: trips at 20 stations, three in four of them
//! at station 0, Utrecht Centraal. A budget of 16 KiB a task is enough for
//! every station but that one. The plain join must fail on it, clearly;
//! the broadcast join and the salted join must finish inside the same
//! budget and give exactly the rows of the plain join with all the
//! memory it wants.

mod common;

use std::collections::HashMap;

use common::{Rng, TempDir, cluster, registry, within};
use mini_mapreduce::jobs::standard;
use mini_mapreduce::skew::{
    join, salts, stations, stations_salted, trips, trips_broadcast, trips_salted,
};
use mini_mapreduce::{
    Context, DriverConfig, Job, JobError, MapFn, Output, Record, Split, TaskConf, TaskError,
    TaskId, hash, partition, run_local, run_staged,
};

const BUDGET: u64 = 16 << 10;

fn context(budget: u64, args: &[(&str, &str)], side: Vec<Record>) -> Context {
    Context::new(&TaskConf {
        budget,
        args: args
            .iter()
            .map(|(n, v)| (n.to_string(), v.to_string()))
            .collect(),
        side,
        ..TaskConf::default()
    })
    .expect("a context")
}

fn records(pairs: &[(&str, &str)]) -> Vec<Record> {
    pairs.iter().map(|(k, v)| Record::new(*k, *v)).collect()
}

fn mapped(function: MapFn, context: &Context, value: &str) -> Result<Vec<Record>, String> {
    let mut out = Vec::new();
    function(context, &Record::new("line", value), &mut |r| out.push(r))?;
    Ok(out)
}

fn joined(context: &Context, key: &str, values: &[&str]) -> Result<Vec<Record>, String> {
    let mut out = Vec::new();
    let mut values = values.iter().map(|v| v.as_bytes().to_vec());
    join(context, key.as_bytes(), &mut values, &mut |r| out.push(r))?;
    Ok(out)
}

// The pieces.

#[test]
fn the_side_table_is_looked_up_by_key() {
    let side = records(&[("b", "1"), ("a", "2"), ("b", "3"), ("c", "4"), ("", "5")]);
    let context = context(1 << 20, &[], side);
    assert_eq!(
        context.side(b"b"),
        records(&[("b", "1"), ("b", "3")]),
        "every row of the key, in the job's order"
    );
    assert_eq!(context.side(b"a"), records(&[("a", "2")]));
    assert_eq!(context.side(b""), records(&[("", "5")]));
    assert!(context.side(b"bb").is_empty());
    assert!(context.side(b"z").is_empty());
    assert!(
        Context::new(&TaskConf::default())
            .unwrap()
            .side(b"a")
            .is_empty()
    );
}

#[test]
fn a_side_table_over_the_budget_is_refused() {
    let side = records(&[("1", "Utrecht Centraal"), ("2", "Amsterdam Centraal")]);
    // 8 + 1 + 16 and 8 + 1 + 18 bytes.
    let size = 25 + 27;
    assert!(
        Context::new(&TaskConf {
            budget: size,
            side: side.clone(),
            ..TaskConf::default()
        })
        .is_ok()
    );
    let refused = Context::new(&TaskConf {
        budget: size - 1,
        side,
        ..TaskConf::default()
    });
    assert_eq!(
        refused.unwrap_err(),
        TaskError::Function(
            "the broadcast table of 52 bytes is over the budget of 51 bytes".to_owned()
        )
    );
}

#[test]
fn trips_and_stations_are_tagged_by_station() {
    let context = context(1 << 20, &[], vec![]);
    assert_eq!(
        mapped(trips, &context, "17,3,250"),
        Ok(records(&[("3", "T,17,250")]))
    );
    assert_eq!(
        mapped(stations, &context, "3,Utrecht Centraal"),
        Ok(records(&[("3", "S,Utrecht Centraal")]))
    );
    assert_eq!(
        mapped(stations, &context, "4,Den Haag, HS"),
        Ok(records(&[("4", "S,Den Haag, HS")])),
        "a name is everything after the first comma"
    );
    for bad in ["17,3", "17", "17,3,250,1", ""] {
        let error = mapped(trips, &context, bad).expect_err(bad);
        assert!(error.contains("trips"), "{bad:?}: {error}");
    }
    let error = mapped(stations, &context, "Utrecht").expect_err("no comma");
    assert!(error.contains("stations"), "{error}");
}

#[test]
fn the_join_pairs_every_trip_with_every_station_row() {
    let context = context(1 << 20, &[], vec![]);
    assert_eq!(
        joined(
            &context,
            "3",
            &["T,17,250", "S,Utrecht Centraal", "T,18,300"]
        ),
        Ok(records(&[
            ("17", "3,250,Utrecht Centraal"),
            ("18", "3,300,Utrecht Centraal")
        ])),
        "the station may come between the trips"
    );
    assert_eq!(
        joined(&context, "3", &["S,A", "T,1,10", "S,B", "T,2,20"]),
        Ok(records(&[
            ("1", "3,10,A"),
            ("1", "3,10,B"),
            ("2", "3,20,A"),
            ("2", "3,20,B")
        ])),
        "trip after trip, and for each the station rows in order"
    );
    assert_eq!(
        joined(&context, "3", &["T,1,10", "T,2,20"]),
        Ok(vec![]),
        "no station, no row"
    );
    assert_eq!(
        joined(&context, "3", &["S,A"]),
        Ok(vec![]),
        "no trip, no row"
    );
    assert_eq!(
        joined(&context, "3#5", &["T,1,10", "S,A"]),
        Ok(records(&[("1", "3,10,A")])),
        "a salted key joins as its station"
    );
    let error = joined(&context, "3", &["X,1,10"]).expect_err("neither a trip nor a station");
    assert!(!error.is_empty());
}

#[test]
fn the_join_fails_as_soon_as_its_rows_are_over_the_budget() {
    // Each value below is 8 bytes.
    let values = ["T,1,1000", "T,2,2000", "S,Gouda!"];
    let fits = context(24, &[], vec![]);
    assert_eq!(joined(&fits, "7", &values).unwrap().len(), 2);
    let over = context(23, &[], vec![]);
    let error = joined(&over, "7", &values).expect_err("24 bytes in a budget of 23");
    assert!(
        error.contains("budget") && error.contains('7') && error.contains("23"),
        "{error}"
    );
}

#[test]
fn the_broadcast_join_looks_the_station_up_on_the_map_side() {
    let side = records(&[
        ("3", "Utrecht Centraal"),
        ("4", "Delft"),
        ("4", "Delft Campus"),
    ]);
    let context = context(1 << 20, &[], side);
    assert_eq!(
        mapped(trips_broadcast, &context, "17,3,250"),
        Ok(records(&[("17", "3,250,Utrecht Centraal")]))
    );
    assert_eq!(
        mapped(trips_broadcast, &context, "18,4,90"),
        Ok(records(&[
            ("18", "4,90,Delft"),
            ("18", "4,90,Delft Campus")
        ]))
    );
    assert_eq!(
        mapped(trips_broadcast, &context, "19,5,90"),
        Ok(vec![]),
        "a station not in the table"
    );
    assert!(mapped(trips_broadcast, &context, "19,5").is_err());
}

#[test]
fn salting_spreads_a_key_and_copies_its_station() {
    let four = context(1 << 20, &[("salts", "4")], vec![]);
    assert_eq!(salts(&four), Ok(4));
    let salt = hash(b"17") % 4;
    assert_eq!(
        mapped(trips_salted, &four, "17,3,250"),
        Ok(vec![Record::new(format!("3#{salt}"), "T,17,250")]),
        "the salt of a trip is the hash of its id"
    );
    assert_eq!(
        mapped(stations_salted, &four, "3,Utrecht Centraal"),
        Ok(records(&[
            ("3#0", "S,Utrecht Centraal"),
            ("3#1", "S,Utrecht Centraal"),
            ("3#2", "S,Utrecht Centraal"),
            ("3#3", "S,Utrecht Centraal"),
        ]))
    );
    for args in [&[][..], &[("salts", "0")], &[("salts", "many")]] {
        let context = context(1 << 20, args, vec![]);
        let error = salts(&context).expect_err("no valid salts");
        assert!(error.contains("salts"), "{error}");
        assert!(mapped(trips_salted, &context, "17,3,250").is_err());
        assert!(mapped(stations_salted, &context, "3,A").is_err());
    }
}

// Whole joins.

struct Data {
    trips: Vec<Record>,
    stations: Vec<Record>,
    /// The joined rows, worked out with a hash map.
    rows: Vec<Record>,
}

fn data() -> Data {
    let mut rng = Rng::new(42);
    let trips: Vec<Record> = (0..4_000)
        .map(|trip| {
            let station = match rng.below(100) {
                0..75 => 0,
                // A station that is not in the table: an inner join drops it.
                75 => 99,
                _ => 1 + rng.below(19),
            };
            Record::new(
                trip.to_string(),
                format!("{trip},{station},{}", 100 + rng.below(1_900)),
            )
        })
        .collect();
    let names = [
        "Utrecht Centraal",
        "Amsterdam Centraal",
        "Rotterdam Centraal",
    ];
    let stations: Vec<Record> = (0..20)
        .map(|s| {
            let name = names
                .get(s)
                .map_or(format!("Station {s}"), |n| n.to_string());
            Record::new(s.to_string(), format!("{s},{name}"))
        })
        .collect();

    let by_id: HashMap<String, String> = stations
        .iter()
        .map(|r| {
            let (id, name) = std::str::from_utf8(&r.value)
                .unwrap()
                .split_once(',')
                .unwrap();
            (id.to_owned(), name.to_owned())
        })
        .collect();
    let mut rows: Vec<Record> = trips
        .iter()
        .filter_map(|r| {
            let line = std::str::from_utf8(&r.value).unwrap();
            let f: Vec<&str> = line.split(',').collect();
            let name = by_id.get(f[1])?;
            Some(Record::new(f[0], format!("{},{},{name}", f[1], f[2])))
        })
        .collect();
    rows.sort();
    Data {
        trips,
        stations,
        rows,
    }
}

fn splits(map: &str, records: &[Record], size: usize) -> Vec<Split> {
    records
        .chunks(size)
        .map(|chunk| Split {
            map: map.to_owned(),
            records: chunk.to_vec(),
        })
        .collect()
}

fn plain_join(data: &Data, budget: u64) -> Job {
    let mut splits_ = splits("stations", &data.stations, 20);
    splits_.extend(splits("trips", &data.trips, 1_000));
    Job {
        splits: splits_,
        reduce: "join".to_owned(),
        partitions: 8,
        budget,
        ..Job::default()
    }
}

fn broadcast_join(data: &Data, budget: u64) -> Job {
    Job {
        splits: splits("trips-broadcast", &data.trips, 1_000),
        reduce: "identity".to_owned(),
        side: data
            .stations
            .iter()
            .map(|r| {
                let (id, name) = std::str::from_utf8(&r.value)
                    .unwrap()
                    .split_once(',')
                    .unwrap();
                Record::new(id, name)
            })
            .collect(),
        partitions: 8,
        budget,
        ..Job::default()
    }
}

fn salted_join(data: &Data, budget: u64, salts: u32) -> Job {
    let mut splits_ = splits("stations-salted", &data.stations, 20);
    splits_.extend(splits("trips-salted", &data.trips, 1_000));
    Job {
        splits: splits_,
        reduce: "join".to_owned(),
        partitions: 8,
        budget,
        args: vec![("salts".to_owned(), salts.to_string())],
        ..Job::default()
    }
}

/// Checks that the job failed in the reduce task of the partition of
/// `key`, which holds the rows of station 0.
#[track_caller]
fn assert_over_budget(result: Result<Output, JobError>, key: &[u8], what: &str) {
    let hot = partition(key, 8);
    match result {
        Err(JobError::TaskFailed {
            task: TaskId::Reduce(p),
            reason,
            ..
        }) => {
            assert_eq!(
                p, hot,
                "{what}: the reduce task of the hot key's partition fails"
            );
            assert!(
                reason.contains("budget"),
                "{what}: the reason says why: {reason}"
            );
        }
        other => panic!("{what}: the plain join must fail on its hot key, and got {other:?}"),
    }
}

#[test]
fn all_three_joins_give_the_same_rows_with_memory_to_spare() {
    let data = data();
    let registry = standard();
    for (what, job) in [
        ("plain", plain_join(&data, 1 << 20)),
        ("broadcast", broadcast_join(&data, 1 << 20)),
        ("salted", salted_join(&data, 1 << 20, 8)),
    ] {
        let output = run_local(&job, &registry).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(
            output.rows().len(),
            data.rows.len(),
            "{what}: the number of rows"
        );
        assert!(
            output.rows() == data.rows,
            "{what}: the rows differ from a join by hand"
        );
    }
}

#[test]
fn with_a_small_budget_only_the_plain_join_fails() {
    let data = data();
    let registry = standard();
    let dir = TempDir::new("m7");
    assert_over_budget(
        run_local(&plain_join(&data, BUDGET), &registry),
        b"0",
        "in memory",
    );
    assert_over_budget(
        run_staged(&plain_join(&data, BUDGET), &registry, dir.path()),
        b"0",
        "through files",
    );
    for (what, job) in [
        ("broadcast", broadcast_join(&data, BUDGET)),
        ("salted, 16 salts", salted_join(&data, BUDGET, 16)),
    ] {
        for staged in [false, true] {
            let output = if staged {
                run_staged(&job, &registry, dir.path())
            } else {
                run_local(&job, &registry)
            }
            .unwrap_or_else(|e| {
                panic!("{what}, staged {staged}: it must finish in {BUDGET} bytes, and: {e}")
            });
            assert!(
                output.rows() == data.rows,
                "{what}, staged {staged}: the rows differ"
            );
        }
    }
    // Too few salts leave too much on one key.
    assert_over_budget(
        run_local(&salted_join(&data, BUDGET, 1), &registry),
        b"0#0",
        "salted, 1 salt",
    );
}

#[test]
fn a_table_too_large_to_broadcast_fails_the_task() {
    let data = data();
    let mut job = broadcast_join(&data, BUDGET);
    job.side = data.trips.clone();
    match run_local(&job, &standard()) {
        Err(JobError::TaskFailed { reason, .. }) => {
            assert!(reason.contains("broadcast"), "{reason}")
        }
        other => panic!(
            "a side table of {} rows in {BUDGET} bytes: got {other:?}",
            data.trips.len()
        ),
    }
}

#[test]
fn salting_evens_out_the_partitions() {
    let data = data();
    let registry = standard();
    let skew = |output: &Output| {
        let bytes = &output.stats.partition_bytes;
        let largest = *bytes.iter().max().unwrap() as f64;
        largest / (bytes.iter().sum::<u64>() as f64 / bytes.len() as f64)
    };
    let plain = skew(&run_local(&plain_join(&data, 1 << 20), &registry).unwrap());
    let salted = skew(&run_local(&salted_join(&data, 1 << 20, 16), &registry).unwrap());
    assert!(
        plain > 4.0,
        "the plain join's largest partition is {plain:.2} times the mean"
    );
    assert!(
        salted < 2.0,
        "the salted join's largest partition is {salted:.2} times the mean"
    );
}

#[test]
fn the_joins_on_the_network() {
    within(120, "the three joins on three workers", || {
        let cluster = cluster(3, DriverConfig::default());
        let data = data();
        let result = cluster.driver.run(&plain_join(&data, BUDGET), &mut |_| {});
        assert_over_budget(result, b"0", "on the network");
        for (what, job) in [
            ("broadcast", broadcast_join(&data, BUDGET)),
            ("salted", salted_join(&data, BUDGET, 16)),
        ] {
            let output = cluster
                .driver
                .run(&job, &mut |_| {})
                .unwrap_or_else(|e| panic!("{what} on the network: {e}"));
            assert!(
                output.rows() == data.rows,
                "{what} on the network: the rows differ"
            );
        }
        // The registry of the tests holds the same join.
        assert!(registry().reduce("join").is_ok());
    });
}
