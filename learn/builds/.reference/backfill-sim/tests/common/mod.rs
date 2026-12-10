//! What the milestones' tests share: units, the lesson's chart, a
//! seeded workload of early-ending jobs, and an independent check that no
//! node is ever given more than it has.

#![allow(dead_code)]

use backfill::{Cluster, Config, Job, Res, Rng, Sim, State, Time, admit};

pub const MIN: Time = 60;
pub const HOUR: Time = 3600;
pub const DAY: Time = 86_400;

/// A simulation of `cluster` under `config` with `jobs` submitted.
pub fn sim_with(cluster: Cluster, config: Config, jobs: Vec<Job>) -> Sim {
    let mut sim = Sim::new(cluster, config);
    for job in jobs {
        let id = job.id;
        if let Err(e) = sim.submit(job) {
            panic!("job {id} was refused: {e:?}");
        }
    }
    sim
}

/// The same, run to the end.
pub fn run_all(cluster: Cluster, config: Config, jobs: Vec<Job>) -> Sim {
    let mut sim = sim_with(cluster, config, jobs);
    sim.run();
    sim
}

/// When job `id` started; panics if it did not.
pub fn started(sim: &Sim, id: u64) -> Time {
    let r = sim.job(id).unwrap_or_else(|| panic!("no job {id}"));
    r.start
        .unwrap_or_else(|| panic!("job {id} never started ({:?})", r.state))
}

/// The ids of the lesson's chart (*Priority, fair share and backfill*,
/// figure `bf-chart`): A, B and C run, J1 to J5 wait.
pub const A: u64 = 1;
pub const B: u64 = 2;
pub const C: u64 = 3;
pub const J1: u64 = 11;
pub const J2: u64 = 12;
pub const J3: u64 = 13;
pub const J4: u64 = 14;
pub const J5: u64 = 15;

/// The lesson's chart as a simulation, everything submitted at 0 and
/// nothing run yet: 8 nodes (one core each, so a job of n nodes is the
/// lesson's job of n whole nodes); A on 3 nodes, B on 2, C on 1, with
/// limits of 90, 150 and 240 minutes, running `ends` minutes really; the
/// queue J1 (7 nodes, 120 minutes), J2 (3, 120), J3 (5, 60), J4 (2, 180),
/// each running to its limit, and J5 of `j5_nodes` nodes and a limit of
/// `j5_limit` SECONDS. A, B and C are first in the queue, so the pass at 0
/// starts them on N1 to N3, N4 to N5 and N6, as the chart draws them.
pub fn chart(config: Config, j5_nodes: u32, j5_limit: Time, ends: [Time; 3]) -> Sim {
    let mut jobs = Vec::new();
    for (id, nodes, limit, end) in [
        (A, 3, 90, ends[0]),
        (B, 2, 150, ends[1]),
        (C, 1, 240, ends[2]),
    ] {
        jobs.push(Job::new(id, 0, nodes, limit * MIN, end * MIN));
    }
    for (id, nodes, limit) in [(J1, 7, 120), (J2, 3, 120), (J3, 5, 60), (J4, 2, 180)] {
        jobs.push(Job::new(id, 0, nodes, limit * MIN, limit * MIN));
    }
    jobs.push(Job::new(J5, 0, j5_nodes, j5_limit, j5_limit));
    sim_with(Cluster::uniform(8, 1, 0, 0), config, jobs)
}

/// The chart with A, B and C running to their limits.
pub fn chart_to_limits(config: Config, j5_nodes: u32, j5_limit: Time) -> Sim {
    chart(config, j5_nodes, j5_limit, [90, 150, 240])
}

/// Panics if, at any time, the jobs on a node hold more cores, memory or
/// GPUs than it has, or a job runs on a node outside its partition, or
/// longer than its limit. Worked out from the records alone.
pub fn check_capacity(sim: &Sim) {
    let cluster = sim.cluster();
    let records = sim.records();
    for (n, node) in cluster.nodes.iter().enumerate() {
        let mut on: Vec<(Time, Time, Res)> = Vec::new();
        for r in &records {
            if let (Some(s), Some(e)) = (r.start, r.end.or(Some(Time::MAX)))
                && r.nodes.contains(&n)
            {
                let admitted = admit(cluster, &r.job).expect("a job that ran was admitted");
                assert!(
                    admitted.eligible.contains(&n),
                    "job {} ran on node {n}, outside its partition",
                    r.job.id
                );
                assert!(
                    e == Time::MAX || e - s <= r.limit,
                    "job {} ran past its limit",
                    r.job.id
                );
                on.push((s, e, admitted.ask.take_on(node)));
            }
        }
        for &(t, _, _) in &on {
            let mut used = Res::default();
            for (s, e, take) in &on {
                if *s <= t && t < *e {
                    used = used.plus(take);
                }
            }
            assert!(
                Res::of(node).covers(&used),
                "node {} is over-committed at {t}: {used:?} of {:?}",
                node.name,
                Res::of(node)
            );
        }
    }
}

/// `n` jobs on a cluster of `nodes` one-core nodes, from `seed`: sizes 1
/// to `nodes`, limits of 1 to 120 minutes, real runs from a tenth of the
/// limit to all of it (a tenth longer: timeouts), arrivals 0 to 40
/// minutes apart (about as much work as the nodes can do), users u1 to u3 in accounts a1 and a2.
pub fn random_jobs(seed: u64, n: u64, nodes: u32) -> Vec<Job> {
    let mut rng = Rng::new(seed);
    let mut submit = 0;
    (1..=n)
        .map(|id| {
            submit += rng.below(40 * MIN);
            let size = 1 + rng.below(u64::from(nodes)) as u32;
            let limit = MIN * (1 + rng.below(120));
            let run = if rng.chance(0.1) {
                limit + 1
            } else {
                (limit / 10).max(1) + rng.below(limit - (limit / 10).max(1) + 1)
            };
            let user = 1 + rng.below(3);
            let account = if user == 1 { "a1" } else { "a2" };
            Job::new(id, submit, size, limit, run).by(account, &format!("u{user}"))
        })
        .collect()
}

/// Every job of `sim` ended.
pub fn all_ended(sim: &Sim) -> bool {
    sim.records()
        .iter()
        .all(|r| matches!(r.state, State::Completed | State::Timeout))
}
