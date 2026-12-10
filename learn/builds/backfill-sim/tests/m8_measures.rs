//! Milestone 8: what a run is measured by, and the plan printed as
//! `squeue --start` prints it.

mod common;

use backfill::squeue::{hostlist, start_table};
use backfill::{
    BSLD_THRESHOLD, Cluster, Config, Job, Partition, Policy, Reservation, Sim, bounded_slowdown,
    summarise,
};
use common::*;

#[test]
fn bounded_slowdown_divides_by_the_run_or_ten_seconds_and_is_at_least_one() {
    assert_eq!(BSLD_THRESHOLD, 10);
    assert_eq!(bounded_slowdown(0, 100, 10), 1.0);
    assert_eq!(bounded_slowdown(100, 100, 10), 2.0);
    assert_eq!(bounded_slowdown(90, 10, 10), 10.0);
    // A job of one second that waited a minute: 61 by plain slowdown,
    // 6.1 bounded.
    assert_eq!(bounded_slowdown(60, 1, 10), 6.1);
    assert_eq!(bounded_slowdown(5, 0, 10), 1.0, "never below 1");
    assert_eq!(bounded_slowdown(50, 5, 60), 1.0);
}

/// Milestone 1's first run: 4 nodes; jobs 1 (2 nodes, 100 s) and 2 (2
/// nodes, 50 s) at 0; job 3 (3 nodes, 30 s) at 10, which starts at 100.
fn first_run() -> Sim {
    sim_with(
        Cluster::uniform(4, 1, 0, 0),
        Config::exact(Policy::Fcfs),
        vec![
            Job::new(1, 0, 2, 200, 100),
            Job::new(2, 0, 2, 200, 50),
            Job::new(3, 10, 3, 200, 30),
        ],
    )
}

#[test]
fn a_run_is_summed_up_over_the_jobs_that_ended() {
    let mut sim = first_run();
    sim.run();
    let s = summarise(&sim.records(), sim.cluster());
    // Waits 0, 0, 90; responses 100, 50, 120; bounded slowdowns 1, 1,
    // (90 + 30) / 30 = 4; 2 × 100 + 2 × 50 + 3 × 30 = 390 core-seconds
    // over 4 cores × 130 s.
    assert_eq!((s.jobs, s.unfinished, s.timeouts), (3, 0, 0));
    assert_eq!((s.mean_wait, s.max_wait), (30.0, 90));
    assert_eq!(s.mean_response, 90.0);
    assert_eq!(s.mean_bsld, 2.0);
    assert_eq!(s.makespan, 130);
    assert_eq!(s.utilisation, 0.75);
}

#[test]
fn jobs_that_have_not_ended_are_counted_apart() {
    let mut sim = first_run();
    sim.run_until(60);
    let s = summarise(&sim.records(), sim.cluster());
    assert_eq!(
        (s.jobs, s.unfinished),
        (1, 2),
        "job 2 ended; 1 runs, 3 waits"
    );
    assert_eq!(s.makespan, 50);
    assert_eq!(s.utilisation, 0.5, "100 core-seconds over 4 cores × 50 s");
    let none = summarise(&[], sim.cluster());
    assert_eq!((none.jobs, none.makespan, none.utilisation), (0, 0, 0.0));
}

#[test]
fn timeouts_are_counted_and_measured_by_the_time_they_held() {
    let sim = run_all(
        Cluster::uniform(1, 4, 0, 0),
        Config::exact(Policy::Fcfs),
        vec![Job::new(1, 0, 1, 100, 500).cores(4)],
    );
    let s = summarise(&sim.records(), sim.cluster());
    assert_eq!((s.timeouts, s.makespan, s.utilisation), (1, 100, 1.0));
}

#[test]
fn hostlists_group_and_range_the_numbers() {
    assert_eq!(hostlist(&["n1", "n2", "n3", "n7"]), "n[1-3,7]");
    assert_eq!(hostlist(&["n7"]), "n7");
    assert_eq!(hostlist(&["c1", "g1", "g2"]), "c1,g[1-2]");
    assert_eq!(
        hostlist(&["n10", "n9", "n2"]),
        "n[2,9-10]",
        "by number, not by text"
    );
    assert_eq!(hostlist(&["n1", "login", "n1"]), "login,n1");
    assert_eq!(hostlist(&[]), "");
}

/// 2026-12-10T09:00:00 UTC.
const ORIGIN: i64 = 1_796_893_200;

#[test]
fn the_plan_prints_as_squeue_start() {
    // The lesson's chart at 09:00 under Slurm's way: every waiting job
    // with its reservation, sorted by start time, then job id.
    let mut sim = chart_to_limits(Config::exact(Policy::Replan), 2, 200 * MIN);
    sim.run_until(0);
    let expected = concat!(
        "             JOBID PARTITION     NAME     USER ST           START_TIME  NODES SCHEDNODES           NODELIST(REASON)\n",
        "                13     batch      job       u1 PD  2026-12-10T10:30:00      5 n[1-3,7-8]           (Priority)\n",
        "                11     batch      job       u1 PD  2026-12-10T11:30:00      7 n[1-5,7-8]           (Resources)\n",
        "                12     batch      job       u1 PD  2026-12-10T13:30:00      3 n[1-3]               (Priority)\n",
        "                14     batch      job       u1 PD  2026-12-10T13:30:00      2 n[4-5]               (Priority)\n",
        "                15     batch      job       u1 PD  2026-12-10T13:30:00      2 n[6-7]               (Priority)\n",
    );
    assert_eq!(start_table(&sim, ORIGIN), expected);
}

#[test]
fn jobs_without_a_reservation_print_na_and_null_last() {
    let mut sim = chart_to_limits(Config::exact(Policy::Easy), 2, 200 * MIN);
    sim.run_until(0);
    let expected = concat!(
        "             JOBID PARTITION     NAME     USER ST           START_TIME  NODES SCHEDNODES           NODELIST(REASON)\n",
        "                11     batch      job       u1 PD  2026-12-10T11:30:00      7 n[1-5,7-8]           (Resources)\n",
        "                12     batch      job       u1 PD                  N/A      3 (null)               (Priority)\n",
        "                13     batch      job       u1 PD                  N/A      5 (null)               (Priority)\n",
        "                14     batch      job       u1 PD                  N/A      2 (null)               (Priority)\n",
        "                15     batch      job       u1 PD                  N/A      2 (null)               (Priority)\n",
    );
    assert_eq!(start_table(&sim, ORIGIN), expected);
}

#[test]
fn long_fields_are_cut_to_their_width() {
    let cluster = Cluster::new()
        .nodes("g", 1, 4, 0, 0)
        .partition(Partition::new("interactive", vec![0]));
    let mut sim = sim_with(
        cluster,
        Config::exact(Policy::Fcfs),
        vec![
            Job::new(1, 0, 1, 100, 100)
                .cores(4)
                .partition("interactive"),
            Job::new(7, 0, 1, 100, 100)
                .partition("interactive")
                .named("fine-tune-vision")
                .by("vision", "u2"),
        ],
    );
    sim.run_until(0);
    let table = start_table(&sim, ORIGIN);
    let row = table.lines().nth(1).unwrap();
    assert_eq!(
        row,
        "                 7 interacti fine-tun       u2 PD                  N/A      1 (null)               (Resources)"
    );
}

#[test]
fn the_same_jobs_give_the_same_run() {
    for policy in [
        Policy::Fcfs,
        Policy::Easy,
        Policy::Conservative,
        Policy::Replan,
    ] {
        let once = run_all(
            Cluster::uniform(5, 1, 0, 0),
            Config::exact(policy),
            random_jobs(41, 80, 5),
        );
        let again = run_all(
            Cluster::uniform(5, 1, 0, 0),
            Config::exact(policy),
            random_jobs(41, 80, 5),
        );
        assert_eq!(once.records(), again.records(), "{policy:?}");
        assert_eq!(once.passes(), again.passes());
    }
}

#[test]
fn backfill_improves_on_fcfs_for_the_same_jobs() {
    // Not a measurement (see README.md for those): a check that the
    // policies differ the way the lesson says on a busy workload.
    let summary = |policy| {
        let sim = run_all(
            Cluster::uniform(6, 1, 0, 0),
            Config::exact(policy),
            random_jobs(51, 150, 6),
        );
        summarise(&sim.records(), sim.cluster())
    };
    let fcfs = summary(Policy::Fcfs);
    for policy in [Policy::Easy, Policy::Conservative, Policy::Replan] {
        let s = summary(policy);
        assert_eq!(s.jobs, 150);
        assert!(
            s.mean_wait < fcfs.mean_wait,
            "{policy:?}: mean wait {} against FCFS {}",
            s.mean_wait,
            fcfs.mean_wait
        );
    }
}

#[test]
fn the_makespan_runs_from_the_first_submission() {
    // Maintenance holds the only node over [0, 500); the job arrives at
    // 10 and runs 50 s from 500: 550 − 10.
    let mut sim = Sim::new(Cluster::uniform(1, 1, 0, 0), Config::exact(Policy::Fcfs));
    sim.reserve(Reservation::new("maint", 0, 500, vec![0]))
        .unwrap();
    sim.submit(Job::new(1, 10, 1, 50, 50)).unwrap();
    sim.run();
    let s = summarise(&sim.records(), sim.cluster());
    assert_eq!(s.makespan, 540);
}

#[test]
fn the_means_are_over_the_jobs_that_ended() {
    // Jobs 1 and 2 start at 0; job 3 waits for 3 nodes. At 60 only job 2
    // has ended: its response, 50, is the mean. Job 1, still running, and
    // job 3, still waiting, do not count.
    let mut sim = sim_with(
        Cluster::uniform(4, 1, 0, 0),
        Config::exact(Policy::Fcfs),
        vec![
            Job::new(1, 0, 2, 200, 100),
            Job::new(2, 0, 2, 200, 50),
            Job::new(3, 10, 3, 200, 30),
        ],
    );
    sim.run_until(60);
    let s = summarise(&sim.records(), sim.cluster());
    assert_eq!(s.mean_response, 50.0);
}

#[test]
fn each_partitions_first_waiting_job_waits_for_resources() {
    let cluster = Cluster::uniform(2, 1, 0, 0)
        .partition(Partition::new("left", vec![0]))
        .partition(Partition::new("right", vec![1]));
    let mut sim = sim_with(
        cluster,
        Config::exact(Policy::Replan),
        vec![
            Job::new(1, 0, 1, 100, 100).partition("left"),
            Job::new(2, 0, 1, 100, 100).partition("right"),
            Job::new(3, 0, 1, 100, 100).partition("left"),
            Job::new(4, 0, 1, 100, 100).partition("right"),
        ],
    );
    sim.run_until(0);
    let table = start_table(&sim, 0);
    let reason = |id: &str| {
        let line = table
            .lines()
            .find(|l| l.split_whitespace().next() == Some(id))
            .unwrap();
        line.split_whitespace().last().unwrap().to_owned()
    };
    assert_eq!(reason("3"), "(Resources)");
    assert_eq!(reason("4"), "(Resources)", "{table}");
}
