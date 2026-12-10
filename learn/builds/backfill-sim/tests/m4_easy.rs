//! Milestone 4: EASY backfill, on the chart of *Priority, fair share and
//! backfill* (figure `bf-chart`, goal `easyonly`).
//!
//! Only N7 and N8 are free at minute 0. J1, the head, needs 7 nodes and
//! gets a reservation at minute 150. Under EASY no one else gets one, so
//! J5 may start now on N7 and N8 if it ends by 150; under Slurm's default
//! J3 holds N7 and N8 from minute 90 and J5 must end by then.

mod common;

use backfill::{Cluster, Config, Job, Partition, Policy};
use common::*;

/// Whether J5, of `nodes` nodes and a limit of `limit` seconds, starts at
/// minute 0 under `policy`.
fn j5_starts_now(policy: Policy, nodes: u32, limit: u64) -> bool {
    let mut sim = chart_to_limits(Config::exact(policy), nodes, limit);
    sim.run_until(0);
    sim.job(J5).unwrap().start == Some(0)
}

#[test]
fn the_head_job_gets_the_only_reservation() {
    let mut sim = chart_to_limits(Config::exact(Policy::Easy), 2, 200 * MIN);
    sim.run_until(0);
    for id in [A, B, C] {
        assert_eq!(sim.job(id).unwrap().start, Some(0));
    }
    let j1 = sim.job(J1).unwrap();
    assert_eq!(j1.planned, Some(150 * MIN));
    assert_eq!(j1.planned_nodes, [0, 1, 2, 3, 4, 6, 7]);
    for id in [J2, J3, J4, J5] {
        assert_eq!(
            sim.job(id).unwrap().planned,
            None,
            "under EASY job {id} holds no reservation"
        );
    }
}

#[test]
fn a_job_backfills_under_easy_if_it_ends_by_the_head_jobs_reservation() {
    // The lesson's answer: any limit from 91 to 150 minutes, on 1 or 2
    // nodes, backfills under EASY and not under Slurm's default.
    for nodes in [1, 2] {
        for minutes in [91, 120, 150] {
            assert!(
                j5_starts_now(Policy::Easy, nodes, minutes * MIN),
                "{nodes} nodes for {minutes} minutes ends by 150: it starts"
            );
            assert!(
                !j5_starts_now(Policy::Replan, nodes, minutes * MIN),
                "Slurm's default reserves N7 and N8 for J3 at 90: {minutes} minutes must wait"
            );
        }
    }
}

#[test]
fn one_second_past_the_reservation_is_too_long() {
    // Ending at 150:00 is allowed (half-open); 150:01 would delay J1.
    assert!(j5_starts_now(Policy::Easy, 2, 150 * MIN));
    assert!(
        !j5_starts_now(Policy::Easy, 2, 150 * MIN + 1),
        "a job that would delay the head job's reservation by one second must not start"
    );
    assert!(
        !j5_starts_now(Policy::Easy, 3, 10 * MIN),
        "3 nodes are not free"
    );
}

#[test]
fn easy_may_delay_the_second_job_in_the_queue() {
    // The classic case. With J5 (2 nodes, 120 minutes) backfilled at 0 on
    // N7 and N8, J3 cannot use the hole A leaves at 90 (N7 and N8 are busy
    // until 120 and J1 holds them from 150): it waits until J1 ends, 270.
    // Under Slurm's default J3 holds that hole and starts at 90, and J5
    // waits. J1 starts at 150 under both: EASY protects only the head.
    let easy = run_all_chart(Policy::Easy);
    let slurm = run_all_chart(Policy::Replan);
    assert_eq!(started(&easy, J5), 0);
    assert_eq!(started(&easy, J1), 150 * MIN);
    assert_eq!(
        started(&easy, J3),
        270 * MIN,
        "EASY delayed J3 from 90 to 270"
    );
    assert_eq!(started(&slurm, J3), 90 * MIN);
    assert_eq!(started(&slurm, J1), 150 * MIN);
    assert!(started(&slurm, J5) > 0);
    check_capacity(&easy);
    check_capacity(&slurm);
}

fn run_all_chart(policy: Policy) -> backfill::Sim {
    let mut sim = chart_to_limits(Config::exact(policy), 2, 120 * MIN);
    sim.run();
    sim
}

#[test]
fn easy_lets_a_short_job_pass_the_blocked_head() {
    // The case FCFS gets wrong (milestone 1): job 3 needs one node for 10 s
    // and ends long before job 2's reservation at 1000.
    let jobs = vec![
        Job::new(1, 0, 2, 1000, 1000),
        Job::new(2, 1, 4, 100, 100),
        Job::new(3, 2, 1, 10, 10),
    ];
    let sim = run_all(
        Cluster::uniform(4, 1, 0, 0),
        Config::exact(Policy::Easy),
        jobs,
    );
    assert_eq!(started(&sim, 3), 2);
    assert_eq!(started(&sim, 2), 1000);
}

#[test]
fn easy_reserves_for_the_head_of_each_partition() {
    // Two partitions of two nodes, each full until 100; each has a blocked
    // head job and a second job behind it.
    let cluster = Cluster::uniform(4, 1, 0, 0)
        .partition(Partition::new("left", vec![0, 1]))
        .partition(Partition::new("right", vec![2, 3]));
    let mut jobs = Vec::new();
    for (k, part) in ["left", "right"].into_iter().enumerate() {
        let base = 10 * k as u64;
        jobs.push(Job::new(base + 1, 0, 2, 100, 100).partition(part));
        jobs.push(Job::new(base + 2, 1, 2, 50, 50).partition(part));
        jobs.push(Job::new(base + 3, 2, 1, 50, 50).partition(part));
    }
    let mut sim = sim_with(cluster, Config::exact(Policy::Easy), jobs);
    sim.run_until(2);
    for base in [0, 10] {
        assert_eq!(
            sim.job(base + 2).unwrap().planned,
            Some(100),
            "each partition's head"
        );
        assert_eq!(sim.job(base + 3).unwrap().planned, None);
    }
}

#[test]
fn a_pass_tests_no_more_than_bf_max_job_test_jobs() {
    // At minute 0 the queue is A, B, C, J1 to J5: J5 is the eighth. With a
    // depth of 7 it is not tested and cannot backfill; with 8 it is.
    let depth = |d: usize| {
        let config = backfill::Config {
            bf_max_job_test: d,
            ..Config::exact(Policy::Easy)
        };
        let mut sim = chart_to_limits(config, 2, 100 * MIN);
        sim.run_until(0);
        sim.job(J5).unwrap().start
    };
    assert_eq!(depth(8), Some(0));
    assert_eq!(depth(7), None);
}

#[test]
fn no_backfilled_job_ever_delays_the_head_jobs_reservation() {
    // With equal priorities the head stays the head until it starts, so
    // under EASY it never starts later than the first reservation it got.
    for seed in 1..=6 {
        let sim = run_all(
            Cluster::uniform(6, 1, 0, 0),
            Config::exact(Policy::Easy),
            random_jobs(seed, 120, 6),
        );
        assert!(all_ended(&sim), "seed {seed}");
        let mut planned = 0;
        for r in sim.records() {
            if let Some(first) = r.first_planned {
                planned += 1;
                assert!(
                    r.start.unwrap() <= first,
                    "seed {seed}: job {} reserved at {first} started at {:?}",
                    r.job.id,
                    r.start
                );
            }
        }
        assert!(
            planned > 10,
            "seed {seed}: the workload is busy enough to plan"
        );
        check_capacity(&sim);
    }
}

#[test]
fn the_heads_reservation_names_its_nodes_and_a_job_may_run_long_on_the_others() {
    // Job 1 holds nodes 0 and 1 until 100. Job 2 needs 3 nodes: planned
    // at 100 on 0, 1 and 2. Node 3 is not in its reservation, so job 3
    // (1 node, 1000 s) starts now on it, though it ends long after 100.
    let sim = run_all(
        Cluster::uniform(4, 1, 0, 0),
        Config::exact(Policy::Easy),
        vec![
            Job::new(1, 0, 2, 100, 100),
            Job::new(2, 0, 3, 50, 50),
            Job::new(3, 0, 1, 1000, 1000),
        ],
    );
    assert_eq!(started(&sim, 3), 0);
    assert_eq!(sim.job(3).unwrap().nodes, [3]);
    assert_eq!(started(&sim, 2), 100);
}

#[test]
fn a_head_beyond_bf_window_still_takes_its_partitions_only_reservation() {
    // bf_window = 60 minutes. Jobs 1 and 2 start; job 3 needs both nodes,
    // free at minute 100, past the window: no reservation. It is still
    // the partition's first job that cannot start, so job 4 gets none
    // either, though it could start at minute 30.
    let config = Config {
        bf_window: 60,
        ..Config::exact(Policy::Easy)
    };
    let mut sim = sim_with(
        Cluster::uniform(2, 1, 0, 0),
        config,
        vec![
            Job::new(1, 0, 1, 100 * MIN, 100 * MIN),
            Job::new(2, 0, 1, 30 * MIN, 30 * MIN),
            Job::new(3, 0, 2, 10 * MIN, 10 * MIN),
            Job::new(4, 0, 1, 200 * MIN, 200 * MIN),
        ],
    );
    sim.run_until(0);
    assert_eq!(
        sim.job(3).unwrap().planned,
        None,
        "100 min is past the window"
    );
    assert_eq!(
        sim.job(4).unwrap().planned,
        None,
        "only the head may hold one"
    );
}
