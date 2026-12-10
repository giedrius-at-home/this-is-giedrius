//! Milestone 5: conservative backfill, Slurm's replanning, and the four
//! `SchedulerParameters` that bound a pass: `bf_window`, `bf_resolution`,
//! `bf_max_job_test` (milestone 4) and `bf_interval`.

mod common;

use backfill::{Cluster, Config, Job, Partition, Policy, PriorityConfig, Sim, Weights};
use common::*;

/// The plan at minute 0, (start in minutes, nodes), for J1 to J4.
fn plan_at_zero(policy: Policy) -> Vec<(u64, Vec<usize>)> {
    let mut sim = chart_to_limits(Config::exact(policy), 2, 200 * MIN);
    sim.run_until(0);
    [J1, J2, J3, J4]
        .iter()
        .map(|&id| {
            let r = sim.job(id).unwrap();
            (
                r.planned.expect("every job holds a reservation") / MIN,
                r.planned_nodes.clone(),
            )
        })
        .collect()
}

#[test]
fn every_job_gets_a_reservation_in_queue_order() {
    // The lesson's chart: J1 at 150 on all but N6; J2 at 270 on N1 to N3;
    // J3 at 90 on N1 to N3, N7 and N8, the hole A leaves before J1; J4 at
    // 270 on N4 and N5.
    let lesson = vec![
        (150, vec![0, 1, 2, 3, 4, 6, 7]),
        (270, vec![0, 1, 2]),
        (90, vec![0, 1, 2, 6, 7]),
        (270, vec![3, 4]),
    ];
    assert_eq!(plan_at_zero(Policy::Conservative), lesson);
    assert_eq!(plan_at_zero(Policy::Replan), lesson);
}

#[test]
fn a_job_backfills_only_if_it_delays_no_reservation() {
    // The lesson's `toolong`: J5 on 2 nodes for 90 minutes ends as J3
    // begins and starts now; for 91 it waits for minute 270, and on 1 node
    // for 240, when C's limit ends.
    for policy in [Policy::Conservative, Policy::Replan] {
        let planned = |nodes, limit| {
            let mut sim = chart_to_limits(Config::exact(policy), nodes, limit);
            sim.run_until(0);
            let r = sim.job(J5).unwrap();
            r.start.or(r.planned).unwrap()
        };
        assert_eq!(planned(2, 90 * MIN), 0, "{policy:?}");
        assert_eq!(planned(2, 90 * MIN + 1), 270 * MIN, "{policy:?}");
        assert_eq!(planned(1, 90 * MIN + 1), 240 * MIN, "{policy:?}");
    }
}

/// The chart, run to the end, with A, B and C really ending at the
/// minutes given; J5 is one node for a minute, out of the way.
fn early(policy: Policy, ends: [u64; 3]) -> Sim {
    let mut sim = chart(Config::exact(policy), 1, MIN, ends);
    sim.run();
    check_capacity(&sim);
    sim
}

#[test]
fn when_b_ends_early_slurm_replans_and_conservative_keeps_its_promises() {
    // The lesson's `bf-early`: B ends at 60 instead of 150. Slurm's way
    // plans again from scratch: J1 now fits at 90 when A ends, and J3, who
    // held 90 to 150, loses it and waits for 240. Conservative backfill
    // keeps J3's reservation, so J1 stays at 150.
    let slurm = early(Policy::Replan, [90, 60, 240]);
    assert_eq!(started(&slurm, J1), 90 * MIN);
    assert_eq!(slurm.job(J3).unwrap().first_planned, Some(90 * MIN));
    assert_eq!(
        started(&slurm, J3),
        240 * MIN,
        "under replanning a reservation can move later"
    );
    let kept = early(Policy::Conservative, [90, 60, 240]);
    assert_eq!(
        started(&kept, J3),
        90 * MIN,
        "conservative keeps J3's reservation"
    );
    assert_eq!(started(&kept, J1), 150 * MIN);
}

#[test]
fn when_a_and_b_end_early_both_move_jobs_sooner() {
    // A ends at 40: J3 (5 nodes, 60 minutes) fits now on N1 to N3, N7 and
    // N8, before J1's reservation at 150, and starts at 40. B ends at 60:
    // J1 is planned again for 100, when J3 ends, and starts then.
    for policy in [Policy::Replan, Policy::Conservative] {
        let sim = early(policy, [40, 60, 240]);
        assert_eq!(started(&sim, J3), 40 * MIN, "{policy:?}");
        assert_eq!(started(&sim, J1), 100 * MIN, "{policy:?}");
    }
}

#[test]
fn under_conservative_backfill_no_job_starts_after_its_first_reservation() {
    for (seed, config, n) in [
        (11, Config::exact(Policy::Conservative), 120),
        (12, Config::exact(Policy::Conservative), 120),
        (13, default_with(Policy::Conservative), 60),
        (14, default_with(Policy::Conservative), 60),
    ] {
        let sim = run_all(
            Cluster::uniform(6, 1, 0, 0),
            config,
            random_jobs(seed, n, 6),
        );
        assert!(all_ended(&sim));
        let mut planned = 0;
        for r in sim.records() {
            if let Some(first) = r.first_planned {
                planned += 1;
                assert!(
                    r.start.unwrap() <= first,
                    "seed {seed}: job {} first planned at {first}, started at {:?}",
                    r.job.id,
                    r.start
                );
            }
        }
        assert!(planned > 10, "seed {seed}: busy enough to plan ({planned})");
        check_capacity(&sim);
    }
}

/// `Config::default()` (passes every 30 s, resolution 60) with another
/// policy.
fn default_with(policy: Policy) -> Config {
    Config {
        policy,
        ..Config::default()
    }
}

/// Panics if, now, the running jobs (to the end of their limits) and the
/// reservations together ever ask more of a node than it has.
fn check_plan(sim: &Sim) {
    let cluster = sim.cluster();
    for (n, node) in cluster.nodes.iter().enumerate() {
        let mut held: Vec<(u64, u64)> = Vec::new();
        for r in sim.records() {
            let span = match (r.start, r.end, r.planned) {
                (Some(s), None, _) if r.nodes.contains(&n) => (s, s + r.limit),
                (None, _, Some(t)) if r.planned_nodes.contains(&n) => (t, t + r.limit),
                _ => continue,
            };
            held.push(span);
        }
        for &(t, _) in &held {
            let busy = held.iter().filter(|(s, e)| *s <= t && t < *e).count();
            assert!(
                busy as u32 <= node.cores,
                "node {n} at {t}: {busy} one-core holds on {} cores",
                node.cores
            );
        }
    }
}

#[test]
fn reservations_never_overlap_each_other_or_running_jobs() {
    for policy in [Policy::Easy, Policy::Conservative, Policy::Replan] {
        let mut sim = sim_with(
            Cluster::uniform(5, 1, 0, 0),
            Config::exact(policy),
            random_jobs(21, 80, 5),
        );
        let mut steps = 0;
        while sim.step().is_some() && steps < 10_000 {
            check_plan(&sim);
            steps += 1;
        }
        assert!(all_ended(&sim), "{policy:?}");
    }
}

/// Two one-core nodes: job 1 holds node 0 for 100 minutes; job 2 needs
/// both; a one-node job of 100 minutes arrives every 50 minutes, ten in
/// all, each when a node frees.
fn starvation(window_minutes: u64) -> Sim {
    let config = Config {
        bf_window: window_minutes,
        ..Config::exact(Policy::Replan)
    };
    let mut jobs = vec![
        Job::new(1, 0, 1, 100 * MIN, 100 * MIN),
        Job::new(2, 1, 2, 10 * MIN, 10 * MIN),
    ];
    for k in 1..=10 {
        jobs.push(Job::new(10 + k, 50 * MIN * k, 1, 100 * MIN, 100 * MIN));
    }
    run_all(Cluster::uniform(2, 1, 0, 0), config, jobs)
}

#[test]
fn a_job_whose_start_is_beyond_bf_window_gets_no_reservation_and_can_starve() {
    // At minute 50 job 2's earliest start is minute 100: 50 minutes ahead.
    // With bf_window=50 (minutes, inclusive) it is reserved, the stream
    // must wait, and job 2 starts at 100. With 49 it is not; every
    // one-node job takes the node that frees, and job 2 waits for the
    // stream to end, at minute 600.
    assert_eq!(started(&starvation(50), 2), 100 * MIN);
    assert_eq!(started(&starvation(49), 2), 600 * MIN);
}

#[test]
fn bf_resolution_rounds_the_end_of_every_window_up() {
    // Two nodes. R runs on node 0 for its whole limit, 3610 s; H (both
    // nodes) and S (one node, limit L) arrive at 10. At bf_resolution=60
    // R is held until 3660 and H is planned there; S's window [10, r(10 +
    // L)) ends by 3660 for L up to 3650, so S backfills on node 1 and,
    // running its whole limit, holds H until 3660. At L = 3651 its window
    // ends at 3720 and it must wait. At resolution 1, H is planned at 3610
    // and S of 3650 waits.
    let run = |resolution, s_limit| {
        let config = Config {
            bf_resolution: resolution,
            ..Config::exact(Policy::Replan)
        };
        let mut sim = sim_with(
            Cluster::uniform(2, 1, 0, 0),
            config,
            vec![
                Job::new(1, 0, 1, 3610, 3610),
                Job::new(2, 10, 2, 600, 600),
                Job::new(3, 10, 1, s_limit, s_limit),
            ],
        );
        sim.run_until(10);
        let planned = sim.job(2).unwrap().planned;
        sim.run();
        (planned, started(&sim, 2), started(&sim, 3))
    };
    assert_eq!(run(60, 3650), (Some(3660), 3660, 10));
    assert_eq!(run(60, 3651), (Some(3660), 3610, 4210));
    assert_eq!(run(1, 3650), (Some(3610), 3610, 4210));
}

#[test]
fn passes_run_at_events_and_every_bf_interval_while_jobs_wait() {
    // One node. Job 1 runs 0 to 100; job 2 waits from 5. With
    // bf_interval=30: passes at 0 and 5 (arrivals), 30, 60 and 90 (the
    // interval, while job 2 waits), and 100 (job 1 ends, job 2 starts).
    // Nothing waits after that: job 2's end at 110 runs no pass.
    let config = Config {
        bf_interval: 30,
        ..Config::exact(Policy::Replan)
    };
    let sim = run_all(
        Cluster::uniform(1, 1, 0, 0),
        config,
        vec![Job::new(1, 0, 1, 100, 100), Job::new(2, 5, 1, 10, 10)],
    );
    assert_eq!(sim.passes(), [0, 5, 30, 60, 90, 100]);
    assert_eq!(started(&sim, 2), 100);
}

#[test]
fn a_kept_reservation_is_only_ever_moved_sooner() {
    // Conservative: after every step, every waiting job's reservation is
    // at or before the one it held at the step before.
    let mut sim = sim_with(
        Cluster::uniform(4, 1, 0, 0),
        Config::exact(Policy::Conservative),
        random_jobs(31, 60, 4),
    );
    let mut before: Vec<(u64, u64)> = Vec::new();
    while sim.step().is_some() {
        for &(id, t) in &before {
            let r = sim.job(id).unwrap();
            if r.start.is_none() {
                assert!(
                    r.planned.is_some_and(|now| now <= t),
                    "job {id} moved from {t} to {:?}",
                    r.planned
                );
            }
        }
        before = sim
            .records()
            .iter()
            .filter_map(|r| r.planned.map(|t| (r.job.id, t)))
            .collect();
    }
}

/// One node in two partitions, `high` with twice the job factor, and a
/// partition weight of 1000, so that `high` jobs go to the top of the
/// queue; `bf_max_job_test` = 2. A (low, 100 s) runs; B (low, 10 s) is
/// planned at 100; H1 and H2 (high, 10 s) arrive at 5 and push B to third.
fn past_the_depth(bf_interval: u64) -> Sim {
    let cluster = Cluster::new()
        .nodes("n", 1, 1, 0, 0)
        .partition(Partition::new("low", vec![0]))
        .partition(Partition::new("high", vec![0]).job_factor(2));
    let config = Config {
        bf_max_job_test: 2,
        bf_interval,
        priority: PriorityConfig {
            weights: Weights {
                partition: 1000,
                ..Weights::default()
            },
            ..PriorityConfig::default()
        },
        ..Config::exact(Policy::Conservative)
    };
    sim_with(
        cluster,
        config,
        vec![
            Job::new(1, 0, 1, 100, 100).partition("low"),
            Job::new(2, 0, 1, 10, 10).partition("low"),
            Job::new(3, 5, 1, 10, 10).partition("high"),
            Job::new(4, 5, 1, 10, 10).partition("high"),
        ],
    )
}

#[test]
fn a_kept_reservation_past_the_depth_is_still_tested_and_kept() {
    for bf_interval in [0, 30] {
        let mut sim = past_the_depth(bf_interval);
        sim.run_until(5);
        assert_eq!(sim.job(2).unwrap().planned, Some(100));
        assert_eq!(sim.job(3).unwrap().planned, Some(110));
        assert_eq!(sim.job(4).unwrap().planned, Some(120));
        sim.run();
        assert_eq!(
            [started(&sim, 2), started(&sim, 3), started(&sim, 4)],
            [100, 110, 120],
            "bf_interval {bf_interval}"
        );
    }
}
