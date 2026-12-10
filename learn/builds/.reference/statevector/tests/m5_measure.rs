//! Milestone 5: measurement.
//!
//! Run with `cargo test --test m5_measure`.
//!
//! Every draw comes from the given SplitMix64, so the outcomes of a seed
//! are fixed: the tests compute them a second way, with the walk of
//! `tests/common`, and ask for the same ones exactly.

mod common;

use std::collections::BTreeMap;

use common::{random_state, walk};
use statevector::{C, Error, Gate, SplitMix64, State, known};

#[test]
fn the_generator_is_splitmix64() {
    // The outputs of Vigna's splitmix64.c from the seed 0, worked out from
    // its three lines here: the state steps by the golden ratio, then the
    // mix.
    let mut by_hand = 0u64;
    let mut next = || {
        by_hand = by_hand.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = by_hand;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let mut rng = SplitMix64::new(0);
    for _ in 0..100 {
        assert_eq!(rng.next_u64(), next());
    }
    let mut rng = SplitMix64::new(1);
    for _ in 0..10_000 {
        let u = rng.next_f64();
        assert!((0.0..1.0).contains(&u));
    }
}

#[test]
fn the_probability_of_a_qubit() {
    let state = State::basis(3, 6).unwrap();
    assert_eq!(state.probability_one(0), Ok(0.0));
    assert_eq!(state.probability_one(1), Ok(1.0));
    assert_eq!(state.probability_one(2), Ok(1.0));
    let plus = known::uniform(4).unwrap();
    for q in 0..4 {
        assert!((plus.probability_one(q).unwrap() - 0.5).abs() < 1e-15);
    }
    let state = random_state(5, 2);
    for q in 0..5 {
        let mut one = 0.0;
        for (i, p) in state.probabilities().iter().enumerate() {
            if i >> q & 1 == 1 {
                one += p;
            }
        }
        assert_eq!(state.probability_one(q), Ok(one), "summed in index order");
    }
    assert_eq!(
        state.probability_one(5),
        Err(Error::Qubit {
            qubit: 5,
            qubits: 5
        })
    );
}

#[test]
fn the_expectation_of_z() {
    assert_eq!(State::basis(1, 0).unwrap().expectation_z(0), Ok(1.0));
    assert_eq!(State::basis(1, 1).unwrap().expectation_z(0), Ok(-1.0));
    let plus = known::uniform(1).unwrap();
    assert!(plus.expectation_z(0).unwrap().abs() < 1e-15);
    let state = random_state(4, 9);
    for q in 0..4 {
        let z = state.expectation_z(q).unwrap();
        let p1 = state.probability_one(q).unwrap();
        assert!((z - (1.0 - 2.0 * p1)).abs() < 1e-12);
        // A phase on the qubit changes no probability.
        let mut turned = state.clone();
        turned.apply(&Gate::Rz(0.8), q).unwrap();
        assert!((turned.expectation_z(q).unwrap() - z).abs() < 1e-12);
    }
    assert!(state.expectation_z(4).is_err());
}

#[test]
fn samples_are_the_walk_of_the_running_sums() {
    let states = [
        known::bell(),
        known::ghz(3).unwrap(),
        known::uniform(6).unwrap(),
        random_state(5, 1),
        random_state(8, 2),
        State::basis(4, 9).unwrap(),
    ];
    for (k, state) in states.iter().enumerate() {
        for seed in [0, 1, 2, 1234, u64::MAX] {
            let mut rng = SplitMix64::new(seed);
            let have = state.sample(2000, &mut rng);
            let mut draws = SplitMix64::new(seed);
            let p = state.probabilities();
            let want: Vec<usize> = (0..2000).map(|_| walk(&p, draws.next_f64())).collect();
            assert_eq!(have, want, "state {k}, seed {seed}");
            assert_eq!(rng, draws, "one draw a shot, no more");
        }
    }
}

#[test]
fn a_draw_past_the_last_sum_takes_the_last_index_that_can_come_out() {
    // Probabilities 0.25, 0.25, 0, 0: a sum of 0.5, so half the draws fall
    // past it, and they must land on index 1, never on 2 or 3.
    let half = C::new(0.5, 0.0);
    let state = State::from_amplitudes(vec![half, half, C::ZERO, C::ZERO]).unwrap();
    let mut rng = SplitMix64::new(5);
    let counts = state.counts(10_000, &mut rng);
    assert_eq!(counts.keys().copied().collect::<Vec<_>>(), vec![0, 1]);
    let mut rng = SplitMix64::new(5);
    let p = state.probabilities();
    let ones = (0..10_000)
        .filter(|_| walk(&p, rng.next_f64()) == 1)
        .count();
    assert_eq!(counts[&1], ones);
    assert!(counts[&1] > 7000, "about three quarters land on index 1");
}

#[test]
fn the_bell_state_from_seed_1_gives_the_labs_counts() {
    // The lab's `qsim bell` printed 537 and 463 for seed 1: the same
    // generator and the same walk.
    let mut rng = SplitMix64::new(1);
    let counts = known::bell().counts(1000, &mut rng);
    assert_eq!(counts, BTreeMap::from([(0, 537), (3, 463)]));
    let mut rng = SplitMix64::new(1);
    assert!(known::bell().sample(0, &mut rng).is_empty());
    assert!(known::bell().counts(0, &mut rng).is_empty());
}

#[test]
fn counts_are_near_the_probabilities() {
    let state = random_state(3, 77);
    let shots = 100_000;
    let mut rng = SplitMix64::new(3);
    let counts = state.counts(shots, &mut rng);
    assert_eq!(counts.values().sum::<usize>(), shots);
    for (i, p) in state.probabilities().iter().enumerate() {
        let expected = p * shots as f64;
        let sigma = (shots as f64 * p * (1.0 - p)).sqrt();
        let have = counts.get(&i).copied().unwrap_or(0) as f64;
        assert!(
            (have - expected).abs() < 5.0 * sigma,
            "index {i}: {have} shots where {expected:.0} were expected"
        );
    }
}

#[test]
fn measuring_a_qubit_collapses_the_state() {
    for seed in 0..40 {
        let mut state = known::bell();
        let mut rng = SplitMix64::new(seed);
        let outcome = state.measure(0, &mut rng).unwrap();
        // The outcome is the one the rule gives for the first draw.
        let u = SplitMix64::new(seed).next_f64();
        let p0 = known::bell().probabilities()[0];
        assert_eq!(outcome, if u < p0 { 0 } else { 1 }, "seed {seed}");
        let index = if outcome == 0 { 0 } else { 3 };
        for (i, a) in state.amplitudes().iter().enumerate() {
            if i == index {
                assert!((a.re - 1.0).abs() < 1e-15 && a.im == 0.0);
            } else {
                assert_eq!(*a, C::ZERO);
            }
        }
        // The other qubit now always agrees.
        assert_eq!(state.measure(1, &mut rng), Ok(outcome));
    }
}

#[test]
fn a_measurement_leaves_a_state_of_length_1() {
    for seed in 0..20 {
        let mut state = random_state(6, seed);
        let start = state.clone();
        let mut rng = SplitMix64::new(seed);
        let q = (seed % 6) as usize;
        let outcome = state.measure(q, &mut rng).unwrap();
        let p = if outcome == 1 {
            start.probability_one(q).unwrap()
        } else {
            1.0 - start.probability_one(q).unwrap()
        };
        assert!((state.norm() - 1.0).abs() < 1e-12);
        for (i, (a, b)) in start
            .amplitudes()
            .iter()
            .zip(state.amplitudes())
            .enumerate()
        {
            if (i >> q & 1) as u8 == outcome {
                assert!(common::close(a.scale(1.0 / p.sqrt()), *b, 1e-12));
            } else {
                assert_eq!(*b, C::ZERO);
            }
        }
        let after = state.probability_one(q).unwrap();
        assert!(
            (after - f64::from(outcome)).abs() < 1e-12,
            "qubit {q} now reads {outcome}"
        );
    }
}

#[test]
fn an_outcome_of_probability_0_never_comes_out() {
    // Qubit 0 of |1⟩ reads 1, whatever the draw.
    for seed in 0..50 {
        let mut state = State::basis(2, 1).unwrap();
        assert_eq!(state.measure(0, &mut SplitMix64::new(seed)), Ok(1));
        assert_eq!(state, State::basis(2, 1).unwrap(), "nothing to change");
    }
    // A state of length 1/2 with all of it where qubit 0 is 0: p0 = 1/4,
    // p1 = 0. Draws above 1/4 still give 0, and the state comes back with
    // length 1.
    for seed in 0..50 {
        let mut state = State::from_amplitudes(vec![C::new(0.5, 0.0), C::ZERO]).unwrap();
        assert_eq!(state.measure(0, &mut SplitMix64::new(seed)), Ok(0));
        assert_eq!(state.amplitudes(), &[C::ONE, C::ZERO]);
    }
}

#[test]
fn measuring_a_qubit_out_of_range_is_refused() {
    let mut state = known::ghz(3).unwrap();
    let mut rng = SplitMix64::new(1);
    assert_eq!(
        state.measure(3, &mut rng),
        Err(Error::Qubit {
            qubit: 3,
            qubits: 3
        })
    );
    assert_eq!(rng, SplitMix64::new(1), "nothing is drawn");
    assert_eq!(state, known::ghz(3).unwrap());
}
