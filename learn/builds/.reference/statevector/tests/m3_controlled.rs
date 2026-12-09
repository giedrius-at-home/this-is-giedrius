//! Milestone 3: controlled gates.
//!
//! Run with `cargo test --test m3_controlled`.

mod common;

use common::{assert_amps, by_matrix, close, random_state, some_unitary};
use statevector::{C, Error, Gate, State};

/// The index `i` with bits `a` and `b` exchanged.
fn swapped(i: usize, a: usize, b: usize) -> usize {
    let (x, y) = (i >> a & 1, i >> b & 1);
    (i & !(1 << a) & !(1 << b)) | (x << b) | (y << a)
}

#[test]
fn cnot_flips_the_target_where_the_control_is_1() {
    // On two qubits, control 0 and target 1: |01⟩ goes to |11⟩, |11⟩ to
    // |01⟩, and |00⟩ and |10⟩ stay.
    for (from, to) in [(0, 0), (1, 3), (2, 2), (3, 1)] {
        let mut state = State::basis(2, from).unwrap();
        state.cnot(0, 1).unwrap();
        assert_eq!(state.amplitudes()[to], C::ONE, "CNOT(0, 1) on index {from}");
    }
    // Control 1 and target 0 moves other pairs: |10⟩ to |11⟩.
    for (from, to) in [(0, 0), (1, 1), (2, 3), (3, 2)] {
        let mut state = State::basis(2, from).unwrap();
        state.cnot(1, 0).unwrap();
        assert_eq!(state.amplitudes()[to], C::ONE, "CNOT(1, 0) on index {from}");
    }
}

#[test]
fn cnot_on_three_qubits_moves_the_pairs_of_the_lesson() {
    // Control 0, target 1: the pairs (1, 3) and (5, 7), nothing else.
    let start = random_state(3, 4);
    let mut state = start.clone();
    state.cnot(0, 1).unwrap();
    let (a, b) = (start.amplitudes(), state.amplitudes());
    for (i, j) in [
        (0, 0),
        (2, 2),
        (4, 4),
        (6, 6),
        (1, 3),
        (3, 1),
        (5, 7),
        (7, 5),
    ] {
        assert_eq!(b[i], a[j], "index {i}");
    }
    // Control 2, target 1: the pairs (4, 6) and (5, 7).
    let mut state = start.clone();
    state.cnot(2, 1).unwrap();
    let b = state.amplitudes();
    for (i, j) in [
        (0, 0),
        (1, 1),
        (2, 2),
        (3, 3),
        (4, 6),
        (6, 4),
        (5, 7),
        (7, 5),
    ] {
        assert_eq!(b[i], a[j], "index {i}");
    }
}

#[test]
fn every_controlled_gate_agrees_with_the_full_matrix() {
    let gates = [
        Gate::X,
        Gate::Z,
        Gate::H,
        Gate::T,
        Gate::P(1.3),
        Gate::Rz(-0.4),
        Gate::U(some_unitary(0.5, 1.5, 2.5)),
    ];
    for n in 2..=5 {
        for target in 0..n {
            for control in (0..n).filter(|&c| c != target) {
                for gate in &gates {
                    let start = random_state(n, (n * 1000 + target * 10 + control) as u64);
                    let want = by_matrix(&start, &gate.matrix(), &[control], target);
                    let mut state = start.clone();
                    state.controlled(gate, &[control], target).unwrap();
                    assert_amps(
                        &state,
                        &want,
                        1e-12,
                        &format!("{gate:?} on {target} controlled by {control} of {n}"),
                    );
                }
            }
        }
    }
}

#[test]
fn cz_and_the_controlled_phase_are_symmetric() {
    for n in 2..=4 {
        for a in 0..n {
            for b in (0..n).filter(|&b| b != a) {
                let start = random_state(n, 3);
                let mut one = start.clone();
                let mut other = start.clone();
                one.cz(a, b).unwrap();
                other.cz(b, a).unwrap();
                assert_amps(&one, other.amplitudes(), 1e-15, "cz(a, b) = cz(b, a)");
                for (i, (x, y)) in start.amplitudes().iter().zip(one.amplitudes()).enumerate() {
                    let both = i >> a & 1 == 1 && i >> b & 1 == 1;
                    let want = if both { -*x } else { *x };
                    assert!(close(*y, want, 1e-15), "CZ on index {i}");
                }
                let mut one = start.clone();
                let mut other = start.clone();
                one.cphase(a, b, 0.8).unwrap();
                other.cphase(b, a, 0.8).unwrap();
                assert_amps(&one, other.amplitudes(), 1e-15, "cphase is symmetric");
                for (i, (x, y)) in start.amplitudes().iter().zip(one.amplitudes()).enumerate() {
                    let both = i >> a & 1 == 1 && i >> b & 1 == 1;
                    let want = if both { C::cis(0.8) * *x } else { *x };
                    assert!(close(*y, want, 1e-15), "the controlled phase on index {i}");
                }
            }
        }
    }
}

#[test]
fn swap_exchanges_two_qubits() {
    for n in 2..=5 {
        for a in 0..n {
            for b in (0..n).filter(|&b| b != a) {
                let start = random_state(n, 21);
                let mut state = start.clone();
                state.swap(a, b).unwrap();
                for (i, x) in start.amplitudes().iter().enumerate() {
                    assert_eq!(
                        state.amplitudes()[swapped(i, a, b)],
                        *x,
                        "swap({a}, {b}) moves index {i}"
                    );
                }
                // And it is three CNOTs.
                let mut three = start.clone();
                three.cnot(a, b).unwrap();
                three.cnot(b, a).unwrap();
                three.cnot(a, b).unwrap();
                assert_amps(&three, state.amplitudes(), 0.0, "three CNOTs");
            }
        }
    }
}

#[test]
fn two_controls_make_the_toffoli_gate() {
    // X on qubit 2 where qubits 0 and 1 are both 1: |011⟩ and |111⟩ trade.
    for from in 0..8 {
        let to = if from & 0b011 == 0b011 {
            from ^ 0b100
        } else {
            from
        };
        let mut state = State::basis(3, from).unwrap();
        state.controlled(&Gate::X, &[0, 1], 2).unwrap();
        assert_eq!(state.amplitudes()[to], C::ONE, "Toffoli on index {from}");
        let mut state = State::basis(3, from).unwrap();
        state.controlled(&Gate::X, &[1, 0], 2).unwrap();
        assert_eq!(state.amplitudes()[to], C::ONE, "the order of the controls");
    }
}

#[test]
fn any_number_of_controls_in_any_place() {
    let cases: &[(&[usize], usize)] = &[
        (&[], 2),
        (&[3, 0, 2], 1),
        (&[0, 1, 2], 3),
        (&[4, 3, 2, 1], 0),
        (&[1, 4], 2),
        (&[2, 0], 4),
    ];
    for &(controls, target) in cases {
        for gate in [Gate::H, Gate::Y, Gate::U(some_unitary(2.0, 0.1, 0.2))] {
            let start = random_state(5, 8);
            let want = by_matrix(&start, &gate.matrix(), controls, target);
            let mut state = start.clone();
            state.controlled(&gate, controls, target).unwrap();
            assert_amps(
                &state,
                &want,
                1e-12,
                &format!("{gate:?} on {target} controlled by {controls:?}"),
            );
        }
    }
    // No controls is a plain gate.
    let start = random_state(3, 2);
    let mut a = start.clone();
    let mut b = start.clone();
    a.controlled(&Gate::T, &[], 1).unwrap();
    b.apply(&Gate::T, 1).unwrap();
    assert_eq!(a, b);
}

#[test]
fn a_qubit_named_twice_or_out_of_range_is_refused() {
    let start = random_state(3, 6);
    let mut state = start.clone();
    assert_eq!(state.cnot(1, 1), Err(Error::SameQubit(1)));
    assert_eq!(state.cz(2, 2), Err(Error::SameQubit(2)));
    assert_eq!(state.cphase(0, 0, 1.0), Err(Error::SameQubit(0)));
    assert_eq!(state.swap(2, 2), Err(Error::SameQubit(2)));
    assert_eq!(
        state.controlled(&Gate::X, &[0, 0], 2),
        Err(Error::SameQubit(0))
    );
    assert_eq!(
        state.controlled(&Gate::X, &[0, 2], 2),
        Err(Error::SameQubit(2))
    );
    let out = Error::Qubit {
        qubit: 3,
        qubits: 3,
    };
    assert_eq!(state.cnot(3, 0), Err(out.clone()));
    assert_eq!(state.cnot(0, 3), Err(out.clone()));
    assert_eq!(state.swap(0, 3), Err(out.clone()));
    assert_eq!(state.controlled(&Gate::H, &[1, 3], 0), Err(out));
    let skew = [[C::ONE, C::ONE], [C::ZERO, C::ONE]];
    assert_eq!(
        state.controlled(&Gate::U(skew), &[0], 1),
        Err(Error::NotUnitary)
    );
    assert_eq!(state, start, "a refused gate changes nothing");
}
