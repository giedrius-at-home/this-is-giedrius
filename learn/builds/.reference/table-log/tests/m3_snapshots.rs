//! Milestone 3: snapshots, time travel, and reading with data skipping.
//!
//! Run with `cargo test --test m3_snapshots`.
//!
//! The commits here are written by hand, with the encoder of milestone 2,
//! so that the replay is tested before any transaction exists: the
//! newest action of each path wins, a reader keeps the version it loaded,
//! a timestamp finds its version by a binary search, and a predicate
//! skips the files whose partition values and statistics rule it out,
//! and never a file that holds a match.

mod common;

use std::collections::BTreeMap;

use common::{
    DAY_07, DAY_08, DAY_09, MINUTE, Rng, Setup, T0, add, commit_info, info, remove, trip,
    trips_schema,
};
use table_log::{
    Action, AddFile, Error, Field, Kind, Metadata, Op, Predicate, Protocol, Row, Schema, Snapshot,
    Stats, Store, Table, Txn, Value, commit_path, encode_rows, row,
};

#[test]
fn creating_a_table_writes_version_zero() {
    let setup = Setup::empty();
    let configuration: BTreeMap<String, String> =
        [("delta.checkpointInterval".to_owned(), "5".to_owned())].into();
    Table::create(
        setup.store.clone(),
        setup.clock.clone(),
        trips_schema(),
        &["dt"],
        configuration.clone(),
    )
    .unwrap();
    assert_eq!(setup.versions(), [0]);
    let actions = setup.commit(0);
    assert_eq!(actions.len(), 3, "{actions:?}");
    let Action::CommitInfo(c) = &actions[0] else {
        panic!("the first line is not a commitInfo: {actions:?}");
    };
    assert_eq!(
        (
            c.timestamp,
            c.operation.as_str(),
            c.read_version,
            c.is_blind_append
        ),
        (T0, "CREATE TABLE", None, false)
    );
    assert_eq!(
        actions[1],
        Action::Protocol(Protocol {
            min_reader_version: 1,
            min_writer_version: 2,
        })
    );
    let Action::Metadata(m) = &actions[2] else {
        panic!("the third line is not a metaData: {actions:?}");
    };
    assert!(!m.id.is_empty());
    assert_eq!(m.schema, trips_schema());
    assert_eq!(m.partition_columns, ["dt"]);
    assert_eq!(m.configuration, configuration);
    assert_eq!(m.created_time, Some(T0));

    let snapshot = setup.table.snapshot().unwrap();
    assert_eq!((snapshot.version(), snapshot.timestamp()), (0, T0));
    assert_eq!(snapshot.files().count(), 0);
    assert_eq!(snapshot.checkpoint_interval(), 5);
    assert_eq!(setup.table.latest_version().unwrap(), 0);

    // Once only.
    let again = Table::create(
        setup.store.clone(),
        setup.clock.clone(),
        trips_schema(),
        &[],
        BTreeMap::new(),
    );
    assert!(matches!(again, Err(Error::TableExists)), "{again:?}");
}

#[test]
fn a_table_needs_a_schema_it_can_have() {
    let long = |name: &str| Field::new(name, Kind::Long);
    let text = |name: &str| Field::new(name, Kind::String);
    for (fields, partitions) in [
        (vec![long("a"), long("a")], vec![]),
        (vec![long("")], vec![]),
        (vec![long("a")], vec!["b"]),
        (vec![long("a")], vec!["a"]),
        (vec![text("a")], vec!["a", "a"]),
    ] {
        let setup = Setup::empty();
        let made = Table::create(
            setup.store.clone(),
            setup.clock.clone(),
            Schema::new(fields.clone()),
            &partitions,
            BTreeMap::new(),
        );
        assert!(
            matches!(made, Err(Error::BadSchema(_))),
            "{fields:?} by {partitions:?}: {made:?}"
        );
        assert!(setup.store.paths().is_empty(), "nothing is written");
    }
}

#[test]
fn an_empty_store_is_not_a_table() {
    let setup = Setup::empty();
    assert!(matches!(setup.table.snapshot(), Err(Error::NotATable)));
    assert!(matches!(
        setup.table.latest_version(),
        Err(Error::NotATable)
    ));
    assert!(matches!(setup.table.version_at(T0), Err(Error::NotATable)));
    assert!(matches!(Snapshot::replay([]), Err(Error::NotATable)));
}

/// The lesson's small table, by hand: created, appended to, and the day
/// of 8 December overwritten.
fn small_table() -> Setup {
    let setup = Setup::trips();
    setup.put_commit(
        1,
        &[
            info(T0 + MINUTE, "STREAMING UPDATE"),
            add("dt=2026-12-07/a07.jsonl", DAY_07, 100),
            add("dt=2026-12-08/a08.jsonl", DAY_08, 200),
            add("dt=2026-12-08/b08.jsonl", DAY_08, 300),
        ],
    );
    setup.put_commit(
        2,
        &[
            info(T0 + 2 * MINUTE, "WRITE"),
            remove("dt=2026-12-08/a08.jsonl", T0 + 2 * MINUTE),
            remove("dt=2026-12-08/b08.jsonl", T0 + 2 * MINUTE),
            add("dt=2026-12-08/c08.jsonl", DAY_08, 400),
        ],
    );
    setup
}

fn live(snapshot: &Snapshot) -> Vec<&str> {
    snapshot.files().map(|f| f.path.as_str()).collect()
}

fn tombstones(snapshot: &Snapshot) -> Vec<&str> {
    snapshot.tombstones().map(|t| t.path.as_str()).collect()
}

#[test]
fn the_newest_action_of_each_path_wins() {
    let setup = small_table();
    let v2 = setup.table.snapshot().unwrap();
    assert_eq!(v2.version(), 2);
    assert_eq!(v2.timestamp(), T0 + 2 * MINUTE);
    assert_eq!(
        live(&v2),
        ["dt=2026-12-07/a07.jsonl", "dt=2026-12-08/c08.jsonl"]
    );
    assert_eq!(
        tombstones(&v2),
        ["dt=2026-12-08/a08.jsonl", "dt=2026-12-08/b08.jsonl"]
    );
    assert_eq!(
        v2.tombstone("dt=2026-12-08/a08.jsonl")
            .unwrap()
            .deletion_timestamp,
        Some(T0 + 2 * MINUTE)
    );
    assert_eq!(v2.file("dt=2026-12-08/c08.jsonl").unwrap().size, 400);

    let v1 = setup.table.snapshot_at(1).unwrap();
    assert_eq!(
        live(&v1),
        [
            "dt=2026-12-07/a07.jsonl",
            "dt=2026-12-08/a08.jsonl",
            "dt=2026-12-08/b08.jsonl"
        ]
    );
    assert!(tombstones(&v1).is_empty());
    assert_eq!(setup.table.snapshot_at(0).unwrap().files().count(), 0);

    // An add takes a tombstone away; a later metaData and txn win.
    let mut new_schema = trips_schema();
    new_schema.fields.push(Field::new("operator", Kind::String));
    let mut metadata = v2.metadata().clone();
    metadata.schema = new_schema.clone();
    setup.put_commit(
        3,
        &[
            info(T0 + 3 * MINUTE, "RESTORE"),
            add("dt=2026-12-08/a08.jsonl", DAY_08, 201),
            Action::Txn(Txn {
                app_id: "s".to_owned(),
                version: 4,
                last_updated: None,
            }),
            Action::Metadata(metadata),
            Action::Txn(Txn {
                app_id: "s".to_owned(),
                version: 5,
                last_updated: None,
            }),
            remove("dt=2026-12-07/a07.jsonl", T0 + 3 * MINUTE),
        ],
    );
    let v3 = setup.table.snapshot().unwrap();
    assert_eq!(
        live(&v3),
        ["dt=2026-12-08/a08.jsonl", "dt=2026-12-08/c08.jsonl"]
    );
    assert_eq!(v3.file("dt=2026-12-08/a08.jsonl").unwrap().size, 201);
    assert_eq!(
        tombstones(&v3),
        ["dt=2026-12-07/a07.jsonl", "dt=2026-12-08/b08.jsonl"]
    );
    assert_eq!(v3.schema(), &new_schema);
    assert_eq!(v3.txn_version("s"), Some(5));
    assert_eq!(v3.txn_version("other"), None);
    assert_eq!(v3.txns().count(), 1);
    // Within a commit, the order of the lines decides.
    setup.put_commit(
        4,
        &[
            info(T0 + 4 * MINUTE, "WRITE"),
            add("x.jsonl", DAY_09, 1),
            remove("x.jsonl", T0 + 4 * MINUTE),
            remove("y.jsonl", T0 + 4 * MINUTE),
            add("y.jsonl", DAY_09, 2),
        ],
    );
    let v4 = setup.table.snapshot().unwrap();
    assert!(v4.file("x.jsonl").is_none() && v4.tombstone("x.jsonl").is_some());
    assert!(v4.file("y.jsonl").is_some() && v4.tombstone("y.jsonl").is_none());
}

#[test]
fn snapshots_equal_a_replay_of_their_commits() {
    let setup = small_table();
    let mut commits: Vec<(u64, Vec<Action>)> = (0..=2).map(|v| (v, setup.commit(v))).collect();
    let mut rng = Rng::new(3);
    let mut paths: Vec<String> = Vec::new();
    for version in 3..30u64 {
        let mut actions = vec![info(T0 + version as i64 * MINUTE, "WRITE")];
        for _ in 0..1 + rng.below(4) {
            if !paths.is_empty() && rng.below(3) == 0 {
                let path = paths[rng.below(paths.len() as u64) as usize].clone();
                actions.push(remove(&path, T0));
            } else {
                let path = format!("dt=2026-12-09/f{}.jsonl", rng.below(40));
                actions.push(add(&path, DAY_09, rng.below(1000) as i64));
                paths.push(path);
            }
        }
        setup.put_commit(version, &actions);
        commits.push((version, actions));
    }
    for version in 0..30u64 {
        let expected = Snapshot::replay(commits[..=version as usize].iter().cloned()).unwrap();
        assert_eq!(
            setup.table.snapshot_at(version).unwrap(),
            expected,
            "{version}"
        );
    }
    // One commit at a time, too.
    let mut stepped = Snapshot::replay([commits[0].clone()]).unwrap();
    for (version, actions) in &commits[1..] {
        stepped.apply(*version, actions).unwrap();
    }
    assert_eq!(stepped, setup.table.snapshot().unwrap());
    // A version that is not the next one is refused, and changes nothing.
    let before = stepped.clone();
    let skipped = stepped.apply(31, &[info(T0, "WRITE")]);
    assert!(
        matches!(skipped, Err(Error::MissingCommit { version: 30 })),
        "{skipped:?}"
    );
    assert_eq!(stepped, before);
    let wrong = setup.table.snapshot_at(30);
    assert!(
        matches!(
            wrong,
            Err(Error::VersionNotFound {
                version: 30,
                latest: 29
            })
        ),
        "{wrong:?}"
    );
}

#[test]
fn a_log_with_a_hole_or_a_bad_commit_is_an_error() {
    let setup = small_table();
    for v in 3..6 {
        setup.put_commit(v, &[info(T0 + v as i64 * MINUTE, "WRITE")]);
    }
    setup.store.remove(&commit_path(3));
    let found = setup.table.snapshot_at(5);
    assert!(
        matches!(found, Err(Error::MissingCommit { version: 3 })),
        "{found:?}"
    );
    assert!(setup.table.snapshot_at(2).is_ok(), "the versions before it");

    // A commit without a commitInfo.
    setup
        .store
        .put(
            &commit_path(3),
            b"{\"txn\":{\"appId\":\"a\",\"version\":1}}\n",
        )
        .unwrap();
    match setup.table.snapshot() {
        Err(Error::Malformed { path, line: 0, .. }) => assert_eq!(path, commit_path(3)),
        other => panic!("expected Malformed at line 0: {other:?}"),
    }
    // A line that is not an action.
    setup
        .store
        .put(
            &commit_path(3),
            b"{\"commitInfo\":{\"timestamp\":1,\"operation\":\"WRITE\"}}\n{\"add\":{}}\n",
        )
        .unwrap();
    match setup.table.snapshot() {
        Err(Error::Malformed { path, line: 2, .. }) => assert_eq!(path, commit_path(3)),
        other => panic!("expected Malformed at line 2: {other:?}"),
    }
    // A first commit without a metaData.
    let replayed = Snapshot::replay([(
        0,
        vec![
            info(T0, "CREATE TABLE"),
            Action::Protocol(Protocol {
                min_reader_version: 1,
                min_writer_version: 2,
            }),
        ],
    )]);
    match replayed {
        Err(Error::Malformed { path, line: 0, .. }) => assert_eq!(path, commit_path(0)),
        other => panic!("expected Malformed at line 0: {other:?}"),
    }
    // A log that does not start at 0.
    let replayed = Snapshot::replay([(1, setup.commit(1))]);
    assert!(
        matches!(replayed, Err(Error::MissingCommit { version: 0 })),
        "{replayed:?}"
    );
}

#[test]
fn a_protocol_this_crate_cannot_read_is_refused() {
    let setup = small_table();
    setup.put_commit(
        3,
        &[
            info(T0 + 3 * MINUTE, "ALTER TABLE"),
            Action::Protocol(Protocol {
                min_reader_version: 3,
                min_writer_version: 7,
            }),
        ],
    );
    let found = setup.table.snapshot();
    assert!(
        matches!(
            found,
            Err(Error::Unsupported {
                min_reader_version: 3,
                min_writer_version: 7
            })
        ),
        "{found:?}"
    );
    // The versions before it are still readable.
    assert_eq!(setup.table.snapshot_at(2).unwrap().version(), 2);
}

#[test]
fn a_timestamp_finds_the_newest_version_at_or_before_it() {
    let setup = small_table();
    // Version 0 at T0, 1 at T0 + 1 min, 2 at T0 + 2 min.
    assert_eq!(setup.table.version_at(T0).unwrap(), 0);
    assert_eq!(setup.table.version_at(T0 + MINUTE - 1).unwrap(), 0);
    assert_eq!(setup.table.version_at(T0 + MINUTE).unwrap(), 1);
    assert_eq!(setup.table.version_at(T0 + 90_000).unwrap(), 1);
    assert_eq!(setup.table.version_at(T0 + 2 * MINUTE).unwrap(), 2);
    assert_eq!(setup.table.version_at(T0 + 365 * common::DAY).unwrap(), 2);
    let early = setup.table.version_at(T0 - 1);
    assert!(
        matches!(
            early,
            Err(Error::BeforeHistory {
                timestamp,
                first: T0
            }) if timestamp == T0 - 1
        ),
        "{early:?}"
    );
    let as_of = setup.table.snapshot_as_of(T0 + 90_000).unwrap();
    assert_eq!(as_of, setup.table.snapshot_at(1).unwrap());
}

#[test]
fn time_travel_by_timestamp_is_a_binary_search() {
    let setup = Setup::trips();
    // 255 commits a minute apart, some seconds into each minute.
    for v in 1..256u64 {
        setup.put_commit(v, &[info(T0 + v as i64 * MINUTE + 7_000, "WRITE")]);
    }
    let mut rng = Rng::new(11);
    for _ in 0..40 {
        let wanted = rng.below(256);
        let at = T0 + wanted as i64 * MINUTE + 7_000 + rng.below(MINUTE as u64) as i64;
        setup.store.take_requests();
        assert_eq!(setup.table.version_at(at).unwrap(), wanted, "at {at}");
        let requests = setup.store.take_requests();
        assert_eq!(common::count(&requests, Op::List), 1, "{requests:?}");
        // The first commit, then log2(256) = 8 halvings.
        assert!(
            common::count(&requests, Op::Get) <= 9,
            "{} gets to find a version among 256",
            common::count(&requests, Op::Get)
        );
    }
}

#[test]
fn the_history_is_every_commit_newest_first() {
    let setup = small_table();
    let history = setup.table.history().unwrap();
    let seen: Vec<(u64, &str, i64)> = history
        .iter()
        .map(|(v, c)| (*v, c.operation.as_str(), c.timestamp))
        .collect();
    assert_eq!(
        seen,
        [
            (2, "WRITE", T0 + 2 * MINUTE),
            (1, "STREAMING UPDATE", T0 + MINUTE),
            (0, "CREATE TABLE", T0),
        ]
    );
    assert_eq!(&history[1].1, commit_info(&setup.commit(1)));
}

/// A data file of `rows` (without their `dt`), written by hand, and its
/// `add`.
fn data_file(setup: &Setup, path: &str, dt: &str, rows: &[Row]) -> Action {
    let stripped: Vec<Row> = rows
        .iter()
        .map(|r| {
            let mut r = r.clone();
            r.remove("dt");
            r
        })
        .collect();
    let bytes = encode_rows(&stripped);
    setup.store.put(path, &bytes).unwrap();
    let fields: Vec<Field> = trips_schema()
        .fields
        .into_iter()
        .filter(|f| f.name != "dt")
        .collect();
    Action::Add(AddFile {
        path: path.to_owned(),
        partition_values: [("dt".to_owned(), dt.to_owned())].into(),
        size: bytes.len() as i64,
        modification_time: T0,
        data_change: true,
        stats: Some(Stats::of(&stripped, &fields)),
    })
}

#[test]
fn a_reader_keeps_its_version_while_commits_go_on() {
    let setup = Setup::trips();
    let old_rows = vec![
        trip(1, "c17", "Gouda", 250, DAY_08),
        trip(2, "c41", "Delft", 180, DAY_08),
    ];
    let file = data_file(&setup, "dt=2026-12-08/old.jsonl", DAY_08, &old_rows);
    setup.put_commit(1, &[info(T0 + MINUTE, "WRITE"), file]);
    let reader = setup.table.snapshot().unwrap();

    // Meanwhile, another client overwrites the day.
    let new_rows = vec![trip(3, "c17", "Gouda", 260, DAY_08)];
    let file = data_file(&setup, "dt=2026-12-08/new.jsonl", DAY_08, &new_rows);
    setup.put_commit(
        2,
        &[
            info(T0 + 2 * MINUTE, "WRITE"),
            remove("dt=2026-12-08/old.jsonl", T0 + 2 * MINUTE),
            file,
        ],
    );
    assert_eq!(reader.version(), 1);
    assert_eq!(live(&reader), ["dt=2026-12-08/old.jsonl"]);
    assert_eq!(
        setup.table.read(&reader, &Predicate::True).unwrap(),
        old_rows,
        "the old version is read whole: a remove deleted nothing"
    );
    let newest = setup.table.snapshot().unwrap();
    assert_eq!(
        setup.table.read(&newest, &Predicate::True).unwrap(),
        new_rows
    );
}

#[test]
fn a_file_is_read_with_its_partition_values_put_back() {
    let setup = Setup::trips();
    setup
        .store
        .put(
            "dt=2026-12-08/f.jsonl",
            b"{\"card_id\":\"c17\",\"trip_id\":1}\n{\"trip_id\":2}\n",
        )
        .unwrap();
    let file = AddFile {
        path: "dt=2026-12-08/f.jsonl".to_owned(),
        partition_values: [("dt".to_owned(), DAY_08.to_owned())].into(),
        size: 0,
        modification_time: T0,
        data_change: true,
        stats: None,
    };
    assert_eq!(
        setup.table.read_file(&file).unwrap(),
        [
            row([
                ("card_id", Value::from("c17")),
                ("dt", Value::from(DAY_08)),
                ("trip_id", Value::Int(1))
            ]),
            row([("dt", Value::from(DAY_08)), ("trip_id", Value::Int(2))]),
        ]
    );
    setup
        .store
        .put(
            "dt=2026-12-08/f.jsonl",
            b"{\"trip_id\":1}\n{\"trip_id\":[2]}\n",
        )
        .unwrap();
    match setup.table.read_file(&file) {
        Err(Error::Malformed { path, line: 2, .. }) => assert_eq!(path, file.path),
        other => panic!("expected Malformed at line 2: {other:?}"),
    }
    setup.store.remove("dt=2026-12-08/f.jsonl");
    match setup.table.read_file(&file) {
        Err(Error::Io(e)) => assert_eq!(e.kind(), std::io::ErrorKind::NotFound),
        other => panic!("expected NotFound: {other:?}"),
    }
}

#[test]
fn a_predicate_matches_rows_as_sql_does() {
    let r = trip(9, "c41", "Gouda", 250, DAY_08);
    let mut with_null = r.clone();
    with_null.insert("fare_cents".to_owned(), Value::Null);
    let s = |c: &str, v: &str| (c.to_owned(), Value::from(v));
    let n = |c: &str, v: i64| (c.to_owned(), Value::Int(v));
    let cases: Vec<(Predicate, bool)> = vec![
        (Predicate::True, true),
        (Predicate::Eq(n("trip_id", 9).0, Value::Int(9)), true),
        (Predicate::Eq(s("card_id", "c41").0, s("", "c41").1), true),
        (Predicate::Eq(s("card_id", "c4").0, s("", "c4").1), false),
        (
            {
                let (c, v) = n("fare_cents", 250);
                Predicate::Lt(c, v)
            },
            false,
        ),
        (
            {
                let (c, v) = n("fare_cents", 250);
                Predicate::Le(c, v)
            },
            true,
        ),
        (
            {
                let (c, v) = n("fare_cents", 249);
                Predicate::Gt(c, v)
            },
            true,
        ),
        (
            {
                let (c, v) = n("fare_cents", 251);
                Predicate::Ge(c, v)
            },
            false,
        ),
        // Numbers as numbers, strings byte by byte.
        (
            {
                let (c, v) = n("trip_id", 10);
                Predicate::Lt(c, v)
            },
            true,
        ),
        (
            {
                let (c, v) = s("station", "Gouda ");
                Predicate::Lt(c, v)
            },
            true,
        ),
        (
            {
                let (c, v) = s("station", "gouda");
                Predicate::Lt(c, v)
            },
            true,
        ),
        // A number against a string, and a column the row lacks.
        (Predicate::Eq("trip_id".to_owned(), Value::from("9")), false),
        (
            Predicate::Lt("trip_id".to_owned(), Value::from("99")),
            false,
        ),
        (Predicate::Eq("nothing".to_owned(), Value::Null), false),
        (Predicate::Ge("nothing".to_owned(), Value::Int(0)), false),
        (Predicate::Eq("fare_cents".to_owned(), Value::Null), false),
        (
            Predicate::In(
                "card_id".to_owned(),
                vec![Value::from("c17"), Value::from("c41")],
            ),
            true,
        ),
        (Predicate::In("card_id".to_owned(), vec![]), false),
        (
            Predicate::And(vec![
                Predicate::Eq("dt".to_owned(), Value::from(DAY_08)),
                Predicate::Gt("fare_cents".to_owned(), Value::Int(200)),
            ]),
            true,
        ),
        (
            Predicate::And(vec![
                Predicate::Eq("dt".to_owned(), Value::from(DAY_08)),
                Predicate::Gt("fare_cents".to_owned(), Value::Int(300)),
            ]),
            false,
        ),
        (Predicate::And(vec![]), true),
    ];
    for (predicate, expected) in &cases {
        assert_eq!(predicate.matches(&r), *expected, "{predicate:?}");
    }
    // A null matches no comparison.
    for predicate in [
        Predicate::Eq("fare_cents".to_owned(), Value::Int(250)),
        Predicate::Lt("fare_cents".to_owned(), Value::Int(1_000)),
        Predicate::Ge("fare_cents".to_owned(), Value::Int(i64::MIN)),
        Predicate::In("fare_cents".to_owned(), vec![Value::Null, Value::Int(250)]),
    ] {
        assert!(!predicate.matches(&with_null), "{predicate:?}");
    }
}

fn stats(n: u64, column: &str, bounds: Option<(Value, Value)>, nulls: u64) -> Stats {
    let mut s = Stats {
        num_records: n,
        null_count: [(column.to_owned(), nulls)].into(),
        ..Stats::default()
    };
    if let Some((low, high)) = bounds {
        s.min_values.insert(column.to_owned(), low);
        s.max_values.insert(column.to_owned(), high);
    }
    s
}

#[test]
fn a_file_is_skipped_only_when_its_log_entry_rules_the_predicate_out() {
    let fare =
        |p: fn(String, Value) -> Predicate, v: i64| p("fare_cents".to_owned(), Value::Int(v));
    let day: BTreeMap<String, String> = [("dt".to_owned(), DAY_08.to_owned())].into();
    let none = BTreeMap::new();
    // The lesson's file f3: fares 200 to 260.
    let f3 = stats(
        10,
        "fare_cents",
        Some((Value::Int(200), Value::Int(260))),
        0,
    );
    for (predicate, may) in [
        (fare(Predicate::Eq, 250), true),
        (fare(Predicate::Eq, 260), true),
        (fare(Predicate::Eq, 261), false),
        (fare(Predicate::Eq, 199), false),
        (fare(Predicate::Lt, 200), false),
        (fare(Predicate::Lt, 201), true),
        (fare(Predicate::Le, 200), true),
        (fare(Predicate::Gt, 260), false),
        (fare(Predicate::Gt, 259), true),
        (fare(Predicate::Ge, 260), true),
        (fare(Predicate::Ge, 261), false),
        (
            Predicate::In(
                "fare_cents".to_owned(),
                vec![Value::Int(100), Value::Int(300)],
            ),
            false,
        ),
        (
            Predicate::In(
                "fare_cents".to_owned(),
                vec![Value::Int(100), Value::Int(230)],
            ),
            true,
        ),
        // A column without statistics, and a value of another type.
        (
            Predicate::Eq("station".to_owned(), Value::from("Gouda")),
            true,
        ),
        (
            Predicate::Eq("fare_cents".to_owned(), Value::from("250")),
            true,
        ),
        (Predicate::True, true),
    ] {
        assert_eq!(predicate.may_match(&none, Some(&f3)), may, "{predicate:?}");
        assert!(predicate.may_match(&none, None), "no stats: {predicate:?}");
    }
    // The lesson's f7: every value null. And a file of no rows.
    let f7 = stats(500, "fare_cents", None, 500);
    assert!(!fare(Predicate::Eq, 250).may_match(&none, Some(&f7)));
    assert!(!fare(Predicate::Gt, i64::MIN).may_match(&none, Some(&f7)));
    let f4 = stats(
        500,
        "fare_cents",
        Some((Value::Int(90), Value::Int(610))),
        3,
    );
    assert!(fare(Predicate::Eq, 250).may_match(&none, Some(&f4)));
    assert!(!fare(Predicate::Gt, 610).may_match(&none, Some(&f4)));
    let empty = stats(0, "fare_cents", None, 0);
    assert!(!fare(Predicate::Eq, 250).may_match(&none, Some(&empty)));
    // A partition value decides alone, as a string.
    let on = |p: fn(String, Value) -> Predicate, v: &str| p("dt".to_owned(), Value::from(v));
    assert!(on(Predicate::Eq, DAY_08).may_match(&day, None));
    assert!(!on(Predicate::Eq, DAY_07).may_match(&day, Some(&f3)));
    assert!(on(Predicate::Gt, DAY_07).may_match(&day, None));
    assert!(!on(Predicate::Lt, DAY_08).may_match(&day, None));
    assert!(!Predicate::Eq("dt".to_owned(), Value::Int(8)).may_match(&day, None));
    assert!(
        !Predicate::And(vec![on(Predicate::Eq, DAY_08), fare(Predicate::Gt, 260)])
            .may_match(&day, Some(&f3))
    );
    assert!(
        Predicate::And(vec![on(Predicate::Eq, DAY_08), fare(Predicate::Gt, 259)])
            .may_match(&day, Some(&f3))
    );
}

#[test]
fn skipping_never_drops_a_file_that_holds_a_match() {
    let setup = Setup::trips();
    let mut rng = Rng::new(5);
    let days = [DAY_07, DAY_08, DAY_09];
    let mut actions = vec![info(T0 + MINUTE, "WRITE")];
    let mut contents: Vec<Vec<Row>> = Vec::new();
    for f in 0..24 {
        let dt = days[f % 3];
        // Trips in a narrow range of ids per file, as a stream writes them.
        let first = f as i64 * 50;
        let mut rows = common::trips(first, 1 + rng.below(30) as i64, dt, &mut rng);
        if f % 7 == 3 {
            for r in &mut rows {
                r.insert("station".to_owned(), Value::Null);
            }
        }
        actions.push(data_file(
            &setup,
            &format!("dt={dt}/f{f:02}.jsonl"),
            dt,
            &rows,
        ));
        contents.push(rows);
    }
    setup.put_commit(1, &actions);
    let snapshot = setup.table.snapshot().unwrap();
    let all: Vec<Row> = contents.iter().flatten().cloned().collect();
    let mut skipped_some = 0;
    for _ in 0..300 {
        let predicate = random_predicate(&mut rng);
        let kept = snapshot.scan(&predicate);
        for (f, rows) in contents.iter().enumerate() {
            let dt = days[f % 3];
            let path = format!("dt={dt}/f{f:02}.jsonl");
            if rows.iter().any(|r| predicate.matches(r)) {
                assert!(
                    kept.iter().any(|k| k.path == path),
                    "{predicate:?} skipped {path}, which holds a match"
                );
            }
        }
        if kept.len() < 24 {
            skipped_some += 1;
        }
        let mut expected: Vec<Row> = all
            .iter()
            .filter(|r| predicate.matches(r))
            .cloned()
            .collect();
        expected.sort();
        setup.store.take_requests();
        let mut read = setup.table.read(&snapshot, &predicate).unwrap();
        read.sort();
        assert_eq!(read, expected, "{predicate:?}");
        let opened = common::count(&setup.store.take_requests(), Op::Get);
        assert_eq!(
            opened,
            kept.len(),
            "{predicate:?}: only the files kept are opened"
        );
    }
    assert!(
        skipped_some > 150,
        "only {skipped_some} of 300 predicates skipped a file"
    );
}

fn random_predicate(rng: &mut Rng) -> Predicate {
    let one = |rng: &mut Rng| {
        let (column, value) = match rng.below(4) {
            0 => ("trip_id", Value::Int(rng.below(1_250) as i64 - 10)),
            1 => ("fare_cents", Value::Int(80 + rng.below(830) as i64)),
            2 => (
                "station",
                Value::from(
                    ["Delft", "Gouda", "Amersfoort", "Utrecht Centraal", "Zwolle"]
                        [rng.below(5) as usize],
                ),
            ),
            _ => (
                "dt",
                Value::from([DAY_07, DAY_08, DAY_09][rng.below(3) as usize]),
            ),
        };
        let column = column.to_owned();
        match rng.below(6) {
            0 => Predicate::Eq(column, value),
            1 => Predicate::Lt(column, value),
            2 => Predicate::Le(column, value),
            3 => Predicate::Gt(column, value),
            4 => Predicate::Ge(column, value),
            _ => Predicate::In(column, vec![value, Value::Int(5)]),
        }
    };
    if rng.below(3) == 0 {
        Predicate::And(vec![one(rng), one(rng)])
    } else {
        one(rng)
    }
}

#[test]
fn a_snapshot_says_its_checkpoint_interval() {
    for (setting, interval) in [(None, 10), (Some("3"), 3), (Some("0"), 10), (Some("x"), 10)] {
        let setup = match setting {
            Some(v) => Setup::trips_with(&[("delta.checkpointInterval", v)]),
            None => Setup::trips(),
        };
        assert_eq!(
            setup.table.snapshot().unwrap().checkpoint_interval(),
            interval,
            "{setting:?}"
        );
    }
    // And a metaData by hand, to be sure the default is Delta's.
    let metadata = Metadata {
        id: "x".to_owned(),
        schema: Schema::default(),
        partition_columns: vec![],
        configuration: BTreeMap::new(),
        created_time: None,
    };
    let snapshot = Snapshot::replay([(
        0,
        vec![
            info(T0, "CREATE TABLE"),
            Action::Protocol(Protocol {
                min_reader_version: 1,
                min_writer_version: 2,
            }),
            Action::Metadata(metadata),
        ],
    )])
    .unwrap();
    assert_eq!(
        snapshot.checkpoint_interval(),
        table_log::DEFAULT_CHECKPOINT_INTERVAL
    );
    assert_eq!(table_log::DEFAULT_CHECKPOINT_INTERVAL, 10);
}
