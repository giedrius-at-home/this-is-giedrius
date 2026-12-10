//! Milestone 6: the multifactor priority, decayed usage, and fair share
//! by the classic formula and by Fair Tree, with the numbers of
//! *Priority, fair share and backfill*.

mod common;

use std::collections::BTreeMap;

use backfill::priority::{self, Assoc};
use backfill::{
    Account, Algorithm, Cluster, Config, Factors, Job, Partition, Policy, PriorityConfig, Refusal,
    Sim, Weights,
};
use common::*;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

/// The weights of the lesson's worked example.
const LESSON: Weights = Weights {
    age: 1000,
    fairshare: 5000,
    job_size: 1000,
    partition: 0,
};

#[test]
fn the_priority_is_the_weighted_sum_cut_to_a_whole_number() {
    // The lesson: the sweep trial waited 30 hours of a PriorityMaxAge of 7
    // days, fair share 0.5, 1 node and 16 cores of 32 nodes and 2048
    // cores: 178.6 + 2500 + 19.5 = 2698.1, and the source keeps 2698.
    let trial = Factors {
        age: priority::age_factor(30 * HOUR, 7 * DAY),
        fairshare: 0.5,
        job_size: priority::size_factor(1, 16, 32, 2048),
        partition: 0.0,
    };
    assert_eq!(trial.job_size, 0.01953125);
    assert_eq!(priority::priority(&trial, &LESSON), 2698);
    // The fine-tune: 2 hours, fair share 1.0, 64 cores: 5043.
    let fine = Factors {
        age: priority::age_factor(2 * HOUR, 7 * DAY),
        fairshare: 1.0,
        job_size: priority::size_factor(1, 64, 32, 2048),
        partition: 0.0,
    };
    assert_eq!(priority::priority(&fine, &LESSON), 5043);
    // Every weight 0, the default: priority 1, never 0.
    assert_eq!(priority::priority(&fine, &Weights::default()), 1);
}

#[test]
fn age_stops_growing_at_priority_max_age() {
    assert_eq!(priority::age_factor(0, 7 * DAY), 0.0);
    assert_eq!(priority::age_factor(7 * DAY, 7 * DAY), 1.0);
    assert_eq!(priority::age_factor(8 * DAY, 7 * DAY), 1.0, "capped at 1");
    assert_eq!(
        priority::age_factor(5, 0),
        1.0,
        "PriorityMaxAge 0: always 1"
    );
}

#[test]
fn usage_halves_every_half_life_of_elapsed_time() {
    // The lesson: 10 000 core-hours, 14 days, a half-life of 7: 2 500.
    assert!(close(priority::decay(10_000.0, 14 * DAY, 7 * DAY), 2500.0));
    assert!(close(priority::decay(10_000.0, 7 * DAY, 7 * DAY), 5000.0));
    assert_eq!(
        priority::decay(10_000.0, 14 * DAY, 0),
        10_000.0,
        "half-life 0: no decay"
    );
    // In steps or at once, the same.
    let mut u = 10_000.0;
    for _ in 0..14 {
        u = priority::decay(u, DAY, 7 * DAY);
    }
    assert!(close(u, 2500.0));
}

fn usage(entries: &[(&str, &str, f64)]) -> BTreeMap<Assoc, f64> {
    entries
        .iter()
        .map(|&(a, u, x)| ((a.to_owned(), u.to_owned()), x))
        .collect()
}

fn factor(map: &BTreeMap<Assoc, f64>, account: &str, user: &str) -> f64 {
    map[&(account.to_owned(), user.to_owned())]
}

#[test]
fn the_classic_factor_is_two_to_the_minus_effective_usage_over_shares() {
    // Accounts A (60 shares; a1 1 share, a2 3) and B (40; b1). Usage 30,
    // 10 and 60. S(a1) = 0.25 × 0.6 = 0.15, UE(a1) = 0.3 + (0.4 − 0.3) ×
    // 0.25 = 0.325; S(a2) = 0.45, UE(a2) = 0.1 + 0.3 × 0.75 = 0.325;
    // S(b1) = 0.4, UE(b1) = 0.6.
    let accounts = [
        Account::new("A", 60).user("a1", 1).user("a2", 3),
        Account::new("B", 40).user("b1", 1),
    ];
    let f = priority::classic(
        &accounts,
        &usage(&[("A", "a1", 30.0), ("A", "a2", 10.0), ("B", "b1", 60.0)]),
    );
    assert!(close(factor(&f, "A", "a1"), 2f64.powf(-0.325 / 0.15)));
    assert!((factor(&f, "A", "a1") - 0.22272).abs() < 1e-5);
    assert!((factor(&f, "A", "a2") - 0.60616).abs() < 1e-5);
    assert!(close(factor(&f, "B", "b1"), 2f64.powf(-1.5)));
    // The lesson's one user who used everything with half the shares:
    // 2^(−1/0.5) = 0.25; and no usage at all: 1.0 for everyone.
    let two = [
        Account::new("mobility", 1).user("u1", 1),
        Account::new("vision", 1).user("u2", 1),
    ];
    let f = priority::classic(&two, &usage(&[("mobility", "u1", 5.0)]));
    assert!(close(factor(&f, "mobility", "u1"), 0.25));
    assert!(close(factor(&f, "vision", "u2"), 1.0));
    let f = priority::classic(&two, &BTreeMap::new());
    assert!(close(factor(&f, "mobility", "u1"), 1.0));
}

#[test]
fn fair_tree_ranks_the_group_that_used_less_first() {
    // The lesson: two groups, equal shares, one user each: the one that
    // used less gets 2/2 = 1.0, the other 1/2 = 0.5, however close.
    let two = [
        Account::new("mobility", 1).user("u1", 1),
        Account::new("vision", 1).user("u2", 1),
    ];
    let f = priority::fair_tree(
        &two,
        &usage(&[("mobility", "u1", 51.0), ("vision", "u2", 49.0)]),
    );
    assert_eq!(factor(&f, "vision", "u2"), 1.0);
    assert_eq!(factor(&f, "mobility", "u1"), 0.5);
    // Every account of an account above every account of a lower one:
    // three users in a, one in b; b used everything.
    let accounts = [
        Account::new("a", 1).user("x", 1).user("y", 1).user("z", 1),
        Account::new("b", 1).user("w", 1),
    ];
    let f = priority::fair_tree(&accounts, &usage(&[("a", "x", 10.0), ("b", "w", 1000.0)]));
    // a's LF is 0.5 / (10/1010), b's 0.5 / (1000/1010): a first. In a, y
    // and z have no usage (LF infinite, tied: both rank 4) and x ranks 2.
    assert_eq!(factor(&f, "a", "y"), 1.0);
    assert_eq!(factor(&f, "a", "z"), 1.0);
    assert_eq!(
        factor(&f, "a", "x"),
        0.5,
        "the rank it would have had without the tie: 2 of 4"
    );
    assert_eq!(factor(&f, "b", "w"), 0.25);
}

#[test]
fn fair_tree_ties_share_a_rank() {
    // One account, three users with no usage: all tie at 3/3.
    let one = [Account::new("a", 1).user("x", 1).user("y", 1).user("z", 1)];
    let f = priority::fair_tree(&one, &BTreeMap::new());
    assert!(["x", "y", "z"].iter().all(|u| factor(&f, "a", u) == 1.0));
    // x used something; y and z tie at 3, x gets 1: 1/3.
    let f = priority::fair_tree(&one, &usage(&[("a", "x", 5.0)]));
    assert_eq!(factor(&f, "a", "y"), 1.0);
    assert_eq!(factor(&f, "a", "x"), 1.0 / 3.0);
}

#[test]
fn fair_tree_merges_accounts_with_equal_level_fairshare() {
    // P (x, w) and Q (z), equal shares and equal usage: both LF 1, merged,
    // and their users sorted together: x (LF 0.5/0.25 = 2) first, then z
    // (1), then w (0.5/0.75 = 0.67). Not merged, P's users would both come
    // before z or both after it. The merge is `fair_tree.html`'s rule;
    // `fair_tree.c` at tag `slurm-26-11-0-1` does not merge (see
    // `priority::fair_tree`).
    let accounts = [
        Account::new("P", 1).user("x", 1).user("w", 1),
        Account::new("Q", 1).user("z", 1),
    ];
    let f = priority::fair_tree(
        &accounts,
        &usage(&[("P", "x", 10.0), ("P", "w", 30.0), ("Q", "z", 40.0)]),
    );
    assert_eq!(factor(&f, "P", "x"), 1.0);
    assert_eq!(factor(&f, "Q", "z"), 2.0 / 3.0);
    assert_eq!(factor(&f, "P", "w"), 1.0 / 3.0);
}

/// Two groups with one user each, `mobility` (u1) and `vision` (u2).
fn groups(weights: Weights) -> PriorityConfig {
    PriorityConfig {
        weights,
        accounts: vec![
            Account::new("mobility", 50).user("u1", 1),
            Account::new("vision", 50).user("u2", 1),
        ],
        ..PriorityConfig::default()
    }
}

#[test]
fn the_simulator_computes_the_lessons_priorities() {
    // 32 nodes of 64 cores. A blocker of mobility's fills them for 40
    // hours, so mobility has usage and vision none: Fair Tree gives 0.5
    // and 1.0. The trial (mobility, 16 cores) arrives at 0, the fine-tune
    // (vision, 64 cores) at 28 hours. At 30 hours: 2698 and 5043.
    let config = Config {
        priority: groups(LESSON),
        ..Config::exact(Policy::Replan)
    };
    let mut sim = sim_with(
        Cluster::uniform(32, 64, 0, 0),
        config,
        vec![
            Job::new(1, 0, 32, 40 * HOUR, 40 * HOUR)
                .cores(64)
                .by("mobility", "u1"),
            Job::new(2, 0, 1, HOUR, HOUR).cores(16).by("mobility", "u1"),
            Job::new(3, 28 * HOUR, 1, HOUR, HOUR)
                .cores(64)
                .by("vision", "u2"),
        ],
    );
    sim.run_until(30 * HOUR);
    assert_eq!(sim.fairshare("mobility", "u1"), 0.5);
    assert_eq!(sim.fairshare("vision", "u2"), 1.0);
    let f = sim.factors(2).unwrap();
    assert!(close(f.age, 30.0 / 168.0));
    assert_eq!(f.job_size, 0.01953125);
    assert_eq!(sim.priority(2), Some(2698));
    assert_eq!(sim.priority(3), Some(5043));
    assert_eq!(sim.queue(), [3, 2]);
    assert_eq!(sim.priority(1), None, "a running job has no priority here");
}

#[test]
fn the_partition_factor_is_its_job_factor_over_the_largest() {
    let cluster = Cluster::new()
        .nodes("n", 1, 4, 0, 0)
        .partition(Partition::new("cpu", vec![0]))
        .partition(Partition::new("gpu", vec![0]).job_factor(2))
        .partition(Partition::new("interactive", vec![0]).job_factor(4));
    let mut jobs = vec![Job::new(1, 0, 1, HOUR, HOUR).cores(4).partition("cpu")];
    for (id, p) in [(2, "cpu"), (3, "gpu"), (4, "interactive")] {
        jobs.push(Job::new(id, 0, 1, HOUR, HOUR).partition(p));
    }
    let mut sim = sim_with(cluster, Config::exact(Policy::Fcfs), jobs);
    sim.run_until(0);
    let part = |id| sim.factors(id).unwrap().partition;
    assert_eq!([part(2), part(3), part(4)], [0.25, 0.5, 1.0]);
}

#[test]
fn fair_share_reorders_the_queue() {
    // One node of 64 cores. mobility's blocker holds it for 30 hours; the
    // trial (mobility, 16 cores) waits from 0, the fine-tune (vision, 64)
    // from 28 hours. At 30 hours the node frees and one of them starts.
    // Age alone (1000): the trial, 178.6 to 11.9. With a fair-share weight
    // of 500, the fine-tune: 11.9 + 500 = 511.9 against 178.6 + 250.
    let first = |fairshare| {
        let config = Config {
            priority: groups(Weights {
                age: 1000,
                fairshare,
                ..Weights::default()
            }),
            ..Config::exact(Policy::Fcfs)
        };
        let sim = run_all(
            Cluster::uniform(1, 64, 0, 0),
            config,
            vec![
                Job::new(1, 0, 1, 30 * HOUR, 30 * HOUR)
                    .cores(64)
                    .by("mobility", "u1"),
                Job::new(2, 0, 1, HOUR, HOUR).cores(16).by("mobility", "u1"),
                Job::new(3, 28 * HOUR, 1, HOUR, HOUR)
                    .cores(64)
                    .by("vision", "u2"),
            ],
        );
        if started(&sim, 2) == 30 * HOUR { 2 } else { 3 }
    };
    assert_eq!(first(0), 2);
    assert_eq!(first(500), 3);
}

/// mobility's usage after a job of 64 cores ran from 0 to 3600, with
/// vision's jobs of `extra` seconds coming and going all the while.
fn usage_after_an_hour(extra: Option<u64>) -> f64 {
    let mut jobs = vec![Job::new(1, 0, 1, HOUR, HOUR).cores(64).by("mobility", "u1")];
    if let Some(gap) = extra {
        let mut t = 0;
        let mut id = 10;
        while t < HOUR {
            jobs.push(Job::new(id, t, 1, gap, gap).cores(1).by("vision", "u2"));
            t += gap + 1;
            id += 1;
        }
    }
    let mut sim = sim_with(
        Cluster::uniform(2, 64, 0, 0),
        Config {
            priority: groups(Weights::default()),
            ..Config::exact(Policy::Replan)
        },
        jobs,
    );
    sim.run_until(HOUR);
    sim.usage("mobility", "u1")
}

#[test]
fn usage_is_charged_and_decayed_by_calc_period_not_by_event() {
    // PriorityCalcPeriod 5 minutes: twelve charges of 64 × 300
    // core-seconds, each decayed with the rest at every period:
    // 19 200 × (d + d² + … + d¹²), d = 0.5^(300 / 604 800).
    let d = 0.5f64.powf(300.0 / (7.0 * 86_400.0));
    let expected: f64 = (1..=12).map(|k| 19_200.0 * d.powi(k)).sum();
    assert!((expected - 229_885.83).abs() < 0.01);
    assert!(close(usage_after_an_hour(None), expected));
    assert!(
        close(usage_after_an_hour(Some(7)), expected),
        "hundreds of other events in the hour change nothing"
    );
    assert!(close(usage_after_an_hour(Some(299)), expected));
}

#[test]
fn a_job_outside_the_tree_is_refused_and_classic_can_be_chosen() {
    let config = Config {
        priority: PriorityConfig {
            algorithm: Algorithm::Classic,
            ..groups(Weights::default())
        },
        ..Config::exact(Policy::Replan)
    };
    let mut sim = Sim::new(Cluster::uniform(1, 64, 0, 0), config);
    assert_eq!(
        sim.submit(Job::new(1, 0, 1, HOUR, HOUR).by("vision", "u1")),
        Err(Refusal::NoAssociation {
            account: "vision".to_owned(),
            user: "u1".to_owned()
        })
    );
    sim.submit(Job::new(2, 0, 1, HOUR, HOUR).cores(64).by("mobility", "u1"))
        .unwrap();
    sim.run_until(HOUR);
    // mobility used everything with half the shares: 2^(−1/0.5).
    assert!(close(sim.fairshare("mobility", "u1"), 0.25));
    assert!(close(sim.fairshare("vision", "u2"), 1.0));
}

#[test]
fn the_weighted_sum_is_cut_not_rounded() {
    // An hour of 7 days at an age weight of 1000: 1000 / 168 = 5.95.
    let f = Factors {
        age: priority::age_factor(HOUR, 7 * DAY),
        ..Factors::default()
    };
    let w = Weights {
        age: 1000,
        ..Weights::default()
    };
    assert_eq!(priority::priority(&f, &w), 5);
}

#[test]
fn an_account_with_no_shares_ranks_last_even_with_no_usage() {
    // A has 0 shares and no usage: S = 0 makes its LF 0, before U = 0
    // could make it infinite. B, which has used something, ranks first.
    let accounts = [
        Account::new("A", 0).user("a", 1),
        Account::new("B", 1).user("b", 1),
    ];
    let f = priority::fair_tree(&accounts, &usage(&[("B", "b", 10.0)]));
    assert_eq!(f[&("A".to_owned(), "a".to_owned())], 0.5);
    assert_eq!(f[&("B".to_owned(), "b".to_owned())], 1.0);
}
