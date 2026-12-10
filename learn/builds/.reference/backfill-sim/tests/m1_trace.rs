//! Milestone 1: jobs, a trace, the event queue, and first come, first
//! served.

mod common;

use backfill::swf::{self, SwfErrorKind};
use backfill::workload::{self, Workload};
use backfill::{Cluster, Config, Event, EventQueue, Job, Kind, Policy, Rng, State};
use common::*;

const SAMPLE: &str = "\
; Version: 2.2
; Computer: a test cluster
;  MaxJobs: 3
; this comment has no label: so it is not a header
;Note:   spaces around the value are trimmed

1 0 5 3600 4 -1 -1 4 7200 -1 1 3 1 -1 1 -1 -1 -1
2\t10\t-1\t20.5\t-1\t-1\t-1\t8\t-1\t-1\t5\t1\t2\t-1\t-1\t-1\t-1\t-1
   3 12.49 0 0 2 -1 -1 -1 -1 -1 5 2 2 -1 -1 -1 -1 -1
";

#[test]
fn a_trace_is_read_field_by_field() {
    let trace = swf::parse(SAMPLE).expect("the sample is valid");
    assert_eq!(trace.records.len(), 3);
    let r = &trace.records[0];
    assert_eq!(r.job, 1);
    assert_eq!(r.submit, Some(0));
    assert_eq!(r.wait, Some(5));
    assert_eq!(r.run, Some(3600));
    assert_eq!(r.alloc_procs, Some(4));
    assert_eq!(r.cpu, None, "-1 is unknown");
    assert_eq!(r.req_procs, Some(4));
    assert_eq!(r.req_time, Some(7200));
    assert_eq!(r.status, Some(1));
    assert_eq!((r.user, r.group), (Some(3), Some(1)));
    assert_eq!(r.queue, Some(1));
    assert_eq!(r.think, None);
}

#[test]
fn tabs_and_runs_of_spaces_separate_fields_and_fractions_round_half_up() {
    let trace = swf::parse(SAMPLE).unwrap();
    // 20.5 rounds up to 21; 12.49 rounds to 12 (its first decimal is 4).
    assert_eq!(trace.records[1].run, Some(21));
    assert_eq!(trace.records[2].submit, Some(12));
    assert_eq!(trace.records[1].req_time, None);
}

#[test]
fn header_comments_are_label_value_pairs_in_order() {
    let trace = swf::parse(SAMPLE).unwrap();
    let header: Vec<(&str, &str)> = trace
        .header
        .iter()
        .map(|(l, v)| (l.as_str(), v.as_str()))
        .collect();
    assert_eq!(
        header,
        [
            ("Version", "2.2"),
            ("Computer", "a test cluster"),
            ("MaxJobs", "3"),
            ("Note", "spaces around the value are trimmed"),
        ],
        "a comment whose label holds a space is not a header"
    );
}

/// The error for a trace whose only job line is `line`, after a header.
fn error_of(line: &str) -> (usize, SwfErrorKind) {
    let text = format!("; Version: 2.2\n\n{line}\n");
    let e = swf::parse(&text).expect_err("this line is not valid");
    (e.line, e.kind)
}

#[test]
fn a_line_must_have_exactly_eighteen_fields() {
    let seventeen = "1 0 5 3600 4 -1 -1 4 7200 -1 1 3 1 -1 1 -1 -1";
    assert_eq!(error_of(seventeen), (3, SwfErrorKind::Fields(17)));
    let nineteen = format!("{seventeen} -1 -1");
    assert_eq!(error_of(&nineteen), (3, SwfErrorKind::Fields(19)));
}

#[test]
fn a_field_that_is_not_a_plain_decimal_number_is_named() {
    let with = |field: usize, value: &str| {
        let mut f = vec!["1"; 18];
        f[field - 1] = value;
        f.join(" ")
    };
    for bad in [
        "1e3",
        "nan",
        "inf",
        "+5",
        ".5",
        "0x10",
        "12a",
        "1.2.3",
        "--1",
        "-",
        "99999999999999999999",
    ] {
        assert_eq!(
            error_of(&with(4, bad)),
            (3, SwfErrorKind::NotANumber(4)),
            "{bad:?} in field 4"
        );
    }
    for negative in ["-2", "-0", "-1.5", "-17"] {
        assert_eq!(
            error_of(&with(9, negative)),
            (3, SwfErrorKind::Negative(9)),
            "{negative:?} is negative and not -1"
        );
    }
    // -1.0 and -1.4 round to -1: unknown, not an error.
    let ok = swf::parse(&with(9, "-1.4")).unwrap();
    assert_eq!(ok.records[0].req_time, None);
    let ok = swf::parse(&with(9, "7.")).unwrap();
    assert_eq!(ok.records[0].req_time, Some(7));
    assert_eq!(
        error_of(&with(1, "-1")),
        (3, SwfErrorKind::MissingJobNumber)
    );
}

#[test]
fn the_reader_stops_at_the_first_bad_line_and_counts_lines_from_one() {
    let text = "1 0 -1 10 1 -1 -1 1 20 -1 1 1 1 -1 -1 -1 -1 -1\nx\n2 0 -1\n";
    let e = swf::parse(text).unwrap_err();
    assert_eq!((e.line, e.kind), (2, SwfErrorKind::Fields(1)));
    assert_eq!(swf::parse("").unwrap().records.len(), 0);
    assert_eq!(swf::parse("\n  \n;\n").unwrap().records.len(), 0);
}

#[test]
fn random_text_never_makes_the_reader_panic() {
    let mut rng = Rng::new(99);
    let alphabet = b"0123456789 \t-.;:\nabe+";
    let mut accepted = 0;
    for _ in 0..20_000 {
        let len = rng.below(120) as usize;
        let text: String = (0..len)
            .map(|_| alphabet[rng.below(alphabet.len() as u64) as usize] as char)
            .collect();
        if swf::parse(&text).is_ok() {
            accepted += 1;
        }
    }
    // Only text with no job line at all, or valid ones, is accepted.
    assert!(accepted > 0, "comment-only and blank texts are valid");
}

#[test]
fn records_become_jobs_by_the_stated_rules() {
    // Job 1: 10 processors requested, nodes of 4 cores: ceil(10/4) = 3
    // nodes, ceil(10/3) = 4 cores each. Job 2: requested processors
    // unknown, 6 allocated: 2 nodes of 3. Job 3: cancelled before it ran.
    // Job 4: run time unknown. Job 5: no requested time.
    let text = "\
1 100 -1 50 10 -1 -1 10 600 -1 1 7 2 -1 -1 -1 -1 -1
2 110 -1 60 6 -1 -1 -1 120 -1 1 -1 -1 -1 -1 -1 -1 -1
3 120 -1 0 -1 -1 -1 4 60 -1 5 1 1 -1 -1 -1 -1 -1
4 130 -1 -1 4 -1 -1 4 60 -1 1 1 1 -1 -1 -1 -1 -1
5 140 -1 30 1 -1 -1 1 0 -1 1 1 1 -1 -1 -1 -1 -1
";
    let trace = swf::parse(text).unwrap();
    let (jobs, skipped) = swf::to_jobs(&trace, 4);
    assert_eq!(skipped, 2, "the cancelled job and the one with no run time");
    assert_eq!(jobs.len(), 3);
    let j = &jobs[0];
    assert_eq!((j.id, j.submit, j.run, j.limit), (1, 100, 50, Some(600)));
    assert_eq!((j.nodes, j.cores), (3, 4));
    assert_eq!((j.user.as_str(), j.account.as_str()), ("u7", "g2"));
    assert_eq!((j.partition.as_str(), j.name.as_str()), ("batch", "j1"));
    assert_eq!((jobs[1].nodes, jobs[1].cores), (2, 3));
    assert_eq!(
        (jobs[1].user.as_str(), jobs[1].account.as_str()),
        ("u0", "g0")
    );
    assert_eq!(jobs[2].limit, None, "a requested time of 0 is no limit");
}

#[test]
fn the_generator_is_seeded_and_keeps_its_stated_distribution() {
    let w = Workload::default();
    let a = workload::generate(&w, 42);
    assert_eq!(
        a,
        workload::generate(&w, 42),
        "the same seed, the same jobs"
    );
    assert_ne!(a, workload::generate(&w, 43));
    assert_eq!(a.len(), 2000);
    assert_eq!(a[0].submit, 0);
    assert!(a.windows(2).all(|p| p[0].submit <= p[1].submit));
    let timeouts = a.iter().filter(|j| j.run > j.limit.unwrap()).count();
    assert!(
        (60..=140).contains(&timeouts),
        "about 5% of 2 000 run past their limit: {timeouts}"
    );
    for j in &a {
        let limit = j.limit.unwrap();
        assert!(w.limits.contains(&limit));
        assert!(j.run == limit + 600 || (j.run >= 1 && j.run <= limit));
        assert!(j.nodes == 1 || (j.cores == 64 && j.nodes.is_power_of_two() && j.nodes <= 16));
        assert!(j.cores.is_power_of_two() && j.cores <= 64);
    }
    let single = a.iter().filter(|j| j.nodes == 1).count();
    assert!((700..=900).contains(&single), "40% are one node: {single}");
}

#[test]
fn a_generated_trace_reads_back_as_the_same_jobs() {
    let w = Workload {
        jobs: 300,
        ..Workload::default()
    };
    let jobs = workload::generate(&w, 7);
    let text = workload::to_swf(&jobs, "round trip");
    let trace = swf::parse(&text).unwrap();
    assert_eq!(trace.header[0], ("Version".to_owned(), "2.2".to_owned()));
    let (back, skipped) = swf::to_jobs(&trace, 64);
    assert_eq!(skipped, 0);
    assert_eq!(back, jobs);
}

#[test]
fn events_come_out_by_time_then_kind_then_job() {
    let mut q = EventQueue::new();
    assert!(q.is_empty() && q.pop().is_none() && q.peek_time().is_none());
    let e = |time, kind, job| Event { time, kind, job };
    for ev in [
        e(10, Kind::Submit, 3),
        e(10, Kind::Finish, 9),
        e(5, Kind::Submit, 1),
        e(10, Kind::Submit, 2),
        e(10, Kind::Wake, 0),
        e(10, Kind::Finish, 4),
        e(10, Kind::Submit, 2),
    ] {
        q.push(ev);
    }
    assert_eq!(q.len(), 7);
    assert_eq!(q.peek_time(), Some(5));
    let order: Vec<(u64, Kind, u64)> = std::iter::from_fn(|| q.pop())
        .map(|e| (e.time, e.kind, e.job))
        .collect();
    assert_eq!(
        order,
        [
            (5, Kind::Submit, 1),
            (10, Kind::Finish, 4),
            (10, Kind::Finish, 9),
            (10, Kind::Wake, 0),
            (10, Kind::Submit, 2),
            (10, Kind::Submit, 2),
            (10, Kind::Submit, 3),
        ],
        "finishes before wakes before submits in a second; then by job id; duplicates kept"
    );
}

#[test]
fn fcfs_starts_jobs_in_order_and_ends_them_after_their_run() {
    // 4 nodes. Job 1 takes 2 for 100 s, job 2 takes 2 for 50 s: both start
    // at 0. Job 3 needs 3 nodes: it waits for job 2 (50 s) and job 1 (100 s).
    let sim = run_all(
        Cluster::uniform(4, 1, 0, 0),
        Config::exact(Policy::Fcfs),
        vec![
            Job::new(1, 0, 2, 200, 100),
            Job::new(2, 0, 2, 200, 50),
            Job::new(3, 10, 3, 200, 30),
        ],
    );
    assert_eq!(started(&sim, 1), 0);
    assert_eq!(started(&sim, 2), 0);
    assert_eq!(
        started(&sim, 3),
        100,
        "job 3 needs 3 nodes, free only when job 1 ends"
    );
    let r = sim.job(3).unwrap();
    assert_eq!((r.end, r.state), (Some(130), State::Completed));
    assert_eq!(sim.job(1).unwrap().nodes, [0, 1], "the lowest free nodes");
    assert_eq!(sim.job(2).unwrap().nodes, [2, 3]);
    assert!(all_ended(&sim));
    check_capacity(&sim);
}

#[test]
fn fcfs_holds_a_small_job_behind_a_big_one() {
    // The head-of-line blocking that backfill exists to fix: job 2 needs
    // all 4 nodes and waits for job 1; job 3 needs one free node for 10 s
    // but may not pass job 2.
    let sim = run_all(
        Cluster::uniform(4, 1, 0, 0),
        Config::exact(Policy::Fcfs),
        vec![
            Job::new(1, 0, 2, 1000, 1000),
            Job::new(2, 1, 4, 100, 100),
            Job::new(3, 2, 1, 10, 10),
        ],
    );
    assert_eq!(started(&sim, 2), 1000);
    assert_eq!(
        started(&sim, 3),
        1100,
        "job 3 may not start before job 2 under FCFS, though 2 nodes sat idle for 999 s"
    );
}

#[test]
fn equal_priorities_go_by_submit_time_then_by_job_id() {
    // Job 1 holds the one node until 100. Job 9 arrives at 10, job 2 at
    // 20, job 5 at 20: 9 is first (earlier submit), then 2 before 5 (same
    // submit, lower id), though 2 has the lower id than 9.
    let sim = run_all(
        Cluster::uniform(1, 1, 0, 0),
        Config::exact(Policy::Fcfs),
        vec![
            Job::new(1, 0, 1, 100, 100),
            Job::new(9, 10, 1, 10, 10),
            Job::new(5, 20, 1, 10, 10),
            Job::new(2, 20, 1, 10, 10),
        ],
    );
    assert_eq!(
        [started(&sim, 9), started(&sim, 2), started(&sim, 5)],
        [100, 110, 120]
    );
}

#[test]
fn a_node_is_free_in_the_very_second_its_job_ends() {
    // Job 1 ends at 100; job 2, waiting, starts at 100, not 101. Job 3
    // arrives at 200 exactly when job 2 ends, and starts then.
    let sim = run_all(
        Cluster::uniform(1, 1, 0, 0),
        Config::exact(Policy::Fcfs),
        vec![
            Job::new(1, 0, 1, 500, 100),
            Job::new(2, 50, 1, 500, 100),
            Job::new(3, 200, 1, 500, 10),
        ],
    );
    assert_eq!(started(&sim, 2), 100);
    assert_eq!(started(&sim, 3), 200);
    assert!(sim.passes().contains(&200));
}

#[test]
fn the_simulation_runs_to_the_end_and_counts_its_passes() {
    let jobs = random_jobs(5, 60, 4);
    let mut sim = sim_with(
        Cluster::uniform(4, 1, 0, 0),
        Config::exact(Policy::Fcfs),
        jobs,
    );
    assert_eq!(sim.now(), 0);
    let first = sim.step();
    assert_eq!(first, Some(sim.now()));
    sim.run();
    assert!(all_ended(&sim));
    assert!(sim.step().is_none(), "nothing is left to happen");
    let passes = sim.passes();
    assert!(
        passes.windows(2).all(|p| p[0] < p[1]),
        "one pass an instant, in order"
    );
    check_capacity(&sim);
}

#[test]
fn partial_executions_are_skipped_and_the_rest_kept_by_their_requests() {
    // Status 2, 3 and 4 are lines of one partial execution each; the
    // summary line of a job (status 0 or 1) is what a workload study
    // uses. A job cancelled after it ran (status 5, run 30) and a job
    // that completed in 0 s are kept. Job 1 asks for 4 processors and was
    // given 8: the request counts.
    let text = "\
1 0 -1 10 8 -1 -1 4 60 -1 1 1 1 -1 -1 -1 -1 -1
2 0 -1 30 4 -1 -1 4 60 -1 5 1 1 -1 -1 -1 -1 -1
3 0 -1 0 4 -1 -1 4 60 -1 1 1 1 -1 -1 -1 -1 -1
4 0 -1 20 4 -1 -1 4 60 -1 2 1 1 -1 -1 -1 -1 -1
4 0 5 20 4 -1 -1 4 60 -1 3 1 1 -1 -1 -1 -1 -1
5 0 -1 20 4 -1 -1 4 60 -1 4 1 1 -1 -1 -1 -1 -1
5 0 -1 40 4 -1 -1 4 60 -1 0 1 1 -1 -1 -1 -1 -1
";
    let trace = swf::parse(text).unwrap();
    let (jobs, skipped) = swf::to_jobs(&trace, 1);
    assert_eq!(skipped, 3, "the three partial executions");
    let ids: Vec<u64> = jobs.iter().map(|j| j.id).collect();
    assert_eq!(ids, [1, 2, 3, 5]);
    assert_eq!(jobs[0].nodes, 4, "requested, not allocated, processors");
    assert_eq!((jobs[1].run, jobs[2].run, jobs[3].run), (30, 0, 40));
}
