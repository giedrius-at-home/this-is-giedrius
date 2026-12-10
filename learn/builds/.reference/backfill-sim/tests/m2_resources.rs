//! Milestone 2: cores, memory and GPUs on shared nodes, partitions and
//! their time limits, timeouts, and jobs no partition can ever hold.
//!
//! The nodes are those of *Resources: cores, memory, GPUs, cgroups*
//! (figure `res-pack`): `c1`, 128 cores and 256 GiB, in partition `small`;
//! `g1`, 56 cores, 480 GiB and 8 GPUs, in partition `small-g`. The jobs
//! are the course's: a nightly feature task of 4 cores and 16 GiB, a
//! sweep trial of 7 cores, 90 GiB and 1 GPU, and the fine-tune of 28
//! cores, 240 GiB and 4 GPUs.

mod common;

use backfill::{
    Admitted, Cluster, Config, Job, Partition, Policy, Refusal, Res, Sim, State, UNLIMITED, admit,
};
use common::*;

const GIB: u64 = 1024;

fn lumi_like() -> Cluster {
    Cluster::new()
        .nodes("c", 1, 128, 256 * GIB, 0)
        .nodes("g", 1, 56, 480 * GIB, 8)
        .partition(Partition::new("small", vec![0]).max_time(3 * DAY))
        .partition(Partition::new("small-g", vec![1]).max_time(3 * DAY))
}

fn feature(id: u64) -> Job {
    Job::new(id, 0, 1, 20 * MIN, 20 * MIN)
        .cores(4)
        .mem(16 * GIB)
        .partition("small")
}

fn trial(id: u64) -> Job {
    Job::new(id, 0, 1, HOUR, HOUR)
        .cores(7)
        .mem(90 * GIB)
        .gpus(1)
        .partition("small-g")
}

fn fine_tune(id: u64) -> Job {
    Job::new(id, 0, 1, 10 * HOUR, 10 * HOUR)
        .cores(28)
        .mem(240 * GIB)
        .gpus(4)
        .partition("small-g")
}

#[test]
fn resources_add_subtract_and_cover() {
    let node = Res {
        cores: 56,
        mem: 480 * GIB,
        gpus: 8,
    };
    let t = Res {
        cores: 7,
        mem: 90 * GIB,
        gpus: 1,
    };
    let left = node.minus(&t).minus(&t).minus(&t).minus(&t);
    assert_eq!(
        left,
        Res {
            cores: 28,
            mem: 120 * GIB,
            gpus: 4
        }
    );
    assert_eq!(left.plus(&t), node.minus(&t).minus(&t).minus(&t));
    let ft = Res {
        cores: 28,
        mem: 240 * GIB,
        gpus: 4,
    };
    assert!(!left.covers(&ft), "cores and GPUs suffice, memory does not");
    assert!(left.covers(&left));
}

#[test]
fn a_job_without_a_limit_gets_default_time_then_max_time_then_unlimited() {
    let cluster = Cluster::new()
        .nodes("n", 2, 8, 0, 0)
        .partition(
            Partition::new("both", vec![0, 1])
                .default_time(HOUR)
                .max_time(DAY),
        )
        .partition(Partition::new("max", vec![0, 1]).max_time(DAY))
        .partition(Partition::new("free", vec![0, 1]));
    let limit = |p: &str| {
        admit(&cluster, &Job::new(1, 0, 1, 1, 1).partition(p).no_limit()).map(|a| a.limit)
    };
    assert_eq!(limit("both"), Ok(HOUR));
    assert_eq!(limit("max"), Ok(DAY));
    assert_eq!(limit("free"), Ok(UNLIMITED));
    assert_eq!(UNLIMITED, 365 * DAY);
    // A limit of its own wins.
    let own = admit(&cluster, &Job::new(1, 0, 1, 600, 1).partition("both")).unwrap();
    assert_eq!(own.limit, 600);
}

#[test]
fn a_limit_over_max_time_is_refused_and_max_time_itself_is_not() {
    let cluster = lumi_like();
    let at = |limit| admit(&cluster, &Job::new(1, 0, 1, limit, 1).partition("small"));
    assert!(at(3 * DAY).is_ok());
    assert_eq!(
        at(3 * DAY + 1),
        Err(Refusal::OverMaxTime {
            limit: 3 * DAY + 1,
            max: 3 * DAY
        })
    );
}

#[test]
fn jobs_no_partition_can_ever_hold_are_refused() {
    let cluster = lumi_like();
    let refused = |job: Job| admit(&cluster, &job).unwrap_err();
    assert_eq!(refused(Job::new(1, 0, 0, 60, 1)), Refusal::Empty);
    assert_eq!(refused(Job::new(1, 0, 1, 60, 1).cores(0)), Refusal::Empty);
    assert_eq!(refused(Job::new(1, 0, 1, 0, 1)), Refusal::Empty);
    assert_eq!(
        refused(Job::new(1, 0, 1, 60, 1).partition("gpu")),
        Refusal::NoSuchPartition("gpu".to_owned())
    );
    // GPUs on the CPU partition: c1 has none.
    assert_eq!(
        refused(fine_tune(1).partition("small")),
        Refusal::TooBig {
            asked: 1,
            eligible: 0
        }
    );
    // Two GPU nodes where there is one.
    let mut two = trial(1);
    two.nodes = 2;
    assert_eq!(
        refused(two),
        Refusal::TooBig {
            asked: 2,
            eligible: 1
        }
    );
    // More memory than g1 has.
    assert_eq!(
        refused(trial(1).mem(481 * GIB)),
        Refusal::TooBig {
            asked: 1,
            eligible: 0
        }
    );
    let ok: Admitted = admit(&cluster, &fine_tune(1)).unwrap();
    assert_eq!((ok.partition, ok.eligible.as_slice()), (1, &[1usize][..]));
}

#[test]
fn the_simulator_refuses_at_submission_and_keeps_no_record() {
    let mut sim = Sim::new(lumi_like(), Config::exact(Policy::Fcfs));
    assert!(sim.submit(fine_tune(1).partition("small")).is_err());
    assert!(sim.job(1).is_none());
    assert!(sim.submit(trial(1)).is_ok());
    assert_eq!(sim.submit(trial(1)), Err(Refusal::DuplicateId(1)));
    sim.run_until(500);
    assert_eq!(
        sim.submit(Job::new(2, 499, 1, 60, 1).partition("small")),
        Err(Refusal::Late {
            submit: 499,
            now: 500
        })
    );
    assert!(
        sim.submit(Job::new(3, 500, 1, 60, 1).partition("small"))
            .is_ok()
    );
}

#[test]
fn memory_decides_how_many_feature_tasks_share_a_node() {
    // By cores c1 holds 128 / 4 = 32 tasks; by memory 256 / 16 = 16. The
    // smaller wins: 16 run at once and 64 cores stay idle, the lesson's
    // number.
    let sim = run_all(
        lumi_like(),
        Config::exact(Policy::Fcfs),
        (1..=32).map(feature).collect(),
    );
    let at_zero = (1..=32).filter(|&id| started(&sim, id) == 0).count();
    assert_eq!(at_zero, 16);
    assert!((17..=32).all(|id| started(&sim, id) == 20 * MIN));
    check_capacity(&sim);
}

#[test]
fn memory_strands_the_gpus_the_fine_tune_needs() {
    // The lesson's `stranded` state: four trials take 28 cores, 360 GiB
    // and 4 GPUs of g1, leaving 28 cores, 120 GiB and 4 GPUs. The
    // fine-tune asks for exactly 28 cores and 4 GPUs, and 240 GiB: it
    // waits for the trials. Three trials leave 210 GiB: still too little.
    for trials in [3, 4] {
        let mut jobs: Vec<Job> = (1..=trials).map(trial).collect();
        jobs.push(fine_tune(10));
        let sim = run_all(lumi_like(), Config::exact(Policy::Fcfs), jobs);
        assert!((1..=trials).all(|id| started(&sim, id) == 0));
        assert_eq!(
            started(&sim, 10),
            HOUR,
            "with {trials} trials the fine-tune waits for memory"
        );
        check_capacity(&sim);
    }
}

#[test]
fn gpus_are_counted_like_cores_and_memory() {
    // Two jobs of 5 GPUs on g1's 8: cores and memory would hold both, the
    // GPUs hold one.
    let gpu_job = |id| {
        Job::new(id, 0, 1, HOUR, HOUR)
            .cores(8)
            .mem(10 * GIB)
            .gpus(5)
            .partition("small-g")
    };
    let sim = run_all(
        lumi_like(),
        Config::exact(Policy::Fcfs),
        vec![gpu_job(1), gpu_job(2)],
    );
    assert_eq!(started(&sim, 1), 0);
    assert_eq!(started(&sim, 2), HOUR, "only 3 GPUs are left for job 2");
    check_capacity(&sim);
}

#[test]
fn shared_nodes_hold_several_jobs_and_multi_node_jobs_take_cores_on_each() {
    // Two nodes of 8 cores. Job 1 takes 6 cores on each; job 2 (2 cores)
    // fits beside it; job 3 (3 cores) does not until job 1 ends.
    let sim = run_all(
        Cluster::uniform(2, 8, 0, 0),
        Config::exact(Policy::Fcfs),
        vec![
            Job::new(1, 0, 2, 100, 100).cores(6),
            Job::new(2, 0, 1, 500, 500).cores(2),
            Job::new(3, 0, 1, 50, 50).cores(3),
        ],
    );
    assert_eq!(sim.job(1).unwrap().nodes, [0, 1]);
    assert_eq!(sim.job(1).unwrap().cores, 12);
    assert_eq!(
        (started(&sim, 2), sim.job(2).unwrap().nodes.as_slice()),
        (0, &[0usize][..])
    );
    assert_eq!(started(&sim, 3), 100);
    check_capacity(&sim);
}

#[test]
fn an_exclusive_partition_gives_whole_nodes() {
    let cluster = Cluster::new()
        .nodes("c", 1, 128, 256 * GIB, 0)
        .partition(Partition::new("whole", vec![0]).exclusive());
    let one_core = |id| Job::new(id, 0, 1, 100, 100).partition("whole");
    let sim = run_all(
        cluster,
        Config::exact(Policy::Fcfs),
        vec![one_core(1), one_core(2)],
    );
    assert_eq!(sim.job(1).unwrap().cores, 128, "a whole node is held");
    assert_eq!(
        started(&sim, 2),
        100,
        "one core asked, the whole node taken"
    );
}

#[test]
fn a_job_ends_at_its_limit_as_timeout_and_a_run_equal_to_the_limit_completes() {
    let sim = run_all(
        Cluster::uniform(3, 1, 0, 0),
        Config::exact(Policy::Fcfs),
        vec![
            Job::new(1, 0, 1, 100, 101),
            Job::new(2, 0, 1, 100, 100),
            Job::new(3, 0, 1, 100, 99),
        ],
    );
    let end = |id| {
        let r = sim.job(id).unwrap();
        (r.end, r.state)
    };
    assert_eq!(
        end(1),
        (Some(100), State::Timeout),
        "a second too long: killed at the limit"
    );
    assert_eq!(
        end(2),
        (Some(100), State::Completed),
        "the limit is not exceeded"
    );
    assert_eq!(end(3), (Some(99), State::Completed));
}

#[test]
fn a_partition_uses_only_its_own_nodes() {
    // c1 is busy; a CPU job waits for it although g1 has 56 idle cores.
    let jobs = vec![
        Job::new(1, 0, 1, HOUR, HOUR).cores(128).partition("small"),
        Job::new(2, 0, 1, HOUR, HOUR).cores(1).partition("small"),
    ];
    let sim = run_all(lumi_like(), Config::exact(Policy::Fcfs), jobs);
    assert_eq!(started(&sim, 2), HOUR);
    assert_eq!(sim.job(2).unwrap().nodes, [0]);
}

#[test]
fn a_job_without_a_limit_runs_under_the_partitions_default() {
    let cluster = Cluster::new()
        .nodes("n", 1, 1, 0, 0)
        .partition(Partition::new("batch", vec![0]).default_time(HOUR));
    let sim = run_all(
        cluster,
        Config::exact(Policy::Fcfs),
        vec![Job::new(1, 0, 1, 1, 2 * HOUR).no_limit()],
    );
    let r = sim.job(1).unwrap();
    assert_eq!(
        (r.limit, r.end, r.state),
        (HOUR, Some(HOUR), State::Timeout)
    );
}

#[test]
fn a_job_takes_the_lowest_numbered_nodes_whatever_the_partitions_order() {
    let cluster = Cluster::new()
        .nodes("n", 3, 1, 0, 0)
        .partition(Partition::new("batch", vec![2, 0, 1]));
    let sim = run_all(
        cluster,
        Config::exact(Policy::Fcfs),
        vec![Job::new(1, 0, 1, 10, 10)],
    );
    assert_eq!(sim.job(1).unwrap().nodes, [0]);
}
