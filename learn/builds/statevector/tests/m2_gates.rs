//! Milestone 2: one-qubit gates by the pair loop.
//!
//! Run with `cargo test --test m2_gates`.
//!
//! The first tests take amplitudes worked by hand; the rest set the pair
//! loop against the textbook's way, a 2ⁿ × 2ⁿ matrix times the vector
//! (`tests/common`), on every qubit of registers of 1 to 5 qubits.

mod common;

use std::f64::consts::{FRAC_1_SQRT_2 as R, PI};

use common::{assert_amps, by_matrix, close, random_state, some_unitary};
use statevector::{C, Error, Gate, State, is_unitary, pair};

/// Every named gate, with angles that are not special.
fn gates() -> Vec<Gate> {
    vec![
        Gate::X,
        Gate::Y,
        Gate::Z,
        Gate::H,
        Gate::S,
        Gate::Sdg,
        Gate::T,
        Gate::Tdg,
        Gate::P(0.3),
        Gate::P(-2.1),
        Gate::Rz(0.7),
        Gate::Rz(-PI / 3.0),
        Gate::U(some_unitary(1.1, 0.4, -0.9)),
    ]
}

fn c(re: f64, im: f64) -> C {
    C::new(re, im)
}

#[test]
fn the_matrices_are_nielsen_and_chuangs() {
    let (o, l, i) = (C::ZERO, C::ONE, C::I);
    assert_eq!(Gate::X.matrix(), [[o, l], [l, o]]);
    assert_eq!(Gate::Y.matrix(), [[o, -i], [i, o]]);
    assert_eq!(Gate::Z.matrix(), [[l, o], [o, -l]]);
    assert_eq!(
        Gate::H.matrix(),
        [[c(R, 0.0), c(R, 0.0)], [c(R, 0.0), c(-R, 0.0)]]
    );
    assert_eq!(Gate::S.matrix(), [[l, o], [o, i]]);
    assert_eq!(Gate::Sdg.matrix(), [[l, o], [o, -i]]);
    assert_eq!(Gate::T.matrix(), [[l, o], [o, c(R, R)]]);
    assert_eq!(Gate::Tdg.matrix(), [[l, o], [o, c(R, -R)]]);
    assert_eq!(Gate::P(0.3).matrix(), [[l, o], [o, C::cis(0.3)]]);
    assert_eq!(
        Gate::Rz(0.7).matrix(),
        [[C::cis(-0.35), o], [o, C::cis(0.35)]]
    );
    let m = some_unitary(1.0, 2.0, 3.0);
    assert_eq!(Gate::U(m).matrix(), m);
    for gate in gates() {
        assert!(is_unitary(&gate.matrix()), "{gate:?} is unitary");
    }
    assert!(!is_unitary(&[[l, l], [o, l]]));
    assert!(!is_unitary(&[[l.scale(2.0), o], [o, l]]));
    assert!(
        is_unitary(&[[l, o], [o, c(1.0 + 1e-12, 0.0)]]),
        "within 1e-9"
    );
}

#[test]
fn a_pair_is_computed_in_the_stated_order() {
    let m = some_unitary(0.8, -0.3, 1.7);
    let (a, b) = (c(0.3, -0.1), c(-0.6, 0.45));
    let (x, y) = pair(&m, a, b);
    let want_x = m[0][0] * a + m[0][1] * b;
    let want_y = m[1][0] * a + m[1][1] * b;
    assert_eq!(
        (x.re.to_bits(), x.im.to_bits()),
        (want_x.re.to_bits(), want_x.im.to_bits())
    );
    assert_eq!(
        (y.re.to_bits(), y.im.to_bits()),
        (want_y.re.to_bits(), want_y.im.to_bits())
    );
}

#[test]
fn x_flips_the_qubit_it_is_given() {
    let mut state = State::new(2).unwrap();
    state.apply(&Gate::X, 0).unwrap();
    assert_eq!(
        state.amplitudes()[1],
        C::ONE,
        "X on qubit 0 of |00⟩ is |01⟩, index 1"
    );
    let mut state = State::new(2).unwrap();
    state.apply(&Gate::X, 1).unwrap();
    assert_eq!(
        state.amplitudes()[2],
        C::ONE,
        "X on qubit 1 of |00⟩ is |10⟩, index 2"
    );
    let mut state = State::basis(3, 0b101).unwrap();
    state.apply(&Gate::X, 2).unwrap();
    assert_eq!(
        state.amplitudes()[0b001],
        C::ONE,
        "X on qubit 2 of |101⟩ is |001⟩"
    );
}

#[test]
fn gates_worked_by_hand() {
    // H on qubit 1 of |111⟩: (|101⟩ − |111⟩)/√2.
    let mut state = State::basis(3, 7).unwrap();
    state.apply(&Gate::H, 1).unwrap();
    let mut want = vec![C::ZERO; 8];
    want[5] = c(R, 0.0);
    want[7] = c(-R, 0.0);
    assert_amps(&state, &want, 1e-15, "H on qubit 1 of |111⟩");

    // Y on qubit 2 of |000⟩: i|100⟩.
    let mut state = State::new(3).unwrap();
    state.apply(&Gate::Y, 2).unwrap();
    let mut want = vec![C::ZERO; 8];
    want[4] = C::I;
    assert_amps(&state, &want, 0.0, "Y on qubit 2 of |000⟩");

    // S on |1⟩ is i|1⟩; T on (|0⟩ + |1⟩)/√2 turns the second by 45°.
    let mut state = State::basis(1, 1).unwrap();
    state.apply(&Gate::S, 0).unwrap();
    assert_amps(&state, &[C::ZERO, C::I], 0.0, "S on |1⟩");
    let mut state = State::new(1).unwrap();
    state.apply(&Gate::H, 0).unwrap();
    state.apply(&Gate::T, 0).unwrap();
    assert_amps(&state, &[c(R, 0.0), c(0.5, 0.5)], 1e-15, "T after H");

    // H on qubit 0 of two qubits (a, b, c, d): ((a + b), (a − b), (c + d),
    // (c − d)) / √2.
    let start = [c(0.1, 0.2), c(0.3, -0.4), c(-0.5, 0.0), c(0.0, 0.6)];
    let mut state = State::from_amplitudes(start.to_vec()).unwrap();
    state.apply(&Gate::H, 0).unwrap();
    let want = [
        c(0.4 * R, -0.2 * R),
        c(-0.2 * R, 0.6 * R),
        c(-0.5 * R, 0.6 * R),
        c(-0.5 * R, -0.6 * R),
    ];
    assert_amps(&state, &want, 1e-15, "H on qubit 0 of four amplitudes");
    // The same on qubit 1 pairs a with c and b with d.
    let mut state = State::from_amplitudes(start.to_vec()).unwrap();
    state.apply(&Gate::H, 1).unwrap();
    let want = [
        c(-0.4 * R, 0.2 * R),
        c(0.3 * R, 0.2 * R),
        c(0.6 * R, 0.2 * R),
        c(0.3 * R, -R),
    ];
    assert_amps(&state, &want, 1e-15, "H on qubit 1 of four amplitudes");

    // Rz(π/2) on (|0⟩ + |1⟩)/√2: e^(−iπ/4)/√2 and e^(iπ/4)/√2.
    let mut state = State::new(1).unwrap();
    state.apply(&Gate::H, 0).unwrap();
    state.apply(&Gate::Rz(PI / 2.0), 0).unwrap();
    assert_amps(
        &state,
        &[c(0.5, -0.5), c(0.5, 0.5)],
        1e-15,
        "Rz(π/2) after H",
    );
}

#[test]
fn every_gate_on_every_qubit_agrees_with_the_full_matrix() {
    for n in 1..=5 {
        for target in 0..n {
            for (k, gate) in gates().iter().enumerate() {
                let start = random_state(n, (n * 100 + target * 10 + k) as u64);
                let want = by_matrix(&start, &gate.matrix(), &[], target);
                let mut state = start.clone();
                state.apply(gate, target).unwrap();
                assert_amps(
                    &state,
                    &want,
                    1e-12,
                    &format!("{gate:?} on qubit {target} of {n}"),
                );
            }
        }
    }
}

#[test]
fn h_twice_is_the_identity() {
    for n in 1..=6 {
        for target in 0..n {
            let start = random_state(n, 7 + target as u64);
            let mut state = start.clone();
            state.apply(&Gate::H, target).unwrap();
            state.apply(&Gate::H, target).unwrap();
            assert_amps(
                &state,
                start.amplitudes(),
                1e-12,
                &format!("H twice on qubit {target} of {n}"),
            );
        }
    }
}

#[test]
fn every_gate_is_undone_by_its_inverse() {
    assert_eq!(Gate::S.inverse(), Gate::Sdg);
    assert_eq!(Gate::Sdg.inverse(), Gate::S);
    assert_eq!(Gate::T.inverse(), Gate::Tdg);
    assert_eq!(Gate::Tdg.inverse(), Gate::T);
    assert_eq!(Gate::P(0.3).inverse(), Gate::P(-0.3));
    assert_eq!(Gate::Rz(0.7).inverse(), Gate::Rz(-0.7));
    for gate in [Gate::X, Gate::Y, Gate::Z, Gate::H] {
        assert_eq!(gate.inverse(), gate, "{gate:?} is its own inverse");
    }
    for n in 1..=4 {
        for target in 0..n {
            for gate in gates() {
                let start = random_state(n, 99);
                let mut state = start.clone();
                state.apply(&gate, target).unwrap();
                state.apply(&gate.inverse(), target).unwrap();
                assert_amps(
                    &state,
                    start.amplitudes(),
                    1e-12,
                    &format!("{gate:?} and its inverse on qubit {target} of {n}"),
                );
            }
        }
    }
}

#[test]
fn the_gates_relate_as_the_textbook_says() {
    let start = random_state(3, 5);
    let run = |gates: &[Gate]| {
        let mut s = start.clone();
        for g in gates {
            s.apply(g, 1).unwrap();
        }
        s
    };
    let same = |a: &State, b: &State, what: &str| assert_amps(a, b.amplitudes(), 1e-12, what);
    same(&run(&[Gate::S, Gate::S]), &run(&[Gate::Z]), "S² = Z");
    same(&run(&[Gate::T, Gate::T]), &run(&[Gate::S]), "T² = S");
    same(
        &run(&[Gate::H, Gate::Z, Gate::H]),
        &run(&[Gate::X]),
        "HZH = X",
    );
    same(&run(&[Gate::P(PI / 2.0)]), &run(&[Gate::S]), "P(π/2) = S");
    // Rz(θ) is P(θ) times the global phase e^(−iθ/2).
    let rz = run(&[Gate::Rz(0.9)]);
    let p = run(&[Gate::P(0.9)]);
    for (a, b) in rz.amplitudes().iter().zip(p.amplitudes()) {
        assert!(
            close(*a, C::cis(-0.45) * *b, 1e-12),
            "Rz(θ) = e^(−iθ/2) P(θ)"
        );
    }
}

#[test]
fn the_length_stays_1_over_many_gates() {
    let mut state = random_state(6, 11);
    let mut rng = statevector::SplitMix64::new(12);
    let all = gates();
    for _ in 0..500 {
        let gate = all[(rng.next_u64() % all.len() as u64) as usize];
        state.apply(&gate, (rng.next_u64() % 6) as usize).unwrap();
    }
    assert!(
        (state.norm() - 1.0).abs() < 1e-12,
        "the norm is {}",
        state.norm()
    );
}

#[test]
fn a_qubit_out_of_range_or_a_matrix_that_is_not_unitary_is_refused() {
    let start = random_state(3, 1);
    let mut state = start.clone();
    for target in [3, 4, 64, usize::MAX] {
        assert_eq!(
            state.apply(&Gate::H, target),
            Err(Error::Qubit {
                qubit: target,
                qubits: 3
            })
        );
    }
    let skew = [[C::ONE, C::ONE], [C::ZERO, C::ONE]];
    assert_eq!(state.apply(&Gate::U(skew), 0), Err(Error::NotUnitary));
    assert_eq!(state, start, "a refused gate changes nothing");
}
