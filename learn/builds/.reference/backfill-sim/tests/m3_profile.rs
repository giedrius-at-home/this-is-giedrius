//! Milestone 3: the availability profile, tested on hand-drawn charts.
//!
//! The chart of *Priority, fair share and backfill* (figure `bf-chart`):
//! 8 nodes N1 to N8 (indices 0 to 7); A on N1 to N3 until minute 90, B on
//! N4 and N5 until 150, C on N6 until 240, each to the end of its time
//! limit. The lesson's planner takes the lowest free nodes and lets a job
//! end in the minute the next begins, as this profile does.

mod common;

use backfill::{Ask, Block, Cluster, Config, Job, NodeSpec, Policy, Profile, Res};
use common::*;

fn nodes(count: usize) -> Vec<NodeSpec> {
    Cluster::uniform(count, 1, 0, 0).nodes
}

fn whole(n: u32) -> Ask {
    Ask {
        nodes: n,
        per_node: Res {
            cores: 1,
            mem: 0,
            gpus: 0,
        },
        whole: false,
    }
}

const ONE: Res = Res {
    cores: 1,
    mem: 0,
    gpus: 0,
};

/// The chart's running jobs, in a profile from minute 0.
fn chart_profile() -> Profile {
    let mut p = Profile::new(&nodes(8), 0, 1);
    for (first, count, end) in [(0, 3, 90), (3, 2, 150), (5, 1, 240)] {
        for n in first..first + count {
            p.insert(0, end * MIN, n, ONE);
        }
    }
    p
}

const ALL: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
const FAR: u64 = 100 * DAY;

#[test]
fn an_empty_profile_is_all_free_from_its_start() {
    let p = Profile::new(&nodes(2), 100, 1);
    assert_eq!(p.start(), 100);
    assert_eq!(p.free(100, 1), ONE);
    assert_eq!(p.free(5_000_000, 0), ONE);
    assert_eq!(p.free(0, 0), ONE, "before the start: as at the start");
    assert_eq!(
        p.earliest(&whole(2), 50, &[0, 1], 0, FAR, &[]),
        Some((100, vec![0, 1]))
    );
}

#[test]
fn an_insertion_holds_over_a_half_open_interval() {
    let caps = Cluster::uniform(1, 8, 1000, 2).nodes;
    let mut p = Profile::new(&caps, 0, 1);
    let take = Res {
        cores: 3,
        mem: 400,
        gpus: 1,
    };
    p.insert(10, 20, 0, take);
    p.insert(15, 30, 0, take);
    let left = |p: &Profile, t| p.free(t, 0);
    assert_eq!(left(&p, 9).cores, 8);
    assert_eq!(
        left(&p, 10),
        Res {
            cores: 5,
            mem: 600,
            gpus: 1
        }
    );
    assert_eq!(
        left(&p, 15),
        Res {
            cores: 2,
            mem: 200,
            gpus: 0
        }
    );
    assert_eq!(left(&p, 19).cores, 2);
    assert_eq!(left(&p, 20).cores, 5, "the first is gone at its end");
    assert_eq!(left(&p, 30).cores, 8);
    p.remove(10, 20, 0, take);
    assert_eq!(left(&p, 10).cores, 8, "removal gives back what was taken");
    assert_eq!(left(&p, 15).cores, 5);
    p.remove(15, 30, 0, take);
    assert!((0..40).all(|t| left(&p, t) == Res::of(&caps[0])));
}

#[test]
fn what_lies_before_the_start_is_clamped() {
    let mut p = Profile::new(&nodes(1), 50, 1);
    p.insert(0, 80, 0, ONE);
    assert_eq!(p.free(50, 0).cores, 0);
    assert_eq!(p.free(80, 0).cores, 1);
    p.insert(0, 40, 0, ONE);
    assert_eq!(p.free(50, 0).cores, 0, "wholly before the start: nothing");
    assert_eq!(p.free(80, 0).cores, 1);
}

#[test]
fn the_lessons_head_job_waits_for_the_minute_150() {
    // J1, 7 nodes for 120 minutes: free nodes are 2 at 0, 5 at 90, 7 at
    // 150 (all but N6). It gets N1 to N5, N7 and N8.
    let p = chart_profile();
    assert_eq!(
        p.earliest(&whole(7), 120 * MIN, &ALL, 0, FAR, &[]),
        Some((150 * MIN, vec![0, 1, 2, 3, 4, 6, 7]))
    );
    // Eight nodes only when C ends.
    assert_eq!(
        p.earliest(&whole(8), MIN, &ALL, 0, FAR, &[]),
        Some((240 * MIN, ALL.to_vec()))
    );
    // One node for 90 minutes fits now on N7.
    assert_eq!(
        p.earliest(&whole(1), 90 * MIN, &ALL, 0, FAR, &[]),
        Some((0, vec![6]))
    );
}

#[test]
fn reservations_in_turn_reproduce_the_chart_under_conservative_backfill() {
    // The lesson: J1 at 150 on 7 nodes; J2 (3 nodes, 120) at 270 on N1 to
    // N3; J3 (5 nodes, 60) at 90 on N1 to N3 and N7 to N8, the hole A
    // leaves before J1; J4 (2 nodes, 180) at 270 on N4 and N5.
    let mut p = chart_profile();
    let plan = |p: &mut Profile, n: u32, limit: u64| {
        let (t, nodes) = p
            .earliest(&whole(n), limit * MIN, &ALL, 0, FAR, &[])
            .unwrap();
        for &node in &nodes {
            p.insert(t, t + limit * MIN, node, ONE);
        }
        (t / MIN, nodes)
    };
    assert_eq!(plan(&mut p, 7, 120), (150, vec![0, 1, 2, 3, 4, 6, 7]));
    assert_eq!(plan(&mut p, 3, 120), (270, vec![0, 1, 2]));
    assert_eq!(plan(&mut p, 5, 60), (90, vec![0, 1, 2, 6, 7]));
    assert_eq!(plan(&mut p, 2, 180), (270, vec![3, 4]));
    // The lesson's `toolong`: J5 at 90 minutes on 2 nodes starts now (it
    // ends as J3 begins); at 91 it waits for 270 (2 nodes) or 240 (1 node).
    let at =
        |p: &Profile, n, limit: u64| p.earliest(&whole(n), limit, &ALL, 0, FAR, &[]).unwrap().0;
    assert_eq!(at(&p, 2, 90 * MIN), 0);
    assert_eq!(at(&p, 2, 90 * MIN + 1), 270 * MIN);
    assert_eq!(at(&p, 1, 90 * MIN + 1), 240 * MIN);
}

#[test]
fn the_lessons_sixteen_node_question() {
    // *Priority, fair share and backfill*, question `headstart`: 16 nodes,
    // 6 until 80 minutes, 4 until 120, 5 until 210, one idle; the head job
    // asks for 12 nodes for 4 hours. Free: 1, then 7, 11, 16. Its
    // reservation starts at 210 minutes.
    let mut p = Profile::new(&nodes(16), 0, 1);
    for (first, count, end) in [(0, 6, 80), (6, 4, 120), (10, 5, 210)] {
        for n in first..first + count {
            p.insert(0, end * MIN, n, ONE);
        }
    }
    let all: Vec<usize> = (0..16).collect();
    let (t, chosen) = p.earliest(&whole(12), 4 * HOUR, &all, 0, FAR, &[]).unwrap();
    assert_eq!(t, 210 * MIN);
    assert_eq!(chosen, (0..12).collect::<Vec<_>>());
}

#[test]
fn the_search_tries_only_nodes_given_and_stops_at_latest() {
    let p = chart_profile();
    // Only N6 and N7 offered: N7 is free now, N6 from 240.
    assert_eq!(
        p.earliest(&whole(2), MIN, &[5, 6], 0, FAR, &[]),
        Some((240 * MIN, vec![5, 6]))
    );
    assert_eq!(
        p.earliest(&whole(2), MIN, &[6, 5], 0, FAR, &[]),
        Some((240 * MIN, vec![6, 5])),
        "in the order given"
    );
    assert_eq!(p.earliest(&whole(2), MIN, &[5, 6], 0, 239 * MIN, &[]), None);
    assert_eq!(
        p.earliest(&whole(2), MIN, &[5, 6], 0, 240 * MIN, &[]),
        Some((240 * MIN, vec![5, 6])),
        "latest is inclusive"
    );
    assert_eq!(
        p.earliest(&whole(9), MIN, &ALL, 0, FAR, &[]),
        None,
        "more nodes than offered"
    );
    // Not before `after`.
    assert_eq!(
        p.earliest(&whole(1), MIN, &ALL, 100 * MIN, FAR, &[]),
        Some((100 * MIN, vec![0]))
    );
}

#[test]
fn the_search_respects_cores_memory_and_gpus_on_each_node() {
    let caps = Cluster::new()
        .nodes("c", 1, 128, 256 * 1024, 0)
        .nodes("g", 1, 56, 480 * 1024, 8)
        .nodes;
    let mut p = Profile::new(&caps, 0, 1);
    // Four sweep trials on g1 for an hour.
    let trial = Res {
        cores: 7,
        mem: 90 * 1024,
        gpus: 1,
    };
    for _ in 0..4 {
        p.insert(0, HOUR, 1, trial);
    }
    let fine_tune = Ask {
        nodes: 1,
        per_node: Res {
            cores: 28,
            mem: 240 * 1024,
            gpus: 4,
        },
        whole: false,
    };
    assert_eq!(
        p.earliest(&fine_tune, HOUR, &[1], 0, FAR, &[]),
        Some((HOUR, vec![1]))
    );
    let small = Ask {
        nodes: 1,
        per_node: Res {
            cores: 28,
            mem: 120 * 1024,
            gpus: 4,
        },
        whole: false,
    };
    assert_eq!(
        p.earliest(&small, HOUR, &[1], 0, FAR, &[]),
        Some((0, vec![1]))
    );
    // A whole-node job needs the node empty.
    let whole_node = Ask {
        whole: true,
        ..small
    };
    assert_eq!(
        p.earliest(&whole_node, HOUR, &[1], 0, FAR, &[]),
        Some((HOUR, vec![1]))
    );
}

#[test]
fn a_window_ends_at_its_limit_rounded_up_to_the_resolution() {
    // Resolution 60: a node busy over [60, 120). A job of 30 s at 0 tests
    // [0, 60) and fits; one of 61 s tests [0, 120) and must wait for 120.
    let mut p = Profile::new(&nodes(1), 0, 60);
    p.insert(60, 120, 0, ONE);
    assert_eq!(p.round(61), 120);
    assert_eq!(p.round(120), 120);
    assert_eq!(p.round(0), 0);
    assert_eq!(
        p.earliest(&whole(1), 30, &[0], 0, FAR, &[]),
        Some((0, vec![0]))
    );
    assert_eq!(
        p.earliest(&whole(1), 60, &[0], 0, FAR, &[]),
        Some((0, vec![0]))
    );
    assert_eq!(
        p.earliest(&whole(1), 61, &[0], 0, FAR, &[]),
        Some((120, vec![0]))
    );
    // At resolution 1 the 61-second job is no better off: [0, 61) overlaps.
    let mut exact = Profile::new(&nodes(1), 0, 1);
    exact.insert(60, 120, 0, ONE);
    assert_eq!(
        exact.earliest(&whole(1), 60, &[0], 0, FAR, &[]),
        Some((0, vec![0]))
    );
    assert_eq!(
        exact.earliest(&whole(1), 61, &[0], 0, FAR, &[]),
        Some((120, vec![0]))
    );
    // And at resolution 60 a job of 30 s starting at 70 ends its window at
    // 120, not at 100.
    let mut q = Profile::new(&nodes(1), 70, 60);
    q.insert(100, 200, 0, ONE);
    assert_eq!(
        q.earliest(&whole(1), 30, &[0], 70, FAR, &[]),
        Some((200, vec![0]))
    );
}

#[test]
fn blocks_keep_their_nodes_from_jobs_and_their_end_is_tried() {
    let p = Profile::new(&nodes(2), 0, 1);
    let blocks = [Block {
        from: 100,
        to: 200,
        nodes: vec![0],
    }];
    // On node 0 only: a job of 150 s overlaps the block if it starts
    // before 200, unless it ends by 100.
    assert_eq!(
        p.earliest(&whole(1), 100, &[0], 0, FAR, &blocks),
        Some((0, vec![0]))
    );
    assert_eq!(
        p.earliest(&whole(1), 150, &[0], 0, FAR, &blocks),
        Some((200, vec![0]))
    );
    // With node 1 offered too, it goes there now.
    assert_eq!(
        p.earliest(&whole(1), 150, &[0, 1], 0, FAR, &blocks),
        Some((0, vec![1]))
    );
}

#[test]
fn a_running_job_holds_its_nodes_until_its_start_plus_its_limit() {
    // Two nodes. Job 1 started at 0 with a limit of 100 minutes on both;
    // it really runs 60. At minute 50, job 2 (both nodes) arrives. The
    // plan must use the end of the limit, 100: not 50 + 100 = 150 (the
    // limit counted from now) and not 60 (the real end, which no scheduler
    // knows).
    let mut sim = sim_with(
        Cluster::uniform(2, 1, 0, 0),
        Config::exact(Policy::Replan),
        vec![
            Job::new(1, 0, 2, 100 * MIN, 60 * MIN),
            Job::new(2, 50 * MIN, 2, 10 * MIN, 10 * MIN),
        ],
    );
    sim.run_until(50 * MIN);
    let r = sim.job(2).unwrap();
    assert_eq!(r.planned, Some(100 * MIN));
    assert_eq!(r.planned_nodes, [0, 1]);
    assert_eq!(r.first_planned, Some(100 * MIN));
    sim.run();
    assert_eq!(
        started(&sim, 2),
        60 * MIN,
        "it starts when job 1 really ends"
    );
    assert_eq!(
        sim.job(2).unwrap().planned,
        None,
        "a started job holds no plan"
    );
}
