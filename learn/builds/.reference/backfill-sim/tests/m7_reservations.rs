//! Milestone 7: advance reservations, as `reservations.html` (Slurm
//! 26.11) describes them: a maintenance window that drains the nodes, and
//! a window kept for one account.

mod common;

use backfill::{Cluster, Config, Job, Policy, Refusal, Reservation, ResvError, Sim, State};
use common::*;

#[test]
fn a_reservation_must_be_well_formed_and_overlap_nothing() {
    let mut sim = sim_with(
        Cluster::uniform(4, 1, 0, 0),
        Config::exact(Policy::Replan),
        vec![Job::new(1, 0, 1, 1000, 1000)],
    );
    sim.run_until(100);
    let r = |name, start, end, nodes: Vec<usize>| Reservation::new(name, start, end, nodes);
    assert_eq!(
        sim.reserve(r("a", 500, 500, vec![1])),
        Err(ResvError::Empty)
    );
    assert_eq!(sim.reserve(r("a", 500, 600, vec![])), Err(ResvError::Empty));
    assert_eq!(
        sim.reserve(r("a", 500, 600, vec![4])),
        Err(ResvError::UnknownNode(4))
    );
    assert_eq!(sim.reserve(r("a", 99, 600, vec![1])), Err(ResvError::Past));
    assert_eq!(
        sim.reserve(r("a", 500, 600, vec![0])),
        Err(ResvError::Busy(1)),
        "job 1 may run on node 0 until 1000"
    );
    assert_eq!(
        sim.reserve(r("a", 1000, 1100, vec![0])),
        Ok(()),
        "job 1's limit ends at 1000"
    );
    assert_eq!(
        sim.reserve(r("a", 2000, 2100, vec![1])),
        Err(ResvError::Duplicate("a".to_owned()))
    );
    assert_eq!(
        sim.reserve(r("b", 1099, 1200, vec![0, 1])),
        Err(ResvError::Overlaps("a".to_owned()))
    );
    assert_eq!(
        sim.reserve(r("b", 1100, 1200, vec![0])),
        Ok(()),
        "they touch, half-open"
    );
    assert_eq!(
        sim.reserve(r("c", 1000, 1100, vec![1])),
        Ok(()),
        "other nodes, same time"
    );
}

#[test]
fn maintenance_drains_the_nodes_and_short_jobs_still_backfill() {
    // `reservations.html`: "As the reservation time approaches, only jobs
    // that can complete by the reservation time will be initiated." Four
    // nodes, maintenance from 1000 to 2000 on all of them. Job 1 (4 nodes,
    // 1200 s) cannot end by 1000: it is planned for 2000, though the nodes
    // are idle now. Job 2 (2 nodes, 900 s) and job 3 (2 nodes, exactly
    // 1000 s) end by 1000 and start at 0. Job 4 (1 node, 1001 s) fits
    // neither before the window nor beside job 1 after it: 3200.
    let mut sim = Sim::new(Cluster::uniform(4, 1, 0, 0), Config::exact(Policy::Replan));
    sim.reserve(Reservation::new("maint", 1000, 2000, vec![0, 1, 2, 3]))
        .unwrap();
    for job in [
        Job::new(1, 0, 4, 1200, 1200),
        Job::new(2, 0, 2, 900, 900),
        Job::new(3, 0, 2, 1000, 1000),
        Job::new(4, 0, 1, 1001, 1001),
    ] {
        sim.submit(job).unwrap();
    }
    sim.run_until(0);
    assert_eq!(sim.job(1).unwrap().planned, Some(2000));
    sim.run();
    assert_eq!([1, 2, 3, 4].map(|id| started(&sim, id)), [2000, 0, 0, 3200]);
    for r in sim.records() {
        let (s, e) = (r.start.unwrap(), r.end.unwrap());
        assert!(
            e <= 1000 || s >= 2000,
            "job {} ran in the maintenance window",
            r.job.id
        );
    }
    check_capacity(&sim);
}

#[test]
fn a_blocked_job_starts_the_second_the_window_ends() {
    // One node, maintenance from 0 to 500; a job arrives at 10. Nothing
    // else happens: the end of the reservation must wake the scheduler.
    let mut sim = Sim::new(Cluster::uniform(1, 1, 0, 0), Config::exact(Policy::Fcfs));
    sim.reserve(Reservation::new("maint", 0, 500, vec![0]))
        .unwrap();
    sim.submit(Job::new(1, 10, 1, 50, 50)).unwrap();
    sim.run();
    assert_eq!(started(&sim, 1), 500);
}

#[test]
fn at_a_resolution_the_window_is_widened_outward() {
    // bf_resolution=60: a reservation of [100, 530) blocks [60, 540). A
    // job of 50 s arriving at 0 would end at 50, but its window is [0,
    // 60): it fits. One of 61 s does not, and waits for 540.
    let run = |limit| {
        let config = Config {
            bf_resolution: 60,
            ..Config::exact(Policy::Replan)
        };
        let mut sim = Sim::new(Cluster::uniform(1, 1, 0, 0), config);
        sim.reserve(Reservation::new("maint", 100, 530, vec![0]))
            .unwrap();
        sim.submit(Job::new(1, 0, 1, limit, limit)).unwrap();
        sim.run();
        started(&sim, 1)
    };
    assert_eq!(run(50), 0);
    assert_eq!(run(60), 0);
    assert_eq!(run(61), 540);
}

/// Four nodes; nodes 2 and 3 kept for account `teach` from 100 to 400.
fn course(policy: Policy) -> Sim {
    let mut sim = Sim::new(Cluster::uniform(4, 1, 0, 0), Config::exact(policy));
    sim.reserve(Reservation::new("course", 100, 400, vec![2, 3]).account("teach"))
        .unwrap();
    sim
}

#[test]
fn only_the_reservations_accounts_may_use_it_and_only_inside_it() {
    let mut sim = course(Policy::Fcfs);
    let member = |id, nodes, limit| {
        Job::new(id, 0, nodes, limit, limit)
            .by("teach", "t1")
            .reservation("course")
    };
    assert_eq!(
        sim.submit(member(1, 1, 60).reservation("lab")),
        Err(Refusal::NoSuchReservation("lab".to_owned()))
    );
    assert_eq!(
        sim.submit(member(1, 1, 60).by("research", "r1")),
        Err(Refusal::NotPermitted("course".to_owned()))
    );
    assert_eq!(
        sim.submit(member(1, 1, 301)),
        Err(Refusal::OutlastsReservation("course".to_owned())),
        "300 s of reservation, 301 s of limit"
    );
    assert_eq!(
        sim.submit(member(1, 3, 60)),
        Err(Refusal::TooBig {
            asked: 3,
            eligible: 2
        }),
        "the reservation has 2 nodes"
    );
    assert!(sim.job(1).is_none());
}

#[test]
fn a_member_runs_on_the_reserved_nodes_from_the_start_and_others_go_around() {
    // Job 1 (teach, 2 nodes, 300 s) starts at 100 on nodes 2 and 3, not at
    // 0 though they are idle. Job 2 (2 nodes, 1000 s) takes nodes 0 and 1
    // at 0. Job 3 (1 node, 1000 s) would cross the window on node 2 or 3:
    // it waits until 400. Job 4 (1 node, 100 s) ends as the window opens:
    // it starts at 0 on node 2. (Under FCFS job 3 would hold job 4 back.)
    let mut sim = course(Policy::Replan);
    for job in [
        Job::new(1, 5, 2, 300, 300)
            .by("teach", "t1")
            .reservation("course"),
        Job::new(2, 0, 2, 1000, 1000),
        Job::new(3, 0, 1, 1000, 1000),
        Job::new(4, 0, 1, 100, 100),
    ] {
        sim.submit(job).unwrap();
    }
    sim.run_until(5);
    assert_eq!(
        sim.queue(),
        [1, 3],
        "a job with a reservation comes first, though it arrived last"
    );
    sim.run();
    assert_eq!(
        (started(&sim, 1), sim.job(1).unwrap().nodes.as_slice()),
        (100, &[2usize, 3][..])
    );
    assert_eq!(
        (started(&sim, 2), sim.job(2).unwrap().nodes.as_slice()),
        (0, &[0usize, 1][..])
    );
    assert_eq!(started(&sim, 3), 400);
    assert_eq!(
        (started(&sim, 4), sim.job(4).unwrap().nodes.as_slice()),
        (0, &[2usize][..])
    );
    check_capacity(&sim);
}

#[test]
fn a_member_that_cannot_end_inside_the_window_never_starts() {
    // Node 0 kept for a1 from 100 to 200. Job 1 (limit 100, runs 50) runs
    // 100 to 150. Job 2 (limit 100) could start at 150 but would end at
    // 250: "The job must be contained completely within the named
    // reservation." It never starts.
    let mut sim = Sim::new(Cluster::uniform(1, 1, 0, 0), Config::exact(Policy::Replan));
    sim.reserve(Reservation::new("r", 100, 200, vec![0]).account("a1"))
        .unwrap();
    sim.submit(Job::new(1, 0, 1, 100, 50).reservation("r"))
        .unwrap();
    sim.submit(Job::new(2, 0, 1, 100, 100).reservation("r"))
        .unwrap();
    sim.run();
    assert_eq!(started(&sim, 1), 100);
    let r = sim.job(2).unwrap();
    assert_eq!((r.state, r.start), (State::Pending, None));
}

#[test]
fn a_running_job_that_will_end_early_still_blocks_by_its_limit() {
    // Job 1 runs 200 s of a 1000 s limit: no scheduler knows it ends at
    // 200, so [500, 600) on its node is refused.
    let mut sim = sim_with(
        Cluster::uniform(1, 1, 0, 0),
        Config::exact(Policy::Replan),
        vec![Job::new(1, 0, 1, 1000, 200)],
    );
    sim.run_until(100);
    assert_eq!(
        sim.reserve(Reservation::new("m", 500, 600, vec![0])),
        Err(ResvError::Busy(1))
    );
}
