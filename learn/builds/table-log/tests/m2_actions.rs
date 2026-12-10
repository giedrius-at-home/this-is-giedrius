//! Milestone 2: actions, commits and the names of the log.
//!
//! Run with `cargo test --test m2_actions`.
//!
//! A commit is compared with the bytes it must be, field by field in
//! Delta's order, then read back. Then every way a line can be wrong is
//! tried, each at a known line, and the bytes of a commit are cut and
//! flipped everywhere: a malformed log is an error that names the line,
//! never a panic.

mod common;

use std::collections::BTreeMap;

use common::{trip, trips_schema};
use table_log::{
    Action, AddFile, CommitInfo, Error, Field, Kind, LogFile, Metadata, Protocol, RemoveFile,
    Schema, Stats, Txn, Value, checkpoint_path, commit_path, encode_commit, parse_commit,
    parse_log_path,
};

const PATH: &str = "_delta_log/00000000000000000001.json";

#[test]
fn versions_are_named_in_twenty_digits() {
    assert_eq!(commit_path(0), "_delta_log/00000000000000000000.json");
    assert_eq!(commit_path(1234), "_delta_log/00000000000000001234.json");
    assert_eq!(
        commit_path(u64::MAX),
        "_delta_log/18446744073709551615.json"
    );
    assert_eq!(
        checkpoint_path(10),
        "_delta_log/00000000000000000010.checkpoint.json"
    );
    assert_eq!(
        parse_log_path("_delta_log/00000000000000001234.json"),
        Some(LogFile::Commit(1234))
    );
    assert_eq!(
        parse_log_path("_delta_log/00000000000000000010.checkpoint.json"),
        Some(LogFile::Checkpoint(10))
    );
    assert_eq!(
        parse_log_path("_delta_log/18446744073709551615.json"),
        Some(LogFile::Commit(u64::MAX))
    );
    for not_one in [
        "_delta_log/_last_checkpoint",
        "_delta_log/0000000000000001234.json",
        "_delta_log/000000000000000001234.json",
        "_delta_log/0000000000000000123a.json",
        "_delta_log/-0000000000000000123.json",
        "_delta_log/00000000000000001234.crc",
        "_delta_log/00000000000000001234.json.tmp",
        "_delta_log/00000000000000000010.checkpoint.parquet",
        "_delta_log/99999999999999999999.json",
        "other/00000000000000001234.json",
        "00000000000000001234.json",
        "_delta_log/",
    ] {
        assert_eq!(parse_log_path(not_one), None, "{not_one}");
    }
    // The order of the names is the order of the versions.
    let mut names: Vec<String> = [999, 1000, 7, 10_000, 0].map(commit_path).to_vec();
    names.sort();
    assert_eq!(names, [0, 7, 999, 1000, 10_000].map(commit_path));
}

/// The statistics of the lesson's file `b08`: two trips, without `dt`.
fn b08_stats() -> Stats {
    let rows = [
        trip(9, "c41", "Gouda", 250, "2026-12-08"),
        trip(10, "c17", "Amersfoort", 180, "2026-12-08"),
    ];
    let fields: Vec<Field> = trips_schema()
        .fields
        .into_iter()
        .filter(|f| f.name != "dt")
        .collect();
    Stats::of(&rows, &fields)
}

fn stream_commit() -> Vec<Action> {
    vec![
        Action::CommitInfo(CommitInfo {
            timestamp: 1_796_760_060_000,
            operation: "STREAMING UPDATE".to_owned(),
            read_version: Some(0),
            is_blind_append: true,
        }),
        Action::Txn(Txn {
            app_id: "checkins-stream".to_owned(),
            version: 0,
            last_updated: Some(1_796_760_060_000),
        }),
        Action::Add(AddFile {
            path: "dt=2026-12-08/part-00001-b08.jsonl".to_owned(),
            partition_values: [("dt".to_owned(), "2026-12-08".to_owned())].into(),
            size: 1286,
            modification_time: 1_796_760_060_000,
            data_change: true,
            stats: Some(b08_stats()),
        }),
    ]
}

#[test]
fn the_streams_commit_is_written_as_delta_writes_it() {
    let expected = concat!(
        r#"{"commitInfo":{"timestamp":1796760060000,"operation":"STREAMING UPDATE","readVersion":0,"isBlindAppend":true}}"#,
        "\n",
        r#"{"txn":{"appId":"checkins-stream","version":0,"lastUpdated":1796760060000}}"#,
        "\n",
        r#"{"add":{"path":"dt=2026-12-08/part-00001-b08.jsonl","partitionValues":{"dt":"2026-12-08"},"size":1286,"modificationTime":1796760060000,"dataChange":true,"stats":"{\"numRecords\":2,\"minValues\":{\"card_id\":\"c17\",\"fare_cents\":180,\"station\":\"Amersfoort\",\"trip_id\":9},\"maxValues\":{\"card_id\":\"c41\",\"fare_cents\":250,\"station\":\"Gouda\",\"trip_id\":10},\"nullCount\":{\"card_id\":0,\"fare_cents\":0,\"station\":0,\"trip_id\":0}}"}}"#,
        "\n",
    );
    let bytes = encode_commit(&stream_commit());
    assert_eq!(String::from_utf8(bytes.clone()).unwrap(), expected);
    assert_eq!(parse_commit(PATH, &bytes).unwrap(), stream_commit());
}

fn table_metadata() -> Metadata {
    Metadata {
        id: "5b3e1c2a-0f6d-4c1e-9a77-trips".to_owned(),
        schema: Schema::new(vec![
            Field::new("trip_id", Kind::Long),
            Field::new("dt", Kind::String),
        ]),
        partition_columns: vec!["dt".to_owned()],
        configuration: [
            ("delta.checkpointInterval".to_owned(), "10".to_owned()),
            ("delta.appendOnly".to_owned(), "false".to_owned()),
        ]
        .into(),
        created_time: Some(1_796_760_000_000),
    }
}

#[test]
fn a_new_tables_commit_is_written_as_delta_writes_it() {
    let actions = vec![
        Action::CommitInfo(CommitInfo {
            timestamp: 1_796_760_000_000,
            operation: "CREATE TABLE".to_owned(),
            read_version: None,
            is_blind_append: false,
        }),
        Action::Protocol(Protocol {
            min_reader_version: 1,
            min_writer_version: 2,
        }),
        Action::Metadata(table_metadata()),
    ];
    let expected = concat!(
        r#"{"commitInfo":{"timestamp":1796760000000,"operation":"CREATE TABLE","isBlindAppend":false}}"#,
        "\n",
        r#"{"protocol":{"minReaderVersion":1,"minWriterVersion":2}}"#,
        "\n",
        r#"{"metaData":{"id":"5b3e1c2a-0f6d-4c1e-9a77-trips","format":{"provider":"json","options":{}},"schemaString":"{\"type\":\"struct\",\"fields\":[{\"name\":\"trip_id\",\"type\":\"long\",\"nullable\":true,\"metadata\":{}},{\"name\":\"dt\",\"type\":\"string\",\"nullable\":true,\"metadata\":{}}]}","partitionColumns":["dt"],"configuration":{"delta.appendOnly":"false","delta.checkpointInterval":"10"},"createdTime":1796760000000}}"#,
        "\n",
    );
    let bytes = encode_commit(&actions);
    assert_eq!(String::from_utf8(bytes.clone()).unwrap(), expected);
    assert_eq!(parse_commit(PATH, &bytes).unwrap(), actions);
}

#[test]
fn an_overwrite_is_written_with_its_removes() {
    let actions = vec![
        Action::CommitInfo(CommitInfo {
            timestamp: 1_796_760_120_000,
            operation: "WRITE".to_owned(),
            read_version: Some(1),
            is_blind_append: false,
        }),
        Action::Remove(RemoveFile {
            path: "dt=2026-12-08/part-00000-a08.jsonl".to_owned(),
            deletion_timestamp: Some(1_796_760_120_000),
            data_change: true,
        }),
        Action::Remove(RemoveFile {
            path: "dt=2026-12-08/part-00001-b08.jsonl".to_owned(),
            deletion_timestamp: None,
            data_change: false,
        }),
        Action::Add(AddFile {
            path: "part-0.jsonl".to_owned(),
            partition_values: BTreeMap::new(),
            size: 0,
            modification_time: -1,
            data_change: false,
            stats: None,
        }),
    ];
    let expected = concat!(
        r#"{"commitInfo":{"timestamp":1796760120000,"operation":"WRITE","readVersion":1,"isBlindAppend":false}}"#,
        "\n",
        r#"{"remove":{"path":"dt=2026-12-08/part-00000-a08.jsonl","deletionTimestamp":1796760120000,"dataChange":true}}"#,
        "\n",
        r#"{"remove":{"path":"dt=2026-12-08/part-00001-b08.jsonl","dataChange":false}}"#,
        "\n",
        r#"{"add":{"path":"part-0.jsonl","partitionValues":{},"size":0,"modificationTime":-1,"dataChange":false}}"#,
        "\n",
    );
    let bytes = encode_commit(&actions);
    assert_eq!(String::from_utf8(bytes.clone()).unwrap(), expected);
    assert_eq!(parse_commit(PATH, &bytes).unwrap(), actions);
}

#[test]
fn every_action_reads_back_as_it_was_written() {
    let mut metadata = table_metadata();
    metadata.created_time = None;
    metadata.configuration.clear();
    metadata.partition_columns.clear();
    let actions = vec![
        Action::CommitInfo(CommitInfo {
            timestamp: -5,
            operation: "an \"operation\" with\nodd characters: é".to_owned(),
            read_version: Some(u64::MAX >> 1),
            is_blind_append: false,
        }),
        Action::Protocol(Protocol {
            min_reader_version: 3,
            min_writer_version: 7,
        }),
        Action::Metadata(metadata),
        Action::Txn(Txn {
            app_id: "a".to_owned(),
            version: -1,
            last_updated: None,
        }),
        Action::Add(AddFile {
            path: "dt=x\"y/part-\u{1}.jsonl".to_owned(),
            partition_values: [("dt".to_owned(), "x\"y".to_owned())].into(),
            size: i64::MAX,
            modification_time: 0,
            data_change: true,
            stats: Some(Stats {
                num_records: 3,
                min_values: [("s".to_owned(), Value::from("\"quoted\"\\"))].into(),
                max_values: [("s".to_owned(), Value::from("€"))].into(),
                null_count: [("s".to_owned(), 1), ("n".to_owned(), 3)].into(),
            }),
        }),
        Action::Remove(RemoveFile {
            path: "p".to_owned(),
            deletion_timestamp: Some(i64::MIN),
            data_change: true,
        }),
    ];
    let bytes = encode_commit(&actions);
    assert_eq!(
        bytes.iter().filter(|&&b| b == b'\n').count(),
        actions.len(),
        "one line an action: a newline inside a string is escaped"
    );
    assert_eq!(parse_commit(PATH, &bytes).unwrap(), actions);
}

#[test]
fn the_statistics_are_counted_per_column() {
    assert_eq!(
        b08_stats().to_json_string(),
        r#"{"numRecords":2,"minValues":{"card_id":"c17","fare_cents":180,"station":"Amersfoort","trip_id":9},"maxValues":{"card_id":"c41","fare_cents":250,"station":"Gouda","trip_id":10},"nullCount":{"card_id":0,"fare_cents":0,"station":0,"trip_id":0}}"#
    );
    // Nulls, a missing cell, a column of nothing but nulls, and numbers
    // compared as numbers, not as text.
    let mut rows = vec![
        trip(100, "c9", "Delft", 9, "d"),
        trip(-3, "c10", "Delft", 10, "d"),
        trip(20, "c1", "Delft", 1000, "d"),
    ];
    rows[1].insert("station".to_owned(), Value::Null);
    rows[2].remove("card_id");
    for row in &mut rows {
        row.insert("note".to_owned(), Value::Null);
    }
    let fields = vec![
        Field::new("trip_id", Kind::Long),
        Field::new("card_id", Kind::String),
        Field::new("station", Kind::String),
        Field::new("fare_cents", Kind::Long),
        Field::new("note", Kind::String),
    ];
    let stats = Stats::of(&rows, &fields);
    assert_eq!(
        stats.to_json_string(),
        r#"{"numRecords":3,"minValues":{"card_id":"c10","fare_cents":9,"station":"Delft","trip_id":-3},"maxValues":{"card_id":"c9","fare_cents":1000,"station":"Delft","trip_id":100},"nullCount":{"card_id":1,"fare_cents":0,"note":3,"station":1,"trip_id":0}}"#
    );
    assert_eq!(Stats::parse(&stats.to_json_string()).unwrap(), stats);
    // No rows: a count of zero and no bounds.
    assert_eq!(
        Stats::of(&[], &fields[..1]).to_json_string(),
        r#"{"numRecords":0,"minValues":{},"maxValues":{},"nullCount":{"trip_id":0}}"#
    );
    // Only numRecords is required.
    assert_eq!(
        Stats::parse(r#"{"numRecords":4}"#).unwrap(),
        Stats {
            num_records: 4,
            ..Stats::default()
        }
    );
    for bad in [
        "{}",
        r#"{"numRecords":-1}"#,
        r#"{"numRecords":"4"}"#,
        r#"{"numRecords":4,"minValues":[]}"#,
        r#"{"numRecords":4,"minValues":{"a":true}}"#,
        r#"{"numRecords":4,"maxValues":{"a":null}}"#,
        r#"{"numRecords":4,"nullCount":{"a":-1}}"#,
        r#"{"numRecords":4,"nullCount":{"a":"1"}}"#,
        "not json",
    ] {
        assert!(Stats::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_schema_is_written_and_read_as_delta_writes_it() {
    let schema = trips_schema();
    let text = schema.to_schema_string();
    assert_eq!(
        text,
        r#"{"type":"struct","fields":[{"name":"trip_id","type":"long","nullable":true,"metadata":{}},{"name":"card_id","type":"string","nullable":true,"metadata":{}},{"name":"station","type":"string","nullable":true,"metadata":{}},{"name":"fare_cents","type":"long","nullable":true,"metadata":{}},{"name":"dt","type":"string","nullable":true,"metadata":{}}]}"#
    );
    assert_eq!(Schema::parse(&text).unwrap(), schema);
    // nullable and metadata are not read.
    assert_eq!(
        Schema::parse(r#"{"type":"struct","fields":[{"name":"a","type":"long"}]}"#).unwrap(),
        Schema::new(vec![Field::new("a", Kind::Long)])
    );
    for bad in [
        r#"{"type":"struct","fields":[{"name":"a","type":"double","nullable":true,"metadata":{}}]}"#,
        r#"{"type":"array","fields":[]}"#,
        r#"{"type":"struct"}"#,
        r#"{"type":"struct","fields":[{"type":"long"}]}"#,
        r#"{"type":"struct","fields":[{"name":"a"}]}"#,
        "[]",
    ] {
        assert!(Schema::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn what_the_reader_does_not_know_it_ignores() {
    let text = concat!(
        r#"{"commitInfo":{"timestamp":1,"operation":"WRITE","engineInfo":"Apache-Spark/4.0.0 Delta-Lake/4.4.1","operationMetrics":{"numFiles":"1"}}}"#,
        "\n",
        r#"{"cdc":{"path":"_change_data/a.parquet","partitionValues":{},"size":1,"dataChange":false}}"#,
        "\n",
        r#"{"domainMetadata":{"domain":"x","configuration":"{}","removed":false}}"#,
        "\n",
        r#"{"add":{"path":"a","partitionValues":{},"size":1,"modificationTime":2,"dataChange":true,"tags":{"INSERTION_TIME":"3"},"baseRowId":4}}"#,
    );
    let actions = parse_commit(PATH, text.as_bytes()).expect("a commit without a final newline");
    assert_eq!(
        actions,
        vec![
            Action::CommitInfo(CommitInfo {
                timestamp: 1,
                operation: "WRITE".to_owned(),
                read_version: None,
                is_blind_append: false,
            }),
            Action::Add(AddFile {
                path: "a".to_owned(),
                partition_values: BTreeMap::new(),
                size: 1,
                modification_time: 2,
                data_change: true,
                stats: None,
            }),
        ]
    );
}

#[test]
fn a_bad_line_is_malformed_at_its_number() {
    let good_first = r#"{"commitInfo":{"timestamp":1,"operation":"WRITE","isBlindAppend":true}}"#;
    let good_last = r#"{"remove":{"path":"z","dataChange":true}}"#;
    for bad in [
        "not json",
        "[1,2]",
        "{}",
        "\"add\"",
        r#"{"add":{"path":"a","partitionValues":{},"size":1,"modificationTime":2,"dataChange":true},"remove":{"path":"a","dataChange":true}}"#,
        r#"{"add":"a"}"#,
        r#"{"add":{"path":"a","partitionValues":{},"modificationTime":2,"dataChange":true}}"#,
        r#"{"add":{"path":"a","partitionValues":{},"size":"1","modificationTime":2,"dataChange":true}}"#,
        r#"{"add":{"path":"a","partitionValues":{},"size":1,"modificationTime":2,"dataChange":1}}"#,
        r#"{"add":{"path":"a","size":1,"modificationTime":2,"dataChange":true}}"#,
        r#"{"add":{"path":"a","partitionValues":{"dt":null},"size":1,"modificationTime":2,"dataChange":true}}"#,
        r#"{"add":{"path":"a","partitionValues":[],"size":1,"modificationTime":2,"dataChange":true}}"#,
        r#"{"add":{"path":1,"partitionValues":{},"size":1,"modificationTime":2,"dataChange":true}}"#,
        r#"{"add":{"path":"a","partitionValues":{},"size":1,"modificationTime":2,"dataChange":true,"stats":"{\"numRecords\":-1}"}}"#,
        r#"{"add":{"path":"a","partitionValues":{},"size":1,"modificationTime":2,"dataChange":true,"stats":{"numRecords":1}}}"#,
        r#"{"remove":{"path":"a"}}"#,
        r#"{"remove":{"path":"a","deletionTimestamp":"now","dataChange":true}}"#,
        r#"{"txn":{"appId":"a"}}"#,
        r#"{"txn":{"version":1}}"#,
        r#"{"protocol":{"minReaderVersion":1}}"#,
        r#"{"commitInfo":{"operation":"WRITE"}}"#,
        r#"{"commitInfo":{"timestamp":1.5,"operation":"WRITE"}}"#,
        r#"{"commitInfo":{"timestamp":1,"operation":"WRITE","readVersion":-1}}"#,
        r#"{"commitInfo":{"timestamp":1,"operation":"WRITE","isBlindAppend":"yes"}}"#,
        r#"{"metaData":{"id":"x","schemaString":"{\"type\":\"struct\",\"fields\":[{\"name\":\"a\",\"type\":\"double\"}]}","partitionColumns":[]}}"#,
        r#"{"metaData":{"id":"x","schemaString":"not a schema","partitionColumns":[]}}"#,
        r#"{"metaData":{"id":"x","schemaString":"{\"type\":\"struct\",\"fields\":[]}"}}"#,
        r#"{"metaData":{"id":"x","schemaString":"{\"type\":\"struct\",\"fields\":[]}","partitionColumns":[1]}}"#,
        r#"{"metaData":{"id":"x","schemaString":"{\"type\":\"struct\",\"fields\":[]}","partitionColumns":[],"configuration":{"a":1}}}"#,
        "",
        "  ",
        "{\"add\":{\"path\":\"a\u{0}\"}}",
    ] {
        let text = format!("{good_first}\n{bad}\n{good_last}\n");
        match parse_commit(PATH, text.as_bytes()) {
            Err(Error::Malformed { path, line, .. }) => {
                assert_eq!((path.as_str(), line), (PATH, 2), "{bad}");
            }
            other => panic!("{bad}: expected Malformed at line 2, got {other:?}"),
        }
    }
    // The first line, and a commit with nothing in it.
    for (text, line) in [
        ("nonsense\n", 1),
        ("", 1),
        ("\n", 1),
        ("\n\n", 1),
        ("{\"txn\":{\"appId\":\"a\",\"version\":1}}\n\n", 2),
    ] {
        match parse_commit(PATH, text.as_bytes()) {
            Err(Error::Malformed { line: found, .. }) => assert_eq!(found, line, "{text:?}"),
            other => panic!("{text:?}: expected Malformed, got {other:?}"),
        }
    }
    // Bytes that are not UTF-8.
    let mut text = format!("{good_first}\n").into_bytes();
    text.extend(b"{\"txn\":{\"appId\":\"\xff\",\"version\":1}}\n");
    assert!(matches!(
        parse_commit(PATH, &text),
        Err(Error::Malformed { line: 2, .. })
    ));
}

#[test]
fn no_cut_or_flipped_byte_makes_a_reader_panic() {
    let bytes = encode_commit(&stream_commit());
    // A commit cut anywhere is a commit of fewer lines, or malformed.
    for end in 0..=bytes.len() {
        match parse_commit(PATH, &bytes[..end]) {
            Ok(actions) => {
                assert!(
                    end > 0
                        && (end == bytes.len() || bytes[end] == b'\n' || bytes[end - 1] == b'\n'),
                    "a cut at byte {end} in the middle of a line parsed"
                );
                assert!(actions.len() <= 3);
            }
            Err(Error::Malformed { path, line, .. }) => {
                assert_eq!(path, PATH);
                assert!((1..=3).contains(&line), "line {line} at byte {end}");
            }
            Err(other) => panic!("a cut at byte {end}: {other:?}"),
        }
    }
    // Every byte flipped to every one of a few others.
    for at in 0..bytes.len() {
        for with in [b'"', b'{', b'}', b'\n', b'0', b'x', 0xff, b' '] {
            let mut flipped = bytes.clone();
            flipped[at] = with;
            match parse_commit(PATH, &flipped) {
                Ok(_) | Err(Error::Malformed { .. }) => {}
                Err(other) => panic!("byte {at} as {with}: {other:?}"),
            }
        }
    }
}
