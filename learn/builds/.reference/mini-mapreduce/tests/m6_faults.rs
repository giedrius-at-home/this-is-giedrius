//! Milestone 6: a worker lost before, after and during the shuffle.
//!
//! Run with `cargo test --test m6_faults`.
//!
//! Each test stops a worker through its handle at an exact moment of
//! the job: inside the driver's own call of the event function, so the
//! moment is the same on every run however fast the machine is. Then it
//! checks three things: the output is byte for byte the one without the
//! loss; exactly the map outputs the worker held were made again, each
//! once; and no reduce task started while a map output was missing.

mod common;

use std::collections::BTreeSet;
use std::time::Duration;

use common::{Cluster, cluster, keyed, ordered, registry, text, within, word_count};
use mini_mapreduce::{DriverConfig, Event, Job, JobError, Output, TaskId, run_local};

/// The job of most tests: its output keeps the order of every value, so a
/// rerun that sent a record elsewhere, or a merge that took the blocks in
/// another order, would show.
fn job() -> Job {
    ordered(keyed(6, 60, 20, 11), 6)
}

/// What happened in one run: the result, the events, and which workers
/// were stopped.
struct Trace {
    result: Result<Output, JobError>,
    events: Vec<Event>,
    stopped: Vec<u32>,
}

/// Runs `job` and calls `when` with each event and those before it,
/// until it names workers: those are stopped there, killed or (with
/// `hang`) made to stop answering, and `when` is not asked again.
fn run_and_stop(
    cluster: &Cluster,
    job: &Job,
    hang: bool,
    when: impl Fn(&Event, &[Event]) -> Vec<u32>,
) -> Trace {
    let mut events: Vec<Event> = Vec::new();
    let mut stopped: Vec<u32> = Vec::new();
    let result = cluster.driver.run(job, &mut |event| {
        if stopped.is_empty() {
            for worker in when(event, &events) {
                stopped.push(worker);
                let handle = &cluster.workers[worker as usize];
                if hang { handle.hang() } else { handle.kill() }
            }
        }
        events.push(event.clone());
    });
    Trace {
        result,
        events,
        stopped,
    }
}

/// The worker that holds map task `task`'s output, from the events so far.
fn holder(events: &[Event], task: u32) -> Option<u32> {
    events.iter().rev().find_map(|e| match e {
        Event::MapDone { task: t, worker } if *t == task => Some(*worker),
        _ => None,
    })
}

/// The checks every loss must pass.
#[track_caller]
fn check(trace: &Trace, job: &Job, what: &str) {
    let want = run_local(job, &registry()).unwrap();
    let output = trace.result.as_ref().unwrap_or_else(|e| {
        panic!(
            "{what}: the job must survive the loss, and failed: {e}\n{:#?}",
            trace.events
        )
    });
    assert_eq!(
        output.partitions, want.partitions,
        "{what}: the output differs from the one without a loss"
    );

    let events = &trace.events;
    let lost: BTreeSet<u32> = trace.stopped.iter().copied().collect();
    assert!(!lost.is_empty(), "{what}: the test stopped no worker");
    let survivor = |w: &u32| !lost.contains(w);

    // The driver noticed each stopped worker, once, and no other.
    let noticed: Vec<u32> = events
        .iter()
        .filter_map(|e| match e {
            Event::WorkerLost { worker } => Some(*worker),
            _ => None,
        })
        .collect();
    assert_eq!(
        noticed.iter().copied().collect::<BTreeSet<_>>(),
        lost,
        "{what}: the workers the driver lost"
    );
    assert_eq!(noticed.len(), lost.len(), "{what}: a worker is lost once");

    // Exactly the outputs the stopped workers held when the driver lost
    // them were forgotten. (An answer a worker sent just before it was
    // stopped may still arrive after, so the moment that counts is the
    // driver's.)
    let mut held = BTreeSet::new();
    for &worker in &lost {
        let at = events
            .iter()
            .position(|e| *e == Event::WorkerLost { worker })
            .expect("the worker was lost");
        for task in 0..job.splits.len() as u32 {
            if holder(&events[..at], task) == Some(worker) {
                held.insert(task);
            }
        }
    }
    let forgotten: BTreeSet<u32> = events
        .iter()
        .filter_map(|e| match e {
            Event::MapOutputLost { task, worker } => {
                assert!(
                    lost.contains(worker),
                    "{what}: {e:?} is on a worker that was not stopped"
                );
                Some(*task)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        forgotten, held,
        "{what}: the map outputs lost are those the stopped workers held"
    );

    // On the survivors every map task ran exactly once: the lost outputs
    // were made again, each once, and nothing else was.
    for task in 0..job.splits.len() as u32 {
        let started = events
            .iter()
            .filter(|e| matches!(e, Event::MapStarted { task: t, worker } if *t == task && survivor(worker)))
            .count();
        let done = events
            .iter()
            .filter(|e| matches!(e, Event::MapDone { task: t, worker } if *t == task && survivor(worker)))
            .count();
        assert_eq!(
            (started, done),
            (1, 1),
            "{what}: map task {task} must run once on the surviving workers, and ran {started} times\n{events:#?}"
        );
    }
    for partition in 0..job.partitions {
        let done = events
            .iter()
            .filter(|e| matches!(e, Event::ReduceDone { partition: p, .. } if *p == partition))
            .count();
        assert_eq!(
            done, 1,
            "{what}: reduce task {partition} finished {done} times"
        );
    }
    // Once lost, a worker is sent nothing, and its map outputs are not
    // taken.
    for (i, event) in events.iter().enumerate() {
        if let Event::MapStarted { worker, .. }
        | Event::ReduceStarted { worker, .. }
        | Event::MapDone { worker, .. } = event
        {
            let after = events[..i].contains(&Event::WorkerLost { worker: *worker });
            assert!(!after, "{what}: {event:?} after the worker was lost");
        }
    }

    // The shuffle is a barrier: between a lost output and the next time
    // the map stage is done, no reduce task starts.
    let mut missing = false;
    for event in events {
        match event {
            Event::MapOutputLost { .. } => missing = true,
            Event::MapStageDone => missing = false,
            Event::ReduceStarted { .. } => {
                assert!(
                    !missing,
                    "{what}: {event:?} while a map output was missing\n{events:#?}"
                )
            }
            _ => {}
        }
    }
    assert_eq!(
        output.stats.map_runs as usize,
        events
            .iter()
            .filter(|e| matches!(e, Event::MapStarted { .. }))
            .count(),
        "{what}: map_runs counts every attempt"
    );
}

#[test]
fn a_worker_lost_during_the_map_stage() {
    within(60, "a loss during the map stage", || {
        let cluster = cluster(3, DriverConfig::default());
        let job = job();
        // At the first map task to finish: its worker holds one output, and
        // most of the stage is still to run.
        let trace = run_and_stop(&cluster, &job, false, |event, _| match event {
            Event::MapDone { worker, .. } => vec![*worker],
            _ => vec![],
        });
        check(&trace, &job, "killed at the first MapDone");
    });
}

#[test]
fn a_worker_lost_between_the_stages() {
    within(60, "a loss after the map stage", || {
        let cluster = cluster(3, DriverConfig::default());
        let job = job();
        let trace = run_and_stop(&cluster, &job, false, |event, before| match event {
            Event::MapStageDone => vec![holder(before, 0).unwrap()],
            _ => vec![],
        });
        check(&trace, &job, "killed when the map stage was done");
        assert!(
            trace
                .events
                .iter()
                .filter(|e| matches!(e, Event::MapStageDone))
                .count()
                >= 2,
            "the map stage is done again once the lost outputs are made again"
        );
    });
}

#[test]
fn a_worker_lost_during_the_reduce_stage() {
    within(60, "a loss during the reduce stage", || {
        let cluster = cluster(3, DriverConfig::default());
        let job = job();
        let trace = run_and_stop(&cluster, &job, false, |event, before| match event {
            Event::ReduceDone { .. } => vec![holder(before, 0).unwrap()],
            _ => vec![],
        });
        check(&trace, &job, "killed at the first ReduceDone");
    });
}

#[test]
fn a_worker_that_stops_answering_is_lost_after_the_deadline() {
    within(90, "a worker that hangs", || {
        let config = DriverConfig {
            deadline: Duration::from_secs(2),
            ..DriverConfig::default()
        };
        let cluster = cluster(3, config);
        let job = job();
        let trace = run_and_stop(&cluster, &job, true, |event, before| match event {
            Event::MapStageDone => vec![holder(before, 0).unwrap()],
            _ => vec![],
        });
        check(&trace, &job, "hung when the map stage was done");
    });
}

#[test]
fn two_workers_of_three_lost_and_a_combiner() {
    within(60, "two losses", || {
        let cluster = cluster(3, DriverConfig::default());
        let job = word_count(text(6, 25, 3), 4, true);
        let trace = run_and_stop(&cluster, &job, false, |event, before| match event {
            Event::MapStageDone => {
                let first = holder(before, 0).unwrap();
                let second = (0..6)
                    .filter_map(|t| holder(before, t))
                    .find(|w| *w != first);
                std::iter::once(first).chain(second).collect()
            }
            _ => vec![],
        });
        assert_eq!(
            trace.stopped.len(),
            2,
            "two different workers held map outputs"
        );
        check(&trace, &job, "two killed when the map stage was done");
    });
}

#[test]
fn a_lost_worker_stays_lost_for_the_next_job() {
    within(60, "a job after a loss", || {
        let cluster = cluster(3, DriverConfig::default());
        cluster.workers[1].kill();
        let job = job();
        // The driver finds out when it first sends worker 1 a task.
        let trace = run_and_stop(&cluster, &job, false, |_, _| vec![1]);
        check(&trace, &job, "killed before the job");
        let mut events = Vec::new();
        let again = cluster
            .driver
            .run(&job, &mut |e| events.push(e.clone()))
            .expect("the next job runs");
        assert_eq!(
            again.partitions,
            run_local(&job, &registry()).unwrap().partitions
        );
        assert!(
            events.iter().all(|e| !matches!(
                e,
                Event::MapStarted { worker: 1, .. } | Event::ReduceStarted { worker: 1, .. }
            )),
            "a lost worker is sent nothing again: {events:#?}"
        );
        assert_eq!(
            cluster.driver.workers().len(),
            2,
            "the driver lists the workers that are not lost"
        );
    });
}

#[test]
fn with_every_worker_gone_the_job_fails() {
    within(60, "a job with no workers left", || {
        let pair = cluster(2, DriverConfig::default());
        let trace = run_and_stop(&pair, &job(), false, |event, _| match event {
            Event::MapStageDone => vec![0, 1],
            _ => vec![],
        });
        assert_eq!(trace.result.unwrap_err(), JobError::NoWorkers);

        let alone = cluster(1, DriverConfig::default());
        let trace = run_and_stop(&alone, &job(), false, |event, _| match event {
            Event::MapDone { .. } => vec![0],
            _ => vec![],
        });
        assert_eq!(trace.result.unwrap_err(), JobError::NoWorkers);
    });
}

#[test]
fn a_task_that_always_fails_fails_the_job_after_its_attempts() {
    within(60, "a task that fails", || {
        let config = DriverConfig {
            max_attempts: 3,
            ..DriverConfig::default()
        };
        let cluster = cluster(3, config);
        let mut failing_map = job();
        failing_map.splits[2].map = "fail".to_owned();
        let trace = run_and_stop(&cluster, &failing_map, false, |_, _| vec![]);
        match &trace.result {
            Err(JobError::TaskFailed {
                task: TaskId::Map(2),
                attempts: 3,
                reason,
            }) => assert!(reason.contains("a planned failure"), "{reason}"),
            other => panic!("expected map task 2 to fail 3 times, got {other:?}"),
        }
        let started = trace
            .events
            .iter()
            .filter(|e| matches!(e, Event::MapStarted { task: 2, .. }))
            .count();
        assert_eq!(started, 3, "map task 2 was tried 3 times");
        assert!(
            trace
                .events
                .iter()
                .all(|e| !matches!(e, Event::WorkerLost { .. })),
            "a function that fails says nothing about its worker"
        );

        let failing_reduce = Job {
            reduce: "fail".to_owned(),
            ..job()
        };
        let trace = run_and_stop(&cluster, &failing_reduce, false, |_, _| vec![]);
        assert!(
            matches!(
                trace.result,
                Err(JobError::TaskFailed {
                    task: TaskId::Reduce(_),
                    attempts: 3,
                    ..
                })
            ),
            "got {:?}",
            trace.result
        );
    });
}
