//! Milestone 5: ranks that train together. `cargo test --test m5_ddp`

mod common;

use std::io;

use common::{bits, on_ranks, sent, within};
use grad_average::{
    Algorithm, Config, Counters, DataSet, DistributedSampler, InMemory, Rank, Replica, Sgd, State,
    Trainer, Transport, Weighting, data_parallel_step, fingerprint, gradient_sum, in_memory,
    largest_difference, tcp_mesh, train,
};

/// What a rank went through: its weights' fingerprint and its loss after
/// every step, and its end.
struct Run {
    fingerprints: Vec<u64>,
    losses: Vec<f32>,
    state: State,
    counters: Counters,
}

/// Every rank of `transports` steps `steps` times over `tickets` tickets.
fn run<T: Transport + 'static>(
    transports: Vec<T>,
    tickets: usize,
    config: Config,
    steps: usize,
) -> Vec<Run> {
    within("ranks training", move || {
        on_ranks(transports, move |t| {
            let data = DataSet::new(tickets);
            let mut rank = Rank::new(t, tickets, config, State::new(&config));
            let mut fingerprints = Vec::new();
            let mut losses = Vec::new();
            for _ in 0..steps {
                losses.push(rank.step(&data).expect("a step"));
                fingerprints.push(fingerprint(&rank.state.params));
            }
            Run {
                fingerprints,
                losses,
                counters: rank.transport.counters(),
                state: rank.state,
            }
        })
    })
}

fn config(batch: usize, algorithm: Algorithm) -> Config {
    Config {
        batch,
        algorithm,
        seed: 2,
        ..Config::DEFAULT
    }
}

#[test]
fn a_rank_has_its_samplers_share() {
    let mut ranks = in_memory(3);
    let t = ranks.remove(1);
    let c = Config {
        drop_last: true,
        ..config(8, Algorithm::Ring)
    };
    let rank = Rank::new(t, 100, c, State::new(&c));
    assert_eq!(
        rank.sampler,
        DistributedSampler::new(100, 3, 1, 2, true, true)
    );
    assert_eq!(rank.state, State::new(&c));
}

#[test]
fn every_rank_holds_the_same_bits_after_every_step() {
    for algorithm in [Algorithm::OneRank, Algorithm::Tree, Algorithm::Ring] {
        let runs = run(in_memory(3), 192, config(8, algorithm), 10);
        for (r, one) in runs.iter().enumerate() {
            assert_eq!(
                one.fingerprints, runs[0].fingerprints,
                "{algorithm:?}: rank {r}, step by step"
            );
            assert_eq!(
                one.state, runs[0].state,
                "{algorithm:?}: rank {r}'s whole state"
            );
        }
        assert_eq!(runs[0].state.step, 10);
    }
}

#[test]
fn through_one_rank_four_ranks_are_milestone_threes_one_process() {
    // 256 tickets: 64 a rank, 8 batches of 8 an epoch, two epochs.
    let c = config(8, Algorithm::OneRank);
    let runs = run(in_memory(4), 256, c, 16);
    let data = DataSet::new(256);
    let mut one = Trainer::new(Config {
        batch: 32,
        parts: 4,
        ..c
    });
    for step in 0..16 {
        one.step(&data);
        assert_eq!(
            runs[0].fingerprints[step],
            fingerprint(&one.state.params),
            "step {step}: 4 ranks of 8 against one process of 32 in 4 parts"
        );
    }
    assert_eq!(bits(&runs[2].state.velocity), bits(&one.state.velocity));
    assert_eq!(
        (runs[0].state.epoch, runs[0].state.next),
        (one.state.epoch, one.state.next)
    );
}

#[test]
fn padded_shares_and_short_batches_are_weighted_by_their_count() {
    // 250 tickets on 4 ranks: 63 each (2 padded), batches of 8, 8, ... 7:
    // the last batch of an epoch holds 7 a rank, 28 in all. Against
    // milestone 3's replicas fed the same shards.
    let c = config(8, Algorithm::OneRank);
    let runs = run(in_memory(4), 250, c, 18);
    let data = DataSet::new(250);
    let samplers: Vec<_> = (0..4)
        .map(|r| DistributedSampler::new(250, 4, r, 2, true, false))
        .collect();
    let mut replicas = vec![Replica::from_state(&State::new(&c)); 4];
    let mut step = 0;
    'run: for epoch in 0..3 {
        let shares: Vec<Vec<usize>> = samplers.iter().map(|s| s.indices(epoch)).collect();
        for j in 0..8 {
            if step == 18 {
                break 'run;
            }
            let shards: Vec<&[usize]> = shares
                .iter()
                .map(|s| &s[j * 8..(j * 8 + 8).min(63)])
                .collect();
            data_parallel_step(
                &mut replicas,
                &data,
                &shards,
                Weighting::ByCount,
                &Sgd::of(&c),
            );
            assert_eq!(
                runs[1].fingerprints[step],
                fingerprint(&replicas[0].params),
                "epoch {epoch}, batch {j}: the ranks against the replicas"
            );
            step += 1;
        }
    }
    assert_eq!((runs[0].state.epoch, runs[0].state.next), (2, 2));
}

#[test]
fn at_two_ranks_every_algorithm_gives_the_same_bits() {
    let fp = |a: Algorithm| {
        run(in_memory(2), 128, config(8, a), 8)[0]
            .fingerprints
            .clone()
    };
    let one = fp(Algorithm::OneRank);
    assert_eq!(fp(Algorithm::Tree), one, "tree");
    assert_eq!(fp(Algorithm::Ring), one, "ring");
}

#[test]
fn at_four_ranks_the_ring_and_the_tree_differ_only_in_rounding() {
    let end = |a: Algorithm| run(in_memory(4), 256, config(8, a), 8).swap_remove(0).state;
    let one = end(Algorithm::OneRank);
    for a in [Algorithm::Tree, Algorithm::Ring] {
        let d = largest_difference(&end(a).params, &one.params);
        assert!(d < 1e-5, "{a:?} is {d} away from the sum in rank order");
    }
}

#[test]
fn tcp_trains_to_the_bits_of_the_channels() {
    for a in [Algorithm::Ring, Algorithm::Tree] {
        let tcp = run(tcp_mesh(3).expect("a mesh"), 150, config(8, a), 6);
        let mem = run(in_memory(3), 150, config(8, a), 6);
        for r in 0..3 {
            assert_eq!(tcp[r].fingerprints, mem[r].fingerprints, "{a:?}, rank {r}");
            assert_eq!(
                tcp[r].counters, mem[r].counters,
                "{a:?}, rank {r}'s counters"
            );
        }
    }
}

#[test]
fn only_the_gradient_travels_once_a_step() {
    // 9 352 values: on a ring of 4, chunks of 2 338, 6 messages a step.
    let steps = 5;
    let ring = run(in_memory(4), 256, config(8, Algorithm::Ring), steps);
    for (r, rank) in ring.iter().enumerate() {
        assert_eq!(
            sent(&[rank.counters]),
            [(6 * steps as u64, 6 * 2_338 * 4 * steps as u64)],
            "ring, rank {r}: 2(P − 1)·n/P bytes a step"
        );
    }
    let tree = run(in_memory(4), 256, config(8, Algorithm::Tree), steps);
    let per_step: Vec<(u64, u64)> = tree
        .iter()
        .map(|t| {
            (
                t.counters.sent_messages / steps as u64,
                t.counters.sent_bytes / steps as u64,
            )
        })
        .collect();
    assert_eq!(
        per_step,
        [(2, 2 * 37_408), (2, 2 * 37_408), (1, 37_408), (1, 37_408)],
        "tree"
    );
}

#[test]
fn a_step_returns_the_ranks_own_mean_loss() {
    let c = config(8, Algorithm::Ring);
    let runs = run(in_memory(2), 64, c, 1);
    let data = DataSet::new(64);
    let share = DistributedSampler::new(64, 2, 1, 2, true, false).indices(0);
    let g = gradient_sum(&State::new(&c).params, &data, &share[..8]);
    assert_eq!(runs[1].losses[0].to_bits(), (g.loss_sum / 8.0).to_bits());
}

#[test]
fn train_runs_every_rank_to_its_end() {
    let c = config(8, Algorithm::Ring);
    let data = DataSet::new(96);
    let state = State::new(&c);
    let ends = within("train", move || {
        train(in_memory(3), &data, c, &state, 7).expect("training")
    });
    let runs = run(in_memory(3), 96, c, 7);
    assert_eq!(ends.len(), 3);
    for (r, end) in ends.iter().enumerate() {
        assert_eq!(end.state, runs[r].state, "rank {r}");
        assert_eq!(end.losses, runs[r].losses);
        assert_eq!(end.counters, runs[r].counters);
    }
    // From a state other than the start.
    let data = DataSet::new(96);
    let mut later = State::new(&c);
    later.params[0] = 0.5;
    later.step = 40;
    let ends = within("train", move || {
        train(in_memory(2), &data, c, &later, 1).expect("training")
    });
    assert_eq!(ends[1].state.step, 41);
}

#[test]
fn a_rank_whose_partner_is_gone_fails_instead_of_hanging() {
    let err = within("a lonely rank", || {
        let mut ranks = in_memory(2);
        drop(ranks.pop());
        let c = config(8, Algorithm::Tree);
        let mut rank = Rank::new(ranks.pop().unwrap(), 64, c, State::new(&c));
        rank.step(&DataSet::new(64)).unwrap_err()
    });
    assert!(!err.to_string().is_empty());
}

/// A transport that works for `sends_left` sends and then fails every
/// send with `ConnectionReset`, as a link whose peer was killed.
struct Failing {
    inner: InMemory,
    sends_left: usize,
}

impl Transport for Failing {
    fn rank(&self) -> usize {
        self.inner.rank()
    }
    fn size(&self) -> usize {
        self.inner.size()
    }
    fn send(&mut self, to: usize, bytes: &[u8]) -> io::Result<()> {
        if self.sends_left == 0 {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionReset,
                "a link broken by the test",
            ));
        }
        self.sends_left -= 1;
        self.inner.send(to, bytes)
    }
    fn recv(&mut self, from: usize) -> io::Result<Vec<u8>> {
        self.inner.recv(from)
    }
    fn counters(&self) -> Counters {
        self.inner.counters()
    }
}

/// `train` on `ranks` ranks for 6 steps, where rank `broken` can send
/// `sends` messages: the steps every rank reached, or the error.
fn train_with_a_broken_link(ranks: usize, broken: usize, sends: usize) -> io::Result<Vec<u64>> {
    let c = config(8, Algorithm::Ring);
    within("train with a broken link", move || {
        let transports: Vec<Failing> = in_memory(ranks)
            .into_iter()
            .map(|inner| Failing {
                sends_left: if inner.rank() == broken {
                    sends
                } else {
                    usize::MAX
                },
                inner,
            })
            .collect();
        let ends = train(transports, &DataSet::new(96), c, &State::new(&c), 6)?;
        Ok(ends.iter().map(|end| end.state.step).collect())
    })
}

#[test]
fn train_returns_the_error_of_a_rank_and_never_a_short_run() {
    // A ring of 2 sends twice a step: rank 0's link breaks at the first
    // send of step 3. Rank 1 then fails too, once rank 0 is gone; the error
    // returned is rank 0's, the lowest rank that failed.
    match train_with_a_broken_link(2, 0, 4) {
        Ok(steps) => panic!("train returned Ok with ranks at steps {steps:?}: an error was lost"),
        Err(e) => assert_eq!(
            e.kind(),
            io::ErrorKind::ConnectionReset,
            "rank 0's own error: {e}"
        ),
    }
    // The last rank of 3 fails at its first send: an error all the same.
    let out = train_with_a_broken_link(3, 2, 0);
    assert!(out.is_err(), "train returned {out:?}");
    // And with no failure, every rank reaches step 6.
    assert_eq!(train_with_a_broken_link(2, 0, usize::MAX).unwrap(), [6, 6]);
}
