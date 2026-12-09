//! Milestone 7: checkpoints, and a sink that sees every result once.
//!
//! Run with `cargo test --test m7_checkpoints`.
//!
//! The job is stopped at every call it makes to its storage, one run
//! for each, by a storage that fails from that call on, and at every
//! call to its sink, before and after the sink has taken the results.
//! Each time it is opened again and run to the end, and the sink must
//! hold exactly what a run without a stop gives: every checkpoint's
//! number once, with the same results however often it was handed over.

mod common;

use std::collections::BTreeMap;
use std::io;
use std::sync::Arc;

use common::{Model, Stopping, TempDir, checkins, close};
use stream_log::{
    Error, Job, JobConfig, LogConfig, Record, Sink, Storage, Topic, TopicConfig, WindowResult,
    Windows,
};

const MIN: i64 = 60_000;

fn config(max_records: usize) -> JobConfig {
    JobConfig {
        window_ms: 5 * MIN,
        allowance_ms: MIN,
        max_records,
    }
}

fn topic_config() -> TopicConfig {
    TopicConfig {
        partitions: 3,
        log: LogConfig {
            segment_bytes: 1_500,
            index_interval_bytes: 300,
            ..LogConfig::default()
        },
        ..TopicConfig::default()
    }
}

/// The tests' sink: it keeps every checkpoint's results, refuses a
/// number it has, and checks that a number handed over again comes with
/// the same results and that none is skipped. It can be told to fail at
/// its n-th call, before or after it takes the results.
#[derive(Default)]
struct Table {
    taken: BTreeMap<u64, Vec<WindowResult>>,
    calls: u64,
    refused: u64,
    fail_at: Option<(u64, bool)>,
}

impl Sink for Table {
    fn take(&mut self, number: u64, results: &[WindowResult]) -> io::Result<()> {
        self.calls += 1;
        if self.fail_at == Some((self.calls, false)) {
            return Err(io::Error::other("the sink failed before taking"));
        }
        match self.taken.get(&number) {
            Some(first) => {
                assert_eq!(
                    first, results,
                    "checkpoint {number} was handed over twice with different results"
                );
                self.refused += 1;
            }
            None => {
                let last = self.taken.keys().last().copied().unwrap_or(0);
                assert_eq!(
                    number,
                    last + 1,
                    "checkpoint {number} came after {last}: results in between were never taken"
                );
                self.taken.insert(number, results.to_vec());
            }
        }
        if self.fail_at == Some((self.calls, true)) {
            return Err(io::Error::other("the sink failed after taking"));
        }
        Ok(())
    }
}

/// A topic of check-ins in `dir`.
fn produce(storage: Arc<dyn Storage>, n: usize, seed: u64) {
    let mut topic = Topic::open(storage, "checkins", topic_config()).unwrap();
    for chunk in checkins(n, 12, 3, seed).chunks(20) {
        topic
            .send(chunk.iter().map(|(_, r)| r.clone()).collect())
            .unwrap();
    }
}

/// What each checkpoint must hand the sink, worked out with the model:
/// up to `max` records of each partition a step, partition by partition.
fn expected(storage: Arc<dyn Storage>, max: usize) -> (Vec<Vec<WindowResult>>, u64) {
    let topic = Topic::open(storage, "checkins", topic_config()).unwrap();
    let parts: Vec<Vec<(u64, Record)>> = (0..3)
        .map(|p| common::read_all(topic.log(p), 0, 1 << 20))
        .collect();
    let mut model = Model::new(5 * MIN, MIN, &[0, 1, 2]);
    let mut steps = Vec::new();
    let mut at = 0;
    while parts.iter().any(|records| records.len() > at) {
        let mut results = Vec::new();
        for (p, records) in parts.iter().enumerate() {
            for (_, record) in records.iter().skip(at).take(max) {
                results.extend(model.process(p as u32, record));
            }
        }
        steps.push(results);
        at += max;
    }
    (steps, model.late)
}

/// Opens the topic and the job on `storage` and steps to the end.
fn run(storage: Arc<dyn Storage>, max: usize, sink: &mut Table) -> Result<Job, Error> {
    let topic = Topic::open(Arc::clone(&storage), "checkins", topic_config())?;
    let mut job = Job::open(storage, "jobs/counts", &topic, config(max))?;
    while job.step(&topic, sink)? > 0 {}
    Ok(job)
}

fn check(sink: &Table, want: &[Vec<WindowResult>], what: &str) {
    let numbers: Vec<u64> = sink.taken.keys().copied().collect();
    assert_eq!(
        numbers,
        (1..=want.len() as u64).collect::<Vec<u64>>(),
        "{what}: the checkpoints the sink took"
    );
    for (n, results) in &sink.taken {
        assert_eq!(results, &want[*n as usize - 1], "{what}: checkpoint {n}");
    }
}

#[test]
fn the_state_reads_back_and_behaves_the_same() {
    let data = checkins(2_000, 20, 3, 1);
    let mut w = Windows::new(5 * MIN, 2 * MIN, &[0, 1, 2]);
    for (p, record) in &data[..1_000] {
        w.process(*p, record);
    }
    let mut back = Windows::from_bytes(&w.to_bytes()).expect("the state it wrote");
    assert_eq!(back.watermark(), w.watermark());
    assert_eq!(back.late(), w.late());
    assert_eq!(back.open_windows(), w.open_windows());
    for (p, record) in &data[1_000..] {
        assert_eq!(back.process(*p, record), w.process(*p, record));
    }
    assert_eq!(back.late(), w.late());
    // An empty state too, and one that has seen one partition only.
    let empty = Windows::new(MIN, 0, &[4, 9]);
    let mut back = Windows::from_bytes(&empty.to_bytes()).unwrap();
    assert_eq!(back.watermark(), None);
    assert!(back.process(9, &Record::new(5, "k", "v")).is_empty());
    assert_eq!(back.watermark(), None, "partition 4 has said nothing yet");
}

#[test]
fn a_job_hands_each_checkpoint_to_the_sink_and_leaves_two_files() {
    let dir = TempDir::new("job");
    produce(dir.disk(), 200, 2);
    let (want, late) = expected(dir.disk(), 8);
    let topic = Topic::open(dir.disk(), "checkins", topic_config()).unwrap();
    let mut job = Job::open(dir.disk(), "jobs/counts", &topic, config(8)).unwrap();
    assert_eq!((job.checkpoint(), job.offsets()), (0, vec![0, 0, 0]));
    let mut sink = Table::default();
    let ends: Vec<u64> = (0..3).map(|p| topic.log(p).next_offset()).collect();
    let mut steps = 0;
    loop {
        let before: Vec<u64> = job.offsets();
        let n = job.step(&topic, &mut sink).unwrap();
        if n == 0 {
            break;
        }
        steps += 1;
        let taken: u64 = (0..3).map(|p| job.offsets()[p] - before[p]).sum();
        assert_eq!(n as u64, taken, "a step answers the records it processed");
        assert!(job.offsets().iter().zip(&before).all(|(a, b)| a - b <= 8));
        assert_eq!(job.checkpoint(), steps);
        assert_eq!(
            dir.disk().list("jobs/counts").unwrap(),
            ["checkpoint", "plan"],
            "after step {steps}"
        );
    }
    assert_eq!(job.offsets(), ends);
    check(&sink, &want, "a run without a stop");
    assert_eq!(sink.refused, 0);
    assert_eq!(job.windows().late(), late);
    // A step with nothing to read writes nothing and tells the sink
    // nothing.
    let files = |d: &TempDir| -> Vec<Vec<u8>> {
        ["checkpoint", "plan"]
            .iter()
            .map(|f| d.disk().read_all(&format!("jobs/counts/{f}")).unwrap())
            .collect()
    };
    let before = files(&dir);
    assert_eq!(job.step(&topic, &mut sink).unwrap(), 0);
    assert_eq!(files(&dir), before);
    assert_eq!(sink.calls, steps);
}

#[test]
fn a_job_opened_again_after_each_step_goes_on_where_it_was() {
    let dir = TempDir::new("reopen");
    produce(dir.disk(), 150, 3);
    let (want, _) = expected(dir.disk(), 5);
    let topic = Topic::open(dir.disk(), "checkins", topic_config()).unwrap();
    let mut sink = Table::default();
    loop {
        let mut job = Job::open(dir.disk(), "jobs/counts", &topic, config(5)).unwrap();
        let number = job.checkpoint();
        if job.step(&topic, &mut sink).unwrap() == 0 {
            break;
        }
        assert_eq!(job.checkpoint(), number + 1);
    }
    check(&sink, &want, "opened again before every step");
}

#[test]
fn a_new_job_starts_at_each_partitions_start_offset() {
    let dir = TempDir::new("start");
    produce(dir.disk(), 200, 4);
    let mut topic = Topic::open(dir.disk(), "checkins", topic_config()).unwrap();
    for p in 0..3 {
        topic.log_mut(p).delete_old(0, None, Some(1)).unwrap();
    }
    let starts: Vec<u64> = (0..3).map(|p| topic.log(p).start_offset()).collect();
    assert!(starts.iter().all(|&s| s > 0));
    let mut job = Job::open(dir.disk(), "jobs/late", &topic, config(1_000)).unwrap();
    assert_eq!(job.offsets(), starts);
    let mut sink = Table::default();
    let n = job.step(&topic, &mut sink).unwrap();
    let left: u64 = (0..3)
        .map(|p| topic.log(p).next_offset() - starts[p as usize])
        .sum();
    assert_eq!(n as u64, left);
}

#[test]
fn a_stop_at_any_call_to_the_storage_changes_no_total() {
    let dir = TempDir::new("count-calls");
    produce(dir.disk(), 90, 5);
    let (want, _) = expected(dir.disk(), 6);
    let counter = Stopping::new(dir.disk(), 0);
    run(counter.clone(), 6, &mut Table::default()).unwrap();
    let calls = counter.calls();
    assert!(calls > 20);
    drop(dir);
    for stop_at in 1..=calls {
        let dir = TempDir::new("stop");
        produce(dir.disk(), 90, 5);
        let mut sink = Table::default();
        let stopping = Stopping::new(dir.disk(), stop_at);
        assert!(
            run(stopping.clone(), 6, &mut sink).is_err(),
            "a run of {calls} calls stopped at call {stop_at} must fail"
        );
        assert!(stopping.stopped());
        // Opened again on the same files, and run to the end.
        let job = run(dir.disk(), 6, &mut sink)
            .unwrap_or_else(|e| panic!("opened again after a stop at call {stop_at}: {e}"));
        check(
            &sink,
            &want,
            &format!("a stop at call {stop_at} of {calls}"),
        );
        assert_eq!(job.checkpoint(), want.len() as u64);
        assert_eq!(
            dir.disk().list("jobs/counts").unwrap(),
            ["checkpoint", "plan"],
            "a stop at call {stop_at}: the folder at the end"
        );
    }
}

#[test]
fn a_sink_that_fails_before_or_after_taking_changes_no_total() {
    let dir = TempDir::new("sink");
    produce(dir.disk(), 90, 6);
    let (want, _) = expected(dir.disk(), 6);
    drop(dir);
    for after in [false, true] {
        for call in 1..=want.len() as u64 {
            let dir = TempDir::new("sink-fails");
            produce(dir.disk(), 90, 6);
            let mut sink = Table {
                fail_at: Some((call, after)),
                ..Table::default()
            };
            match run(dir.disk(), 6, &mut sink) {
                Err(Error::Io(_)) => {}
                Err(other) => panic!("a failing sink stops the job with Error::Io: {other}"),
                Ok(_) => panic!("the sink failed at call {call}, and the job went on"),
            }
            run(dir.disk(), 6, &mut sink).unwrap();
            let what = format!("the sink failing at call {call}, after taking: {after}");
            check(&sink, &want, &what);
            assert_eq!(sink.refused, u64::from(after), "{what}: refused");
        }
    }
}

#[test]
fn a_batch_run_again_reads_what_its_plan_says_though_more_has_come() {
    // Records that will come after the stop: one far in the future at
    // each station, which closes every window once every partition has
    // one.
    let later: Vec<Record> = (0..12)
        .map(|s| Record::new(1_896_626_800_000, format!("station-{s:03}"), "later"))
        .collect();
    let max = 70;
    // Without a stop: to the end, then the later records, then to the end.
    let check = TempDir::new("plan-check");
    produce(check.disk(), 600, 7);
    let mut topic = Topic::open(check.disk(), "checkins", topic_config()).unwrap();
    // The data is such that the last step of the first part leaves room
    // in every partition, and the later records reach every partition: a
    // step planned again after they came would take them.
    for p in 0..3 {
        assert!(
            !topic.log(p).next_offset().is_multiple_of(max as u64),
            "partition {p}"
        );
    }
    let placed: std::collections::BTreeSet<u32> = topic
        .send(later.clone())
        .unwrap()
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    assert_eq!(placed.len(), 3);
    close(topic);
    let dir = TempDir::new("plan-a");
    produce(dir.disk(), 600, 7);
    let mut whole = Table::default();
    let steps = run(dir.disk(), max, &mut whole).unwrap().checkpoint();
    Topic::open(dir.disk(), "checkins", topic_config())
        .unwrap()
        .send(later.clone())
        .unwrap();
    run(dir.disk(), max, &mut whole).unwrap();
    assert!(whole.taken[&steps].len() < whole.taken[&(steps + 1)].len());
    // The last step of the first part stops after the sink took it.
    let dir = TempDir::new("plan-b");
    produce(dir.disk(), 600, 7);
    let mut stopped = Table {
        fail_at: Some((steps, true)),
        ..Table::default()
    };
    assert!(run(dir.disk(), max, &mut stopped).is_err());
    Topic::open(dir.disk(), "checkins", topic_config())
        .unwrap()
        .send(later)
        .unwrap();
    run(dir.disk(), max, &mut stopped).unwrap();
    assert_eq!(stopped.refused, 1);
    assert_eq!(
        stopped.taken, whole.taken,
        "the batch run again is the batch of its plan, not of what the log holds now"
    );
}
