//! Milestone 3: the map side of a sort-based shuffle.
//!
//! Run with `cargo test --test m3_map_side`.
//!
//! The tests read the data file and the index file themselves, from the
//! layout in the documentation of `src/map_side.rs`, and compare them with
//! a model written the plainest way: every record the map function
//! emits, sorted by partition and by key, stably. The budget decides how
//! often the task spills, and must never change a byte of the files.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::{TempDir, keyed, registry, text};
use mini_mapreduce::{
    Context, MapOutput, MapTask, Record, Split, TaskConf, TaskError, data_file, index_file,
    partition, read_record, run_map_task, write_record,
};

fn task(split: Split, partitions: u32, budget: u64, combiner: Option<&str>) -> MapTask {
    MapTask {
        conf: TaskConf {
            shuffle: 1,
            partitions,
            budget,
            ..TaskConf::default()
        },
        map: 0,
        split,
        combiner: combiner.map(str::to_owned),
    }
}

/// What the task's map function emits, in order.
fn emitted(task: &MapTask) -> Vec<Record> {
    let map = registry()
        .map(&task.split.map)
        .expect("a known map function");
    let context = Context::new(&task.conf).expect("a context");
    let mut out = Vec::new();
    for record in &task.split.records {
        map(&context, record, &mut |r| out.push(r)).expect("the map succeeds");
    }
    out
}

/// The blocks the task must write: the records of each partition, sorted
/// by key, those of equal keys in the order they were emitted.
fn model_blocks(records: &[Record], partitions: u32) -> Vec<Vec<Record>> {
    let mut blocks = vec![Vec::new(); partitions as usize];
    for record in records {
        blocks[partition(&record.key, partitions) as usize].push(record.clone());
    }
    for block in &mut blocks {
        // Stable, as the documentation demands.
        block.sort_by(|a, b| a.key.cmp(&b.key));
    }
    blocks
}

/// The same blocks with each key's values added up, as the combiner
/// `sum` leaves them.
fn summed(blocks: Vec<Vec<Record>>) -> Vec<Vec<Record>> {
    blocks
        .into_iter()
        .map(|block| {
            let mut sums: BTreeMap<Vec<u8>, u64> = BTreeMap::new();
            for record in block {
                *sums.entry(record.key).or_default() += std::str::from_utf8(&record.value)
                    .unwrap()
                    .parse::<u64>()
                    .unwrap();
            }
            sums.into_iter()
                .map(|(k, n)| Record::new(k, n.to_string()))
                .collect()
        })
        .collect()
}

/// How many times the task must spill: before a record goes in, when the
/// buffer is not empty and the record would take it over the budget.
fn model_spills(records: &[Record], budget: u64) -> u32 {
    let (mut held, mut spills) = (0, 0);
    for record in records {
        if held > 0 && held + record.size() > budget {
            spills += 1;
            held = 0;
        }
        held += record.size();
    }
    spills
}

/// The index file as offsets, and the data file cut into blocks of
/// records by them, checking both against each other.
fn read_output(dir: &Path, map: u32, partitions: u32) -> (Vec<u64>, Vec<Vec<Record>>) {
    let index = fs::read(index_file(dir, 1, map)).expect("the index file");
    let data = fs::read(data_file(dir, 1, map)).expect("the data file");
    assert_eq!(
        index.len(),
        (partitions as usize + 1) * 8,
        "the index holds R + 1 offsets of 8 bytes"
    );
    let offsets: Vec<u64> = index
        .chunks(8)
        .map(|c| u64::from_be_bytes(c.try_into().unwrap()))
        .collect();
    assert_eq!(offsets[0], 0, "the first offset is 0");
    assert_eq!(
        *offsets.last().unwrap(),
        data.len() as u64,
        "the last offset is the data file's length"
    );
    let mut blocks = Vec::new();
    for pair in offsets.windows(2) {
        assert!(pair[0] <= pair[1], "the offsets never go back: {offsets:?}");
        let mut block = &data[pair[0] as usize..pair[1] as usize];
        let mut records = Vec::new();
        while let Some(record) = read_record(&mut block).expect("a block is whole records") {
            records.push(record);
        }
        blocks.push(records);
    }
    (offsets, blocks)
}

fn encoded(records: &[Record]) -> u64 {
    let mut bytes = Vec::new();
    for record in records {
        write_record(&mut bytes, record).unwrap();
    }
    bytes.len() as u64
}

#[test]
fn the_files_are_named_as_spark_names_them() {
    let dir = Path::new("/somewhere");
    assert_eq!(
        data_file(dir, 3, 7),
        Path::new("/somewhere/shuffle_3_7_0.data")
    );
    assert_eq!(
        index_file(dir, 3, 7),
        Path::new("/somewhere/shuffle_3_7_0.index")
    );
    assert_eq!(
        index_file(dir, 0, 12),
        Path::new("/somewhere/shuffle_0_12_0.index")
    );
}

#[test]
fn a_task_writes_its_records_sorted_by_partition_and_key() {
    let dir = TempDir::new("m3");
    for partitions in [1, 2, 5, 16] {
        let split = keyed(1, 200, 30, u64::from(partitions)).remove(0);
        let task = task(split, partitions, u64::MAX, None);
        let output = run_map_task(dir.path(), &task, &registry()).expect("the task runs");
        let (offsets, blocks) = read_output(dir.path(), 0, partitions);
        let want = model_blocks(&emitted(&task), partitions);
        assert_eq!(blocks, want, "{partitions} partitions: the blocks");
        let sizes: Vec<u64> = offsets.windows(2).map(|w| w[1] - w[0]).collect();
        assert_eq!(
            output.sizes, sizes,
            "the sizes the task answers are the blocks'"
        );
        for (block, size) in want.iter().zip(&sizes) {
            assert_eq!(encoded(block), *size);
        }
        assert_eq!(
            output.spills, 0,
            "with all the memory it wants, a task does not spill"
        );
        assert_eq!(output.records, 200);
        assert_eq!(dir.files(), ["shuffle_1_0_0.data", "shuffle_1_0_0.index"]);
    }
}

#[test]
fn the_budget_changes_the_spills_and_never_the_files() {
    let dir = TempDir::new("m3");
    let split = text(1, 120, 4).remove(0);
    let first = task(split.clone(), 6, u64::MAX, None);
    run_map_task(dir.path(), &first, &registry()).expect("the task runs");
    let data = fs::read(data_file(dir.path(), 1, 0)).unwrap();
    let index = fs::read(index_file(dir.path(), 1, 0)).unwrap();
    let records = emitted(&first);
    for budget in [5_000, 1_000, 400, 100, 30, 12, 1, 0] {
        let task = task(split.clone(), 6, budget, None);
        let output = run_map_task(dir.path(), &task, &registry()).expect("the task runs");
        let spills = model_spills(&records, budget);
        assert!(
            budget > 1_000 || spills > 0,
            "the test's budgets are small enough to spill"
        );
        assert_eq!(
            output.spills, spills,
            "a budget of {budget} bytes: the spills"
        );
        assert!(
            fs::read(data_file(dir.path(), 1, 0)).unwrap() == data,
            "a budget of {budget}: the data file differs"
        );
        assert_eq!(
            fs::read(index_file(dir.path(), 1, 0)).unwrap(),
            index,
            "a budget of {budget}: the index"
        );
        assert_eq!(
            dir.files(),
            ["shuffle_1_0_0.data", "shuffle_1_0_0.index"],
            "a budget of {budget}: the spill files are gone"
        );
    }
}

#[test]
fn a_buffer_spills_only_when_the_next_record_would_take_it_over() {
    let dir = TempDir::new("m3");
    // Three records of 10 bytes each.
    let split = Split {
        map: "keyed".to_owned(),
        records: vec![
            Record::new("a", "1"),
            Record::new("b", "2"),
            Record::new("c", "3"),
        ],
    };
    for (budget, spills) in [(30, 0), (29, 1), (20, 1), (19, 2), (10, 2), (9, 2), (0, 2)] {
        let output = run_map_task(
            dir.path(),
            &task(split.clone(), 2, budget, None),
            &registry(),
        )
        .expect("runs");
        assert_eq!(
            output.spills, spills,
            "three records of 10 bytes with a budget of {budget}"
        );
    }
}

#[test]
fn equal_keys_keep_their_order_through_spills() {
    let dir = TempDir::new("m3");
    // Few keys, many records: every run holds every key, and the values
    // say where they came from.
    let split = keyed(1, 300, 3, 8).remove(0);
    for budget in [u64::MAX, 200, 50] {
        let task = task(split.clone(), 2, budget, None);
        run_map_task(dir.path(), &task, &registry()).expect("the task runs");
        let (_, blocks) = read_output(dir.path(), 0, 2);
        assert_eq!(
            blocks,
            model_blocks(&emitted(&task), 2),
            "a budget of {budget}"
        );
    }
}

#[test]
fn empty_blocks_are_two_equal_offsets() {
    let dir = TempDir::new("m3");
    let split = Split {
        map: "keyed".to_owned(),
        records: vec![Record::new("only", "1"), Record::new("only", "2")],
    };
    let output =
        run_map_task(dir.path(), &task(split, 8, u64::MAX, None), &registry()).expect("runs");
    let p = partition(b"only", 8) as usize;
    let (offsets, _) = read_output(dir.path(), 0, 8);
    for (r, size) in output.sizes.iter().enumerate() {
        assert_eq!(*size, if r == p { 26 } else { 0 }, "partition {r}");
    }
    assert_eq!(offsets.iter().filter(|&&o| o == 0).count(), p + 1);
    assert!(offsets[p + 1..].iter().all(|&o| o == 26));
}

#[test]
fn a_task_with_no_records_writes_an_empty_file_and_an_index_of_zeros() {
    let dir = TempDir::new("m3");
    let split = Split {
        map: "keyed".to_owned(),
        records: vec![],
    };
    let output = run_map_task(dir.path(), &task(split, 4, 0, None), &registry()).expect("runs");
    assert_eq!(
        output,
        MapOutput {
            sizes: vec![0; 4],
            spills: 0,
            records: 0,
        }
    );
    assert_eq!(fs::read(data_file(dir.path(), 1, 0)).unwrap(), b"");
    assert_eq!(fs::read(index_file(dir.path(), 1, 0)).unwrap(), [0; 40]);
}

#[test]
fn the_combiner_leaves_each_key_once_and_the_same_bytes_for_any_budget() {
    let dir = TempDir::new("m3");
    let split = text(1, 150, 5).remove(0);
    let plain = task(split.clone(), 4, u64::MAX, None);
    let records = emitted(&plain);
    let without = run_map_task(dir.path(), &plain, &registry()).expect("runs");

    let mut first = None;
    for budget in [u64::MAX, 2_000, 300, 40, 0] {
        let task = task(split.clone(), 4, budget, Some("sum"));
        let output = run_map_task(dir.path(), &task, &registry()).expect("runs");
        assert_eq!(
            output.spills,
            model_spills(&records, budget),
            "a budget of {budget}: the spills"
        );
        let (_, blocks) = read_output(dir.path(), 0, 4);
        assert_eq!(
            blocks,
            summed(model_blocks(&records, 4)),
            "a budget of {budget}: one record a key, summed"
        );
        let data = fs::read(data_file(dir.path(), 1, 0)).unwrap();
        assert_eq!(
            *first.get_or_insert_with(|| data.clone()),
            data,
            "a budget of {budget}"
        );
        assert_eq!(
            dir.files().len(),
            2,
            "a budget of {budget}: the spill files are gone"
        );
        assert!(
            output.sizes.iter().sum::<u64>() * 3 < without.sizes.iter().sum::<u64>(),
            "the combiner writes far fewer bytes"
        );
    }
}

#[test]
fn the_combiner_sees_the_values_in_order_across_runs() {
    let dir = TempDir::new("m3");
    // `concat` joins the values in the order it gets them. Applied to each
    // run and then to the runs in order, it must give the values of the
    // whole task in emitted order.
    let split = keyed(1, 120, 4, 12).remove(0);
    let records = emitted(&task(split.clone(), 3, u64::MAX, None));
    let mut want = model_blocks(&records, 3);
    for block in &mut want {
        let mut joined: Vec<Record> = Vec::new();
        for record in block.drain(..) {
            match joined.last_mut() {
                Some(last) if last.key == record.key => {
                    last.value.push(b'|');
                    last.value.extend_from_slice(&record.value);
                }
                _ => joined.push(record),
            }
        }
        *block = joined;
    }
    for budget in [u64::MAX, 500, 100, 0] {
        run_map_task(
            dir.path(),
            &task(split.clone(), 3, budget, Some("concat")),
            &registry(),
        )
        .expect("runs");
        let (_, blocks) = read_output(dir.path(), 0, 3);
        assert_eq!(blocks, want, "a budget of {budget}");
    }
}

#[test]
fn a_combiner_must_keep_its_key() {
    let dir = TempDir::new("m3");
    let split = keyed(1, 20, 4, 1).remove(0);
    for budget in [u64::MAX, 30] {
        let result = run_map_task(
            dir.path(),
            &task(split.clone(), 2, budget, Some("swap")),
            &registry(),
        );
        match result {
            Err(TaskError::Function(text)) => {
                assert!(text.contains("the combiner changed the key"), "{text}")
            }
            other => panic!("a combiner that changes keys, budget {budget}: got {other:?}"),
        }
        assert!(
            dir.files()
                .iter()
                .all(|name| name.ends_with(".data") || name.ends_with(".index")),
            "a task that fails leaves no spill files behind: {:?}",
            dir.files()
        );
    }
}

#[test]
fn failures_are_the_tasks() {
    let dir = TempDir::new("m3");
    let mut split = keyed(1, 5, 2, 1).remove(0);
    split.map = "fail".to_owned();
    match run_map_task(dir.path(), &task(split.clone(), 2, 0, None), &registry()) {
        Err(TaskError::Function(text)) => assert!(text.contains("a planned failure"), "{text}"),
        other => panic!("a map function that fails: got {other:?}"),
    }
    split.map = "nope".to_owned();
    assert!(matches!(
        run_map_task(dir.path(), &task(split, 2, 0, None), &registry()),
        Err(TaskError::Function(_))
    ));
}

#[test]
fn map_tasks_in_one_directory_keep_to_their_own_files() {
    let dir = TempDir::new("m3");
    let splits = keyed(3, 50, 10, 21);
    for (m, split) in splits.iter().enumerate() {
        let mut task = task(split.clone(), 4, 100, None);
        task.map = m as u32;
        run_map_task(dir.path(), &task, &registry()).expect("runs");
    }
    // Run the second again: it replaces its own files and nobody else's.
    let mut again = task(splits[1].clone(), 4, 100, None);
    again.map = 1;
    run_map_task(dir.path(), &again, &registry()).expect("runs");
    assert_eq!(dir.files().len(), 6, "{:?}", dir.files());
    for (m, split) in splits.iter().enumerate() {
        let (_, blocks) = read_output(dir.path(), m as u32, 4);
        assert_eq!(blocks, model_blocks(&split.records, 4), "map task {m}");
    }
}
