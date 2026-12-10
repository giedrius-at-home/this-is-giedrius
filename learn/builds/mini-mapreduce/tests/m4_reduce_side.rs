//! Milestone 4: the reduce side, and a whole job through files.
//!
//! Run with `cargo test --test m4_reduce_side`.
//!
//! The merge is tested on blocks made by hand, then on readers that count
//! what is read from them, to see that it reads as it goes and never a
//! whole block first. Then whole jobs run through files and must give
//! exactly what `run_local` gives.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Cursor, Read};
use std::sync::atomic::{AtomicU64, Ordering};

use common::{TempDir, keyed, ordered, registry, text, word_count};
use mini_mapreduce::{
    BlockLocation, Context, Fetched, Job, JobError, MapTask, Record, ReduceFn, ReduceTask, Split,
    TaskConf, TaskError, TaskId, index_file, merge_reduce, read_block, run_local, run_map_task,
    run_reduce_task, run_staged, write_record,
};

fn context() -> Context {
    Context::new(&TaskConf {
        budget: 1 << 20,
        ..TaskConf::default()
    })
    .unwrap()
}

fn block(records: &[(&str, &str)]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (k, v) in records {
        write_record(&mut bytes, &Record::new(*k, *v)).unwrap();
    }
    bytes
}

fn readers(blocks: Vec<Vec<u8>>) -> Vec<Box<dyn Read + Send>> {
    blocks
        .into_iter()
        .map(|b| Box::new(Cursor::new(b)) as Box<dyn Read + Send>)
        .collect()
}

fn merged(blocks: Vec<Vec<u8>>, reduce: ReduceFn) -> Result<Vec<Record>, TaskError> {
    let mut out = Vec::new();
    merge_reduce(readers(blocks), reduce, &context(), &mut |r| out.push(r))?;
    Ok(out)
}

fn records(pairs: &[(&str, &str)]) -> Vec<Record> {
    pairs.iter().map(|(k, v)| Record::new(*k, *v)).collect()
}

/// A reduce function of this file that reads none of its values.
fn nothing(
    _: &Context,
    key: &[u8],
    _: &mut dyn Iterator<Item = Vec<u8>>,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    emit(Record::new(key, "seen"));
    Ok(())
}

// Reading a block.

#[test]
fn a_block_is_the_bytes_between_two_offsets() {
    let dir = TempDir::new("m4");
    let split = keyed(1, 60, 9, 3).remove(0);
    let task = MapTask {
        conf: TaskConf {
            shuffle: 4,
            partitions: 5,
            budget: u64::MAX,
            ..TaskConf::default()
        },
        map: 2,
        split,
        combiner: None,
    };
    let output = run_map_task(dir.path(), &task, &registry()).expect("the map task runs");
    let data = fs::read(mini_mapreduce::data_file(dir.path(), 4, 2)).unwrap();
    let mut start = 0;
    for p in 0..5 {
        let block = read_block(dir.path(), 4, 2, p).expect("a block");
        let end = start + output.sizes[p as usize] as usize;
        assert_eq!(block, data[start..end], "block {p}");
        start = end;
    }
    let beyond = read_block(dir.path(), 4, 2, 5);
    assert!(
        matches!(beyond, Err(TaskError::Corrupt(_))),
        "partition 5 of 5: got {beyond:?}"
    );
    let missing = read_block(dir.path(), 4, 3, 0);
    assert!(
        matches!(missing, Err(TaskError::Io(_))),
        "a map task that never ran: got {missing:?}"
    );

    // An index that is not offsets, or whose offsets do not fit the file.
    let index = index_file(dir.path(), 4, 2);
    fs::write(&index, [0; 7]).unwrap();
    assert!(
        matches!(read_block(dir.path(), 4, 2, 0), Err(TaskError::Corrupt(_))),
        "an index of 7 bytes"
    );
    let mut offsets = Vec::new();
    for offset in [0_u64, 10, 5] {
        offsets.extend_from_slice(&offset.to_be_bytes());
    }
    fs::write(&index, &offsets).unwrap();
    assert!(
        matches!(read_block(dir.path(), 4, 2, 1), Err(TaskError::Corrupt(_))),
        "offsets that go back"
    );
    let mut offsets = Vec::new();
    for offset in [0_u64, data.len() as u64 + 1] {
        offsets.extend_from_slice(&offset.to_be_bytes());
    }
    fs::write(&index, &offsets).unwrap();
    assert!(
        matches!(read_block(dir.path(), 4, 2, 0), Err(TaskError::Corrupt(_))),
        "past the end of the file"
    );
}

// The merge.

#[test]
fn the_merge_worked_by_hand() {
    let blocks = || {
        vec![
            block(&[("a", "0a"), ("c", "0c")]),
            block(&[("a", "1a"), ("a", "1a'"), ("b", "1b")]),
            block(&[]),
            block(&[("b", "3b"), ("d", "3d")]),
        ]
    };
    assert_eq!(
        merged(blocks(), common::concat).unwrap(),
        records(&[("a", "0a|1a|1a'"), ("b", "1b|3b"), ("c", "0c"), ("d", "3d")]),
        "keys in order, and equal keys block after block"
    );
    assert_eq!(
        merged(blocks(), common::first).unwrap(),
        records(&[("a", "0a"), ("b", "1b"), ("c", "0c"), ("d", "3d")]),
        "a function that reads one value: the rest of its key is skipped"
    );
    assert_eq!(
        merged(blocks(), nothing).unwrap(),
        records(&[("a", "seen"), ("b", "seen"), ("c", "seen"), ("d", "seen")]),
        "a function that reads no value is still called once for each key"
    );
    assert!(merged(vec![], common::concat).unwrap().is_empty());
    assert!(
        merged(vec![vec![], vec![]], common::concat)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_merge_matches_a_plain_grouping() {
    let mut rng = common::Rng::new(5);
    let mut blocks = Vec::new();
    let mut model: BTreeMap<Vec<u8>, Vec<String>> = BTreeMap::new();
    for b in 0..7 {
        let mut pairs: Vec<(String, String)> = (0..rng.below(40))
            .map(|i| (format!("k{:02}", rng.below(25)), format!("{b}.{i}")))
            .collect();
        pairs.sort_by(|x, y| x.0.cmp(&y.0));
        for (k, v) in &pairs {
            model
                .entry(k.clone().into_bytes())
                .or_default()
                .push(v.clone());
        }
        let pairs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        blocks.push(block(&pairs));
    }
    let want: Vec<Record> = model
        .into_iter()
        .map(|(k, v)| Record::new(k, v.join("|")))
        .collect();
    assert_eq!(merged(blocks, common::concat).unwrap(), want);
}

#[test]
fn a_block_out_of_order_or_cut_short_fails_the_task() {
    let unsorted = vec![block(&[("a", "1")]), block(&[("b", "1"), ("a", "2")])];
    let result = merged(unsorted, common::concat);
    assert!(
        matches!(result, Err(TaskError::Corrupt(_))),
        "a block with b before a: got {result:?}"
    );

    let mut cut = block(&[("a", "1"), ("b", "2")]);
    cut.pop();
    let result = merged(vec![cut], common::concat);
    assert!(
        matches!(result, Err(TaskError::Corrupt(_))),
        "a block cut short: got {result:?}"
    );

    let result = merged(vec![block(&[("a", "1")])], common::fail_reduce);
    assert!(
        matches!(&result, Err(TaskError::Function(text)) if text.contains("a planned failure")),
        "a reduce function that fails: got {result:?}"
    );
}

/// How many bytes the counting readers of the next test have handed out,
/// and how many they had when the function saw its first value.
static READ: AtomicU64 = AtomicU64::new(0);
static AT_FIRST_VALUE: AtomicU64 = AtomicU64::new(0);

struct Counting(Cursor<Vec<u8>>);

impl Read for Counting {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(buf)?;
        READ.fetch_add(n as u64, Ordering::SeqCst);
        Ok(n)
    }
}

fn probe(
    _: &Context,
    key: &[u8],
    values: &mut dyn Iterator<Item = Vec<u8>>,
    emit: &mut dyn FnMut(Record),
) -> Result<(), String> {
    let mut count = 0_u64;
    for _ in values {
        if count == 0 && key == b"hot" {
            AT_FIRST_VALUE.store(READ.load(Ordering::SeqCst), Ordering::SeqCst);
        }
        count += 1;
    }
    emit(Record::new(key, count.to_string()));
    Ok(())
}

#[test]
fn the_merge_reads_its_blocks_as_it_goes() {
    // Two blocks of about 400 kB each, nearly all of it one key.
    let mut total = 0;
    let blocks: Vec<Box<dyn Read + Send>> = (0..2)
        .map(|b| {
            let mut bytes = Vec::new();
            for i in 0..20_000 {
                write_record(&mut bytes, &Record::new("hot", format!("{b}-{i:07}"))).unwrap();
            }
            write_record(&mut bytes, &Record::new("later", "1")).unwrap();
            total += bytes.len() as u64;
            Box::new(Counting(Cursor::new(bytes))) as Box<dyn Read + Send>
        })
        .collect();
    let mut out = Vec::new();
    merge_reduce(blocks, probe, &context(), &mut |r| out.push(r)).expect("the merge runs");
    assert_eq!(out, records(&[("hot", "40000"), ("later", "2")]));
    assert_eq!(
        READ.load(Ordering::SeqCst),
        total,
        "every byte is read in the end"
    );
    let early = AT_FIRST_VALUE.load(Ordering::SeqCst);
    assert!(
        early < total / 4,
        "the reduce function had its first value after {early} of {total} bytes were read: \
         the merge must hand values over as it reads them, not gather a key or a block first"
    );
}

// The blocks a reduce task holds.

#[test]
fn fetched_blocks_stay_in_memory_while_they_fit_the_budget() {
    let dir = TempDir::new("m4");
    let blocks: Vec<Vec<u8>> = [60, 60, 30, 11, 0, 10]
        .iter()
        .enumerate()
        .map(|(i, &n)| vec![i as u8; n])
        .collect();
    let mut fetched = Fetched::new(dir.path(), "fetch_0_1", 100);
    let mut held = Vec::new();
    for block in &blocks {
        fetched.add(block.clone()).expect("added");
        held.push((fetched.in_memory(), fetched.on_disk()));
    }
    assert_eq!(
        held,
        [(60, 0), (60, 1), (90, 1), (90, 2), (90, 2), (100, 2)],
        "(bytes in memory, blocks on disk) after each block, for a budget of 100"
    );
    assert_eq!(dir.files().len(), 2, "two blocks went to disk");
    assert!(
        dir.files().iter().all(|f| f.starts_with("fetch_0_1")),
        "{:?}",
        dir.files()
    );
    let readers = fetched.into_readers().expect("readable");
    assert_eq!(readers.len(), blocks.len());
    for (mut reader, block) in readers.into_iter().zip(&blocks) {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        assert_eq!(
            &bytes, block,
            "the blocks come back in the order they were added"
        );
    }
    assert!(
        dir.files().is_empty(),
        "nothing is left on disk: {:?}",
        dir.files()
    );

    {
        let mut unread = Fetched::new(dir.path(), "fetch_0_2", 0);
        unread.add(vec![1; 5]).unwrap();
        assert_eq!(dir.files().len(), 1);
        // Dropped here, unread.
    }
    assert!(
        dir.files().is_empty(),
        "a Fetched dropped unread leaves nothing: {:?}",
        dir.files()
    );
}

#[test]
fn a_reduce_task_fetches_its_blocks_in_order_and_merges_them() {
    let dir = TempDir::new("m4");
    let task = ReduceTask {
        conf: TaskConf {
            shuffle: 2,
            partitions: 3,
            budget: 40,
            ..TaskConf::default()
        },
        partition: 1,
        reduce: "concat".to_owned(),
        blocks: (0..4)
            .map(|map| BlockLocation {
                map,
                addr: format!("worker-{map}"),
            })
            .collect(),
        deadline_ms: 1000,
    };
    let mut asked = Vec::new();
    let mut fetch = |location: &BlockLocation| {
        asked.push((location.map, location.addr.clone()));
        Ok(block(&[
            ("k", &format!("from {}", location.map)),
            ("z", "1"),
        ]))
    };
    let out = run_reduce_task(dir.path(), &task, &registry(), &mut fetch).expect("the task runs");
    assert_eq!(
        asked,
        (0..4)
            .map(|m| (m, format!("worker-{m}")))
            .collect::<Vec<_>>(),
        "each block fetched once, in order"
    );
    assert_eq!(
        out,
        records(&[("k", "from 0|from 1|from 2|from 3"), ("z", "1|1|1|1")])
    );
    assert!(
        dir.files().is_empty(),
        "blocks that went to disk are gone: {:?}",
        dir.files()
    );

    let mut broken = |location: &BlockLocation| {
        if location.map == 2 {
            Err(TaskError::Fetch {
                map: 2,
                addr: location.addr.clone(),
                reason: "refused".to_owned(),
            })
        } else {
            Ok(block(&[("k", "v")]))
        }
    };
    let result = run_reduce_task(dir.path(), &task, &registry(), &mut broken);
    assert_eq!(
        result,
        Err(TaskError::Fetch {
            map: 2,
            addr: "worker-2".to_owned(),
            reason: "refused".to_owned()
        }),
        "a fetch that fails fails the task, as it was"
    );
    assert!(
        dir.files().is_empty(),
        "a task that fails leaves nothing: {:?}",
        dir.files()
    );
}

// Whole jobs through files.

fn jobs() -> Vec<(String, Job)> {
    let mut jobs = Vec::new();
    for partitions in [1, 3, 8] {
        for combiner in [false, true] {
            jobs.push((
                format!("word count, {partitions} partitions, combiner {combiner}"),
                word_count(text(4, 30, u64::from(partitions)), partitions, combiner),
            ));
        }
        jobs.push((
            format!("keyed and concat, {partitions} partitions"),
            ordered(keyed(5, 40, 12, u64::from(partitions)), partitions),
        ));
    }
    jobs.push((
        "twice and swap".to_owned(),
        Job {
            splits: vec![
                Split {
                    map: "twice".to_owned(),
                    records: records(&[("b", "1"), ("a", "-x"), ("a", "2")]),
                },
                Split {
                    map: "twice".to_owned(),
                    records: records(&[("a", "3"), ("c", "4")]),
                },
            ],
            reduce: "swap".to_owned(),
            partitions: 2,
            ..Job::default()
        },
    ));
    jobs.push((
        "no splits".to_owned(),
        Job {
            partitions: 3,
            ..Job::default()
        },
    ));
    jobs
}

#[test]
fn a_job_through_files_gives_exactly_the_output_in_memory() {
    let registry = registry();
    for (what, job) in jobs() {
        let want = run_local(&job, &registry).expect("the job runs in memory");
        for budget in [u64::MAX, 400, 0] {
            let dir = TempDir::new("m4");
            let job = Job {
                budget,
                ..job.clone()
            };
            let got = run_staged(&job, &registry, dir.path()).expect("the job runs through files");
            assert_eq!(
                got.partitions, want.partitions,
                "{what}, a budget of {budget}"
            );
            assert_eq!(
                got.stats.input_bytes, want.stats.input_bytes,
                "{what}: the input"
            );
            if job.combiner.is_none() {
                assert_eq!(
                    got.stats.partition_bytes, want.stats.partition_bytes,
                    "{what}: without a combiner, the blocks hold exactly the emitted records"
                );
                assert_eq!(got.stats.shuffle_bytes, want.stats.shuffle_bytes);
            }
            assert_eq!(
                (got.stats.map_runs, got.stats.reduce_runs),
                (job.splits.len() as u32, job.partitions),
                "{what}: one run of each task"
            );
            if budget == u64::MAX {
                assert_eq!(got.stats.spills, 0, "{what}: no spills with all the memory");
            }
            let mut files: Vec<String> = Vec::new();
            for m in 0..job.splits.len() {
                files.push(format!("shuffle_0_{m}_0.data"));
                files.push(format!("shuffle_0_{m}_0.index"));
            }
            files.sort();
            assert_eq!(dir.files(), files, "{what}: only the map outputs stay");
        }
    }
}

#[test]
fn the_combiner_shrinks_the_shuffle_and_not_the_result() {
    let registry = registry();
    let dir = TempDir::new("m4");
    let plain = run_staged(&word_count(text(6, 50, 2), 4, false), &registry, dir.path()).unwrap();
    let combined = run_staged(&word_count(text(6, 50, 2), 4, true), &registry, dir.path()).unwrap();
    assert_eq!(plain.partitions, combined.partitions);
    assert!(
        combined.stats.shuffle_bytes * 3 < plain.stats.shuffle_bytes,
        "{} bytes with a combiner against {} without",
        combined.stats.shuffle_bytes,
        plain.stats.shuffle_bytes
    );
    assert_eq!(
        combined.stats.partition_bytes.iter().sum::<u64>(),
        combined.stats.shuffle_bytes
    );
    let spilled = run_staged(
        &Job {
            budget: 200,
            ..word_count(text(6, 50, 2), 4, false)
        },
        &registry,
        dir.path(),
    )
    .unwrap();
    assert!(
        spilled.stats.spills > 6,
        "a small budget spills: {}",
        spilled.stats.spills
    );
}

#[test]
fn a_failure_through_files_is_the_tasks() {
    let registry = registry();
    let dir = TempDir::new("m4");
    let mut job = word_count(text(3, 5, 1), 2, false);
    job.splits[2].map = "fail".to_owned();
    assert!(matches!(
        run_staged(&job, &registry, dir.path()),
        Err(JobError::TaskFailed {
            task: TaskId::Map(2),
            attempts: 1,
            ..
        })
    ));
    let job = Job {
        reduce: "fail".to_owned(),
        ..word_count(text(3, 5, 1), 2, false)
    };
    assert!(matches!(
        run_staged(&job, &registry, dir.path()),
        Err(JobError::TaskFailed {
            task: TaskId::Reduce(0),
            attempts: 1,
            ..
        })
    ));
    let job = Job {
        reduce: "nope".to_owned(),
        ..word_count(text(3, 5, 1), 2, false)
    };
    assert_eq!(
        run_staged(&job, &registry, dir.path()).unwrap_err(),
        JobError::UnknownFunction("nope".to_owned())
    );
}
