//! Milestone 5: a driver and workers on the network.
//!
//! Run with `cargo test --test m5_network`.
//!
//! The workers run as threads of the test process: the same code a
//! worker process runs, on 127.0.0.1, with ports the system chooses. No
//! test sleeps to wait for something, and none looks at a clock to
//! decide whether it passes; each runs under a time limit, so that a
//! driver or a worker that waits for ever fails the test instead of
//! hanging it.

mod common;

use std::collections::HashMap;
use std::net::TcpStream;
use std::time::Duration;

use common::{Cluster, cluster, keyed, ordered, registry, text, within, word_count};
use mini_mapreduce::{
    DriverConfig, Event, Job, JobError, Message, Record, Split, read_block, read_message,
    run_local, write_message,
};

fn records(pairs: &[(&str, &str)]) -> Vec<Record> {
    pairs.iter().map(|(k, v)| Record::new(*k, *v)).collect()
}

fn jobs() -> Vec<(String, Job)> {
    let mut jobs = Vec::new();
    for partitions in [1, 3, 8] {
        jobs.push((
            format!("word count, {partitions} partitions"),
            word_count(text(5, 30, u64::from(partitions)), partitions, false),
        ));
        jobs.push((
            format!("word count with a combiner, {partitions} partitions"),
            word_count(text(5, 30, u64::from(partitions)), partitions, true),
        ));
        jobs.push((
            format!("keyed and concat, {partitions} partitions"),
            ordered(keyed(7, 40, 15, u64::from(partitions)), partitions),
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

/// Runs `job` and answers its output and every event, in order.
fn run(cluster: &Cluster, job: &Job) -> (Result<mini_mapreduce::Output, JobError>, Vec<Event>) {
    let mut events = Vec::new();
    let result = cluster
        .driver
        .run(job, &mut |event| events.push(event.clone()));
    (result, events)
}

#[test]
fn workers_register_and_are_numbered_in_order() {
    within(30, "three workers registering", || {
        let cluster = cluster(3, DriverConfig::default());
        let listed = cluster.driver.workers();
        assert_eq!(listed.len(), 3);
        for (n, (id, addr)) in listed.iter().enumerate() {
            assert_eq!(*id, n as u32);
            assert_eq!(
                *addr,
                cluster.workers[n].addr().to_string(),
                "the address the worker gave"
            );
        }
        assert_eq!(
            cluster
                .driver
                .wait_for_workers(4, Duration::from_millis(200)),
            Err(JobError::NoWorkers),
            "a fourth worker never comes"
        );
    });
}

#[test]
fn a_job_on_the_network_gives_exactly_the_output_in_memory() {
    within(120, "jobs on three workers", || {
        let cluster = cluster(3, DriverConfig::default());
        let registry = registry();
        for (what, job) in jobs() {
            let want = run_local(&job, &registry).expect("the job runs in memory");
            for budget in [u64::MAX, 300] {
                let job = Job {
                    budget,
                    ..job.clone()
                };
                let (got, _) = run(&cluster, &job);
                let got = got.unwrap_or_else(|e| panic!("{what}, a budget of {budget}: {e}"));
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
                        "{what}: the blocks"
                    );
                }
                assert_eq!(
                    (got.stats.map_runs, got.stats.reduce_runs),
                    (job.splits.len() as u32, job.partitions),
                    "{what}: one run of each task"
                );
            }
        }
    });
}

#[test]
fn one_worker_is_enough() {
    within(60, "a job on one worker", || {
        let cluster = cluster(1, DriverConfig::default());
        let job = ordered(keyed(4, 30, 10, 1), 3);
        let (got, _) = run(&cluster, &job);
        assert_eq!(
            got.expect("the job runs").partitions,
            run_local(&job, &registry()).unwrap().partitions
        );
    });
}

#[test]
fn the_events_tell_the_two_stages_in_order() {
    within(60, "a job on three workers", || {
        let cluster = cluster(3, DriverConfig::default());
        let job = ordered(keyed(9, 20, 10, 4), 5);
        let (got, events) = run(&cluster, &job);
        got.expect("the job runs");

        let count = |want: &dyn Fn(&Event) -> bool| events.iter().filter(|e| want(e)).count();
        for task in 0..9 {
            assert_eq!(
                count(&|e| matches!(e, Event::MapStarted { task: t, .. } if *t == task)),
                1,
                "map task {task} starts once"
            );
            assert_eq!(
                count(&|e| matches!(e, Event::MapDone { task: t, .. } if *t == task)),
                1,
                "map task {task} ends once"
            );
        }
        for partition in 0..5 {
            assert_eq!(
                count(
                    &|e| matches!(e, Event::ReduceStarted { partition: p, .. } if *p == partition)
                ),
                1,
                "reduce task {partition} starts once"
            );
            assert_eq!(
                count(&|e| matches!(e, Event::ReduceDone { partition: p, .. } if *p == partition)),
                1,
                "reduce task {partition} ends once"
            );
        }
        assert_eq!(count(&|e| matches!(e, Event::MapStageDone)), 1);
        assert_eq!(
            events.len(),
            9 * 2 + 5 * 2 + 1,
            "nothing failed and nothing was lost: {events:#?}"
        );

        // The shuffle is a barrier: every map task ends before the stage is
        // done, and every reduce task starts after it.
        let stage = events
            .iter()
            .position(|e| *e == Event::MapStageDone)
            .unwrap();
        for (at, event) in events.iter().enumerate() {
            match event {
                Event::MapStarted { .. } | Event::MapDone { .. } => {
                    assert!(at < stage, "{event:?} after the map stage")
                }
                Event::ReduceStarted { .. } | Event::ReduceDone { .. } => {
                    assert!(at > stage, "{event:?} before the map stage was done")
                }
                _ => {}
            }
        }

        // One task at a time on a worker, and every worker has work.
        let mut running: HashMap<u32, &Event> = HashMap::new();
        for event in &events {
            match event {
                Event::MapStarted { worker, .. } | Event::ReduceStarted { worker, .. } => {
                    if let Some(other) = running.insert(*worker, event) {
                        panic!("worker {worker} was sent {event:?} while it ran {other:?}");
                    }
                }
                Event::MapDone { worker, .. } | Event::ReduceDone { worker, .. } => {
                    assert!(
                        running.remove(worker).is_some(),
                        "{event:?} ends a task that was not started"
                    );
                }
                _ => {}
            }
        }
        for worker in 0..3 {
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, Event::MapStarted { worker: w, .. } if *w == worker)),
                "the driver sends a task to every idle worker, and worker {worker} got none"
            );
        }
    });
}

#[test]
fn a_driver_runs_one_job_after_another() {
    within(60, "three jobs on two workers", || {
        let cluster = cluster(2, DriverConfig::default());
        let registry = registry();
        for seed in 1..=3 {
            let job = word_count(text(3, 20, seed), 4, seed % 2 == 0);
            let (got, _) = run(&cluster, &job);
            assert_eq!(
                got.expect("the job runs").partitions,
                run_local(&job, &registry).unwrap().partitions
            );
        }
    });
}

#[test]
fn a_job_that_names_an_unknown_function_sends_nothing() {
    within(30, "a job that cannot run", || {
        let cluster = cluster(2, DriverConfig::default());
        let job = Job {
            reduce: "nope".to_owned(),
            ..word_count(text(3, 5, 1), 2, false)
        };
        let (got, events) = run(&cluster, &job);
        assert_eq!(
            got.unwrap_err(),
            JobError::UnknownFunction("nope".to_owned())
        );
        assert!(events.is_empty(), "no task was sent: {events:?}");
    });
}

#[test]
fn a_worker_serves_its_blocks_to_anyone_who_asks() {
    within(60, "fetching blocks by hand", || {
        let cluster = cluster(2, DriverConfig::default());
        let job = ordered(keyed(4, 30, 10, 6), 3);
        let (got, events) = run(&cluster, &job);
        got.expect("the job runs");
        let (task, worker) = events
            .iter()
            .find_map(|e| match e {
                Event::MapDone { task, worker } => Some((*task, *worker)),
                _ => None,
            })
            .unwrap();

        // The driver's first job is shuffle 0.
        let dir = cluster.dir.path().join(format!("worker-{worker}"));
        let mut stream = TcpStream::connect(cluster.workers[worker as usize].addr())
            .expect("the worker listens");
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        for partition in 0..3 {
            let fetch = Message::Fetch {
                shuffle: 0,
                map: task,
                partition,
            };
            write_message(&mut stream, &fetch).unwrap();
            let want =
                read_block(&dir, 0, task, partition).expect("the block is on the worker's disk");
            assert_eq!(
                read_message(&mut stream).expect("an answer"),
                Message::Block { bytes: want },
                "block {partition} of map task {task}, asked for on one connection after the other"
            );
        }
        write_message(
            &mut stream,
            &Message::Fetch {
                shuffle: 7,
                map: task,
                partition: 0,
            },
        )
        .unwrap();
        assert!(
            matches!(read_message(&mut stream), Ok(Message::NoBlock { .. })),
            "a block of a shuffle that never ran is not there"
        );
        write_message(&mut stream, &Message::Registered { worker: 9 }).unwrap();
        assert!(
            matches!(read_message(&mut stream), Ok(Message::TaskFailed { .. })),
            "a request a worker does not serve is answered with TaskFailed"
        );
    });
}
