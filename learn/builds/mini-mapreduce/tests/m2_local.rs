//! Milestone 2: the partitioner, the registry, and a whole job in one
//! process, in memory.
//!
//! Run with `cargo test --test m2_local`.
//!
//! `run_local` is the definition of what a job computes: every later
//! milestone is compared with it, record for record. So these tests fix
//! it exactly, including the order of the values of a key.

mod common;

use std::collections::BTreeMap;

use common::{keyed, ordered, registry, text, word_count};
use mini_mapreduce::jobs::{identity, standard, sum, words};
use mini_mapreduce::{
    Context, Job, JobError, Record, Registry, Split, TaskConf, TaskId, hash, partition, run_local,
};

fn context() -> Context {
    Context::new(&TaskConf {
        budget: 1 << 20,
        ..TaskConf::default()
    })
    .expect("a context with no side table")
}

fn mapped(function: mini_mapreduce::MapFn, value: &str) -> Vec<Record> {
    let mut out = Vec::new();
    function(&context(), &Record::new("7", value), &mut |r| out.push(r)).expect("the map succeeds");
    out
}

fn reduced(
    function: mini_mapreduce::ReduceFn,
    key: &str,
    values: &[&str],
) -> Result<Vec<Record>, String> {
    let mut out = Vec::new();
    let mut values = values.iter().map(|v| v.as_bytes().to_vec());
    function(&context(), key.as_bytes(), &mut values, &mut |r| {
        out.push(r)
    })?;
    Ok(out)
}

fn records(pairs: &[(&str, &str)]) -> Vec<Record> {
    pairs.iter().map(|(k, v)| Record::new(*k, *v)).collect()
}

// The partitioner.

#[test]
fn the_hash_is_fnv_1a_of_64_bits() {
    // The published test vectors of FNV-1a.
    assert_eq!(
        hash(b""),
        0xcbf2_9ce4_8422_2325,
        "the hash of nothing is the offset basis"
    );
    assert_eq!(hash(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(hash(b"foobar"), 0x8594_4171_f739_67e8);
}

#[test]
fn a_key_goes_to_its_hash_modulo_the_partitions() {
    assert_eq!(partition(b"", 7), 2, "0xcbf29ce484222325 % 7");
    assert_eq!(partition(b"a", 7), 5);
    assert_eq!(partition(b"foobar", 200), 168);
    assert_eq!(partition(b"the", 200), 124);
    for key in [&b""[..], b"a", b"the", b"Utrecht Centraal", &[0, 255, 7]] {
        assert_eq!(partition(key, 1), 0, "one partition holds every key");
        assert_eq!(
            partition(key, u32::MAX),
            (hash(key) % u64::from(u32::MAX)) as u32
        );
    }
}

#[test]
#[should_panic(expected = "at least one partition")]
fn no_partitions_is_a_panic() {
    partition(b"a", 0);
}

// The functions of word count.

#[test]
fn words_are_runs_of_letters_and_digits_in_lower_case() {
    assert_eq!(
        mapped(words, "The cat, the HAT."),
        records(&[("the", "1"), ("cat", "1"), ("the", "1"), ("hat", "1")])
    );
    assert_eq!(
        mapped(words, "check-in at 9:45 in Den Haag HS"),
        records(&[
            ("check", "1"),
            ("in", "1"),
            ("at", "1"),
            ("9", "1"),
            ("45", "1"),
            ("in", "1"),
            ("den", "1"),
            ("haag", "1"),
            ("hs", "1"),
        ])
    );
    // A multi-byte character ends a word, and is no word of its own.
    assert_eq!(
        mapped(words, "café Zuid"),
        records(&[("caf", "1"), ("zuid", "1")])
    );
    assert!(mapped(words, "").is_empty());
    assert!(mapped(words, " ,;-- ").is_empty());
}

#[test]
fn sum_adds_decimal_counts() {
    assert_eq!(
        reduced(sum, "the", &["1", "2", "39"]),
        Ok(records(&[("the", "42")]))
    );
    assert_eq!(reduced(sum, "x", &["0"]), Ok(records(&[("x", "0")])));
    assert_eq!(
        reduced(sum, "x", &[]),
        Ok(records(&[("x", "0")])),
        "no values add to 0"
    );
    let max = u64::MAX.to_string();
    assert_eq!(reduced(sum, "x", &[&max]), Ok(records(&[("x", &max)])));
}

#[test]
fn sum_refuses_what_is_not_a_count() {
    for bad in ["one", "-1", "1.5", "", " 2"] {
        let error = reduced(sum, "x", &["1", bad]).expect_err(bad);
        assert!(
            error.contains(&format!("{bad:?}")),
            "the error names the value {bad:?}: {error}"
        );
    }
    let max = u64::MAX.to_string();
    let error = reduced(sum, "x", &[&max, "1"]).expect_err("the sum is over u64::MAX");
    assert!(error.contains("overflow"), "{error}");
}

#[test]
fn identity_emits_every_value_with_its_key() {
    assert_eq!(
        reduced(identity, "k", &["b", "a", "b"]),
        Ok(records(&[("k", "b"), ("k", "a"), ("k", "b")]))
    );
}

// The registry and the context.

#[test]
fn the_registry_finds_functions_by_name() {
    let registry = standard();
    for name in [
        "words",
        "trips",
        "stations",
        "trips-broadcast",
        "trips-salted",
        "stations-salted",
    ] {
        assert!(
            registry.map(name).is_ok(),
            "the standard registry has the map function {name}"
        );
    }
    for name in ["sum", "identity", "join"] {
        assert!(
            registry.reduce(name).is_ok(),
            "the standard registry has the reduce function {name}"
        );
    }
    assert_eq!(
        registry.map("sum").err(),
        Some(JobError::UnknownFunction("sum".to_owned()))
    );
    assert_eq!(
        registry.reduce("words").err(),
        Some(JobError::UnknownFunction("words".to_owned()))
    );

    let mut mine = Registry::new();
    assert!(mine.map("words").is_err(), "a new registry is empty");
    mine.add_map("same", words);
    mine.add_reduce("same", sum);
    assert!(
        mine.map("same").is_ok() && mine.reduce("same").is_ok(),
        "maps and reduces have names of their own"
    );
    let found = mine.map("same").unwrap();
    let mut out = Vec::new();
    found(&context(), &Record::new("", "Two words"), &mut |r| {
        out.push(r)
    })
    .unwrap();
    assert_eq!(
        out,
        records(&[("two", "1"), ("words", "1")]),
        "the function that was added"
    );
}

#[test]
fn a_context_holds_the_budget_and_the_arguments() {
    let context = Context::new(&TaskConf {
        budget: 4096,
        args: vec![
            ("salts".to_owned(), "16".to_owned()),
            ("mode".to_owned(), "fast".to_owned()),
            ("salts".to_owned(), "99".to_owned()),
        ],
        ..TaskConf::default()
    })
    .expect("a context");
    assert_eq!(context.budget(), 4096);
    assert_eq!(
        context.arg("salts"),
        Some("16"),
        "the first of two with one name"
    );
    assert_eq!(context.arg("mode"), Some("fast"));
    assert_eq!(context.arg("Mode"), None);
    assert_eq!(context.clone().arg("mode"), Some("fast"));
}

// A whole job.

#[test]
fn word_count_worked_by_hand() {
    let job = Job {
        splits: vec![
            Split {
                map: "words".to_owned(),
                records: records(&[("0", "the cat and the hat"), ("1", "The end")]),
            },
            Split {
                map: "words".to_owned(),
                records: records(&[("2", "a cat")]),
            },
        ],
        reduce: "sum".to_owned(),
        ..Job::default()
    };
    let output = run_local(&job, &standard()).expect("word count runs");
    assert_eq!(
        output.partitions,
        [records(&[
            ("a", "1"),
            ("and", "1"),
            ("cat", "2"),
            ("end", "1"),
            ("hat", "1"),
            ("the", "3")
        ])],
        "one partition, its keys in ascending order"
    );
    let stats = &output.stats;
    assert_eq!(
        stats.input_bytes,
        (8 + 1 + 19) + (8 + 1 + 7) + (8 + 1 + 5),
        "the sizes of the input records"
    );
    // 9 words were emitted, each a record of 8 + its length + 1 bytes.
    assert_eq!(
        stats.shuffle_bytes,
        9 * (8 + 1) + (3 + 3 + 3 + 3 + 3 + 3 + 3 + 1 + 3)
    );
    assert_eq!(stats.partition_bytes, [stats.shuffle_bytes]);
    assert_eq!((stats.map_runs, stats.reduce_runs), (2, 1));
}

#[test]
fn every_key_is_in_its_partition_with_its_keys_in_order() {
    let job = word_count(text(5, 40, 1), 7, false);
    let output = run_local(&job, &standard()).expect("word count runs");
    assert_eq!(output.partitions.len(), 7);

    let mut model: BTreeMap<Vec<u8>, u64> = BTreeMap::new();
    for record in job.splits.iter().flat_map(|s| &s.records) {
        for word in record
            .value
            .split(|b| !b.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
        {
            *model.entry(word.to_ascii_lowercase()).or_default() += 1;
        }
    }
    for (p, records) in output.partitions.iter().enumerate() {
        for record in records {
            assert_eq!(
                partition(&record.key, 7) as usize,
                p,
                "{record:?} is in partition {p}"
            );
        }
        for pair in records.windows(2) {
            assert!(
                pair[0].key < pair[1].key,
                "partition {p}: {:?} before {:?}",
                pair[0].key,
                pair[1].key
            );
        }
    }
    let counted: BTreeMap<Vec<u8>, u64> = output
        .rows()
        .into_iter()
        .map(|r| (r.key, String::from_utf8(r.value).unwrap().parse().unwrap()))
        .collect();
    assert_eq!(counted, model);
}

#[test]
fn the_values_of_a_key_come_in_the_order_they_were_emitted() {
    let job = ordered(keyed(3, 30, 5, 2), 2);
    let output = run_local(&job, &registry()).expect("the job runs");
    // The values were made as "split.record", so the model is plain.
    let mut model: BTreeMap<Vec<u8>, Vec<String>> = BTreeMap::new();
    for (s, split) in job.splits.iter().enumerate() {
        for (r, record) in split.records.iter().enumerate() {
            model
                .entry(record.key.clone())
                .or_default()
                .push(format!("{s}.{r}"));
        }
    }
    let mut want = vec![Vec::new(), Vec::new()];
    for (key, values) in model {
        want[partition(&key, 2) as usize].push(Record::new(key, values.join("|")));
    }
    assert_eq!(
        output.partitions, want,
        "split after split, record after record"
    );
}

#[test]
fn a_map_may_emit_many_records_or_none_and_a_reduce_any_keys() {
    let job = Job {
        splits: vec![Split {
            map: "twice".to_owned(),
            records: records(&[("b", "1"), ("a", "-x"), ("a", "2"), ("c", "3")]),
        }],
        reduce: "swap".to_owned(),
        partitions: 1,
        ..Job::default()
    };
    let output = run_local(&job, &registry()).expect("the job runs");
    assert_eq!(
        output.partitions,
        [records(&[
            ("2", "a"),
            ("2+", "a"),
            ("1", "b"),
            ("1+", "b"),
            ("3", "c"),
            ("3+", "c")
        ])],
        "the reduce's records are kept in the order it emitted them, whatever their keys"
    );
}

#[test]
fn a_job_with_no_input_has_empty_partitions() {
    let job = Job {
        partitions: 4,
        ..Job::default()
    };
    let output = run_local(&job, &standard()).expect("the job runs");
    assert_eq!(output.partitions, vec![Vec::<Record>::new(); 4]);
    assert_eq!(output.stats.reduce_runs, 4);
}

#[test]
fn rows_are_every_record_sorted() {
    let job = ordered(keyed(2, 20, 6, 3), 3);
    let output = run_local(&job, &registry()).expect("the job runs");
    let rows = output.rows();
    assert_eq!(
        rows.len(),
        output.partitions.iter().map(Vec::len).sum::<usize>()
    );
    assert!(rows.windows(2).all(|w| w[0] <= w[1]));
}

#[test]
fn a_job_is_checked_before_it_runs() {
    let registry = registry();
    let bad = |job: Job| run_local(&job, &registry).expect_err("the job is not valid");
    assert!(matches!(
        bad(Job {
            partitions: 0,
            ..word_count(text(1, 1, 1), 1, false)
        }),
        JobError::BadJob(_)
    ));
    let mut job = word_count(text(2, 1, 1), 1, false);
    job.splits[1].map = "nope".to_owned();
    assert_eq!(bad(job), JobError::UnknownFunction("nope".to_owned()));
    let job = Job {
        reduce: "nope".to_owned(),
        ..word_count(text(1, 1, 1), 1, false)
    };
    assert_eq!(bad(job), JobError::UnknownFunction("nope".to_owned()));
    let job = Job {
        combiner: Some("nope".to_owned()),
        ..word_count(text(1, 1, 1), 1, false)
    };
    assert_eq!(
        bad(job),
        JobError::UnknownFunction("nope".to_owned()),
        "a combiner must exist too"
    );
    // A map function that would fail is never called: the check comes first.
    let mut job = word_count(text(2, 1, 1), 1, false);
    job.splits[0].map = "fail".to_owned();
    job.reduce = "nope".to_owned();
    assert_eq!(bad(job), JobError::UnknownFunction("nope".to_owned()));
}

#[test]
fn a_function_that_fails_fails_its_task() {
    let registry = registry();
    let mut job = word_count(text(3, 2, 1), 2, false);
    job.splits[1].map = "fail".to_owned();
    match run_local(&job, &registry) {
        Err(JobError::TaskFailed {
            task: TaskId::Map(1),
            attempts: 1,
            reason,
        }) => assert!(reason.contains("a planned failure"), "{reason}"),
        other => panic!("expected map task 1 to fail once, got {other:?}"),
    }
    let job = Job {
        reduce: "fail".to_owned(),
        ..word_count(text(3, 2, 1), 1, false)
    };
    match run_local(&job, &registry) {
        Err(JobError::TaskFailed {
            task: TaskId::Reduce(0),
            attempts: 1,
            reason,
        }) => assert!(reason.contains("a planned failure"), "{reason}"),
        other => panic!("expected reduce task 0 to fail once, got {other:?}"),
    }
}

#[test]
fn the_combiner_is_not_used_here() {
    let registry = registry();
    let with = run_local(&word_count(text(4, 20, 9), 3, true), &registry).expect("runs");
    let without = run_local(&word_count(text(4, 20, 9), 3, false), &registry).expect("runs");
    assert_eq!(with.partitions, without.partitions);
    assert_eq!(
        with.stats, without.stats,
        "no combiner ran, so nothing was counted differently"
    );
}
