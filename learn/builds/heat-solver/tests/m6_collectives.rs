//! Milestone 6: collectives over your own layer.
//!
//! Run with `cargo test --test m6_collectives`.
//!
//! The broadcast and the reduction by binomial tree, on 1 to 8 ranks and
//! from several roots, run on the blocking transport wrapped in one that
//! counts (`tests/common`): every message, and the round of each, carried
//! in the message itself, so the counts are the same on every run
//! whatever the threads do. Then the residual's maximum, combined by an
//! all-reduce, decides for all the ranks together when to stop.

mod common;

use common::{LIMIT, Log, assert_same_bits, counted, on_ranks, plates, rounds_and_messages};
use heat_solver::{
    Comm, Error, Mode, TAG_BCAST, TAG_REDUCE, TcpTransport, allreduce, broadcast, reduce, rounds,
    solve, solve_ranks, world,
};

/// Runs `work` on every rank of a counted world of `p` blocking ranks.
fn counted_run<R: Send + 'static>(
    p: usize,
    work: impl Fn(&mut Comm<common::Counted<heat_solver::MemTransport>>) -> R + Send + Sync + 'static,
) -> (Vec<R>, Log) {
    let (world, log) = counted(world(p, Mode::Blocking));
    let results = on_ranks(world, LIMIT, move |t| {
        let mut comm = Comm::new(t);
        work(&mut comm)
    })
    .unwrap_or_else(|| panic!("a collective on {p} blocking ranks did not finish"));
    (results, log)
}

/// The highest set bit of a number above 0.
fn high_bit(n: usize) -> usize {
    1 << (usize::BITS - 1 - n.leading_zeros())
}

#[test]
fn the_rounds_of_a_tree() {
    let want = [
        (1, 0),
        (2, 1),
        (3, 2),
        (4, 2),
        (5, 3),
        (8, 3),
        (9, 4),
        (13, 4),
        (1_000, 10),
    ];
    for (p, r) in want {
        assert_eq!(rounds(p), r, "⌈log₂ {p}⌉");
    }
}

#[test]
fn a_broadcast_reaches_everyone_down_a_tree() {
    for p in 1..=8 {
        let (got, log) = counted_run(p, |c| {
            let mine = if c.rank() == 0 {
                b"plate".to_vec()
            } else {
                Vec::new()
            };
            broadcast(c, 0, mine).unwrap()
        });
        assert!(
            got.iter().all(|d| d == b"plate"),
            "{p} ranks: everyone has the data"
        );
        let (rounds_taken, messages) = rounds_and_messages(&log);
        assert_eq!(
            messages,
            p - 1,
            "{p} ranks: each rank but the root receives once"
        );
        assert_eq!(
            rounds_taken as usize,
            rounds(p),
            "{p} ranks: ⌈log₂ P⌉ rounds"
        );
        for sent in log.lock().unwrap().iter() {
            assert_eq!(sent.tag, TAG_BCAST);
            assert_eq!(
                sent.from,
                sent.to - high_bit(sent.to),
                "{p} ranks: rank {} receives from the rank its highest bit below it",
                sent.to
            );
        }
    }
}

#[test]
fn the_roots_sends_go_to_1_2_4_in_rounds_1_2_3() {
    let (_, log) = counted_run(8, |c| broadcast(c, 0, vec![1]).unwrap());
    let mut from_root: Vec<(usize, u32)> = log
        .lock()
        .unwrap()
        .iter()
        .filter(|s| s.from == 0)
        .map(|s| (s.to, s.round))
        .collect();
    from_root.sort();
    assert_eq!(from_root, [(1, 1), (2, 2), (4, 3)]);
}

#[test]
fn a_broadcast_from_another_root() {
    for (p, root) in [(6, 3), (7, 6), (5, 1)] {
        let (got, log) = counted_run(p, move |c| {
            let mine = if c.rank() == root {
                vec![root as u8; 3]
            } else {
                vec![9]
            };
            broadcast(c, root, mine).unwrap()
        });
        assert!(
            got.iter().all(|d| d == &vec![root as u8; 3]),
            "{p} ranks from {root}"
        );
        let (rounds_taken, messages) = rounds_and_messages(&log);
        assert_eq!((rounds_taken as usize, messages), (rounds(p), p - 1));
        for sent in log.lock().unwrap().iter() {
            let rel = |r: usize| (r + p - root) % p;
            assert_eq!(
                rel(sent.from),
                rel(sent.to) - high_bit(rel(sent.to)),
                "{p} ranks from {root}: the tree is the same, numbered from the root"
            );
        }
    }
}

#[test]
fn a_reduction_climbs_the_tree_in_rank_order() {
    // The lesson's eight values, 0.1 to 0.8: by the tree they give 3.6,
    // added one after another 3.5999999999999996.
    let (got, log) = counted_run(8, |c| {
        let mine = (c.rank() + 1) as f64 / 10.0;
        reduce(c, 0, mine, |a, b| a + b).unwrap()
    });
    let tree: f64 = ((0.1 + 0.2) + (0.3 + 0.4)) + ((0.5 + 0.6) + (0.7 + 0.8));
    assert_eq!(got[0].map(f64::to_bits), Some(tree.to_bits()));
    assert_eq!(got[0], Some(3.6));
    let in_order = [0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]
        .iter()
        .fold(0.1_f64, |s, x| s + x);
    assert_eq!(
        in_order, 3.5999999999999996,
        "one after another, another answer"
    );
    assert!(
        got[1..].iter().all(Option::is_none),
        "only the root has the result"
    );
    assert_eq!(rounds_and_messages(&log), (3, 7));
    let mut rounds_of: Vec<(usize, usize, u32)> = log
        .lock()
        .unwrap()
        .iter()
        .map(|s| {
            assert_eq!(s.tag, TAG_REDUCE);
            (s.from, s.to, s.round)
        })
        .collect();
    rounds_of.sort();
    assert_eq!(
        rounds_of,
        [
            (1, 0, 1),
            (2, 0, 2),
            (3, 2, 1),
            (4, 0, 3),
            (5, 4, 1),
            (6, 4, 2),
            (7, 6, 1)
        ]
    );
}

/// The reduction of the module's documentation, worked out in one
/// thread: the values in relative rank order, the tree, the operands in
/// order.
fn tree_model(values: &[f64], op: fn(f64, f64) -> f64) -> f64 {
    let mut partial = values.to_vec();
    let mut bit = 1;
    while bit < values.len() {
        for rel in (0..values.len()).step_by(2 * bit) {
            if rel + bit < values.len() {
                partial[rel] = op(partial[rel], partial[rel + bit]);
            }
        }
        bit *= 2;
    }
    partial[0]
}

#[test]
fn a_reduction_keeps_its_operands_in_order_from_any_root() {
    // Subtraction is neither associative nor commutative, so only the
    // tree of the documentation, with each rank's own partial on the
    // left, gives this answer.
    fn minus(a: f64, b: f64) -> f64 {
        a - b
    }
    for (p, root) in [(1, 0), (2, 1), (5, 0), (6, 4), (7, 2), (8, 5)] {
        let value = |r: usize| (r * r + 3) as f64;
        let (got, log) = counted_run(p, move |c| {
            let r = c.rank();
            reduce(c, root, value(r), minus).unwrap()
        });
        let in_rel_order: Vec<f64> = (0..p).map(|rel| value((rel + root) % p)).collect();
        assert_eq!(
            got[root],
            Some(tree_model(&in_rel_order, minus)),
            "{p} ranks to {root}"
        );
        for (r, g) in got.iter().enumerate() {
            assert_eq!(g.is_some(), r == root, "{p} ranks to {root}: rank {r}");
        }
        let (rounds_taken, messages) = rounds_and_messages(&log);
        assert_eq!(
            messages,
            p - 1,
            "{p} ranks to {root}: one message from each but the root"
        );
        // A rank with nothing to wait for sends in round 1 even when the
        // tree gives it a later round: the rounds carried in the messages
        // are the chain of waiting, at most ⌈log₂ P⌉, and exactly that
        // for a power of two.
        assert!(
            rounds_taken as usize <= rounds(p),
            "{p} ranks to {root}: {rounds_taken} rounds"
        );
        if p.is_power_of_two() {
            assert_eq!(rounds_taken as usize, rounds(p), "{p} ranks to {root}");
        }
        for sent in log.lock().unwrap().iter() {
            let rel = |r: usize| (r + p - root) % p;
            let low = rel(sent.from) & rel(sent.from).wrapping_neg();
            assert_eq!(
                rel(sent.to),
                rel(sent.from) - low,
                "{p} ranks to {root}: rank {} sends to the rank its lowest bit below it",
                sent.from
            );
        }
    }
}

#[test]
fn an_allreduce_is_a_reduction_and_a_broadcast() {
    for p in 1..=8 {
        let (got, log) = counted_run(p, |c| {
            let mine = [3.5, -1.0, 7.25, 0.0, 7.0, 2.0, -9.0, 6.5][c.rank()];
            allreduce(c, mine, f64::max).unwrap()
        });
        let want = [3.5, -1.0, 7.25, 0.0, 7.0, 2.0, -9.0, 6.5][..p]
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            got.iter().all(|&g| g == want),
            "{p} ranks: every rank has the maximum"
        );
        let (rounds_taken, messages) = rounds_and_messages(&log);
        assert_eq!(
            messages,
            2 * (p - 1),
            "{p} ranks: up the tree and down again"
        );
        assert!(
            rounds_taken as usize <= 2 * rounds(p),
            "{p} ranks: {rounds_taken} rounds"
        );
        if p.is_power_of_two() {
            assert_eq!(rounds_taken as usize, 2 * rounds(p), "{p} ranks");
        }
    }
}

#[test]
fn a_collective_leaves_other_messages_alone() {
    let (got, _) = counted_run(3, |c| {
        if c.rank() == 1 {
            c.send(0, 5, b"mine").unwrap();
        }
        let total = reduce(c, 0, 1.0, |a, b| a + b).unwrap();
        let letter = if c.rank() == 0 {
            c.recv(Some(1), Some(5)).unwrap().data
        } else {
            Vec::new()
        };
        (total, letter, c.pending())
    });
    assert_eq!(got[0], (Some(3.0), b"mine".to_vec(), 0));
}

#[test]
fn a_root_that_is_not_a_rank_is_an_error() {
    let (got, _) = counted_run(2, |c| {
        let b = matches!(
            broadcast(c, 2, vec![]),
            Err(Error::NoRank { rank: 2, size: 2 })
        );
        let r = matches!(
            reduce(c, 7, 0.0, f64::max),
            Err(Error::NoRank { rank: 7, size: 2 })
        );
        b && r
    });
    assert_eq!(got, [true, true]);
}

#[test]
fn ranks_stop_together_where_the_serial_solver_stops() {
    for (name, plate) in plates() {
        let want = solve(&plate, 1e-4, 2_000);
        for p in [1, 2, 3, 5] {
            let copy = plate.clone();
            let have = common::within(LIMIT, move || {
                solve_ranks(world(p, Mode::Blocking), &copy, 1e-4, 2_000)
            })
            .unwrap_or_else(|| panic!("{name} on {p} blocking ranks did not finish"))
            .unwrap();
            let what = format!("{name} on {p} ranks");
            assert_eq!(have.steps, want.steps, "{what}: the steps");
            assert_eq!(
                have.change.to_bits(),
                want.change.to_bits(),
                "{what}: the residual"
            );
            assert_eq!(have.converged, want.converged, "{what}");
            assert_same_bits(&have.grid, &want.grid, &what);
        }
    }
}

#[test]
fn ranks_over_tcp_stop_together_too() {
    let plate = heat_solver::Grid::hot_top(20, 12);
    let want = solve(&plate, 1e-3, 1_000);
    let copy = plate.clone();
    let have = common::within(LIMIT, move || {
        solve_ranks(TcpTransport::world(3).unwrap(), &copy, 1e-3, 1_000)
    })
    .expect("3 ranks over TCP did not finish")
    .unwrap();
    assert_eq!((have.steps, have.converged), (want.steps, true));
    assert_same_bits(&have.grid, &want.grid, "3 ranks over TCP");
}
