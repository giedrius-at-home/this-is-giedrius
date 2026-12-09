//! Milestone 4: known states, and the quantum Fourier transform.
//!
//! Run with `cargo test --test m4_known`.

mod common;

use std::f64::consts::{FRAC_1_SQRT_2 as R, PI};

use common::{assert_amps, random_state};
use statevector::{C, Error, Gate, MAX_QUBITS, State, known};

#[test]
fn the_bell_state() {
    let state = known::bell();
    assert_eq!(state.qubits(), 2);
    let a = state.amplitudes();
    assert!((a[0].re - R).abs() < 1e-15 && (a[3].re - R).abs() < 1e-15);
    assert_eq!((a[0].im, a[3].im), (0.0, 0.0));
    assert_eq!(
        (a[1], a[2]),
        (C::ZERO, C::ZERO),
        "|01⟩ and |10⟩ are exactly 0"
    );
}

#[test]
fn ghz_states_have_two_amplitudes() {
    for n in 1..=14 {
        let state = known::ghz(n).unwrap();
        assert_eq!(state.qubits(), n);
        let last = (1 << n) - 1;
        for (i, a) in state.amplitudes().iter().enumerate() {
            if i == 0 || i == last {
                assert!((a.re - R).abs() < 1e-15 && a.im == 0.0, "GHZ({n}) at {i}");
            } else {
                assert_eq!(*a, C::ZERO, "GHZ({n}) at {i} is exactly 0");
            }
        }
    }
    assert_eq!(known::ghz(2).unwrap(), known::bell(), "GHZ of 2 is Bell's");
    for n in [0, MAX_QUBITS + 1, usize::MAX] {
        assert_eq!(known::ghz(n), Err(Error::Qubits { n, max: MAX_QUBITS }));
    }
}

#[test]
fn the_uniform_state_is_h_on_every_qubit() {
    for n in 1..=14 {
        let state = known::uniform(n).unwrap();
        let a = 1.0 / ((1u64 << n) as f64).sqrt();
        assert!(
            state.amplitudes().iter().all(|&x| x == C::new(a, 0.0)),
            "every amplitude of uniform({n}) is 1/√(2^{n}), computed once"
        );
        let mut by_gates = State::new(n).unwrap();
        for q in 0..n {
            by_gates.apply(&Gate::H, q).unwrap();
        }
        assert_amps(&by_gates, state.amplitudes(), 1e-15, "H on every qubit");
    }
    assert_eq!(
        known::uniform(MAX_QUBITS + 1),
        Err(Error::Qubits {
            n: MAX_QUBITS + 1,
            max: MAX_QUBITS
        })
    );
}

/// The closed form: basis state x goes to e^(2πi·x·k/N)/√N at every k.
fn fourier(x: usize, n: usize) -> Vec<C> {
    let len = 1usize << n;
    let scale = 1.0 / (len as f64).sqrt();
    (0..len)
        .map(|k| C::cis(2.0 * PI * ((x * k) % len) as f64 / len as f64).scale(scale))
        .collect()
}

#[test]
fn the_fourier_transform_of_every_basis_state_of_3_and_4_qubits() {
    for n in [3, 4] {
        for x in 0..1 << n {
            let mut state = State::basis(n, x).unwrap();
            state.qft();
            assert_amps(
                &state,
                &fourier(x, n),
                1e-12,
                &format!("QFT of |{x}⟩ on {n} qubits"),
            );
        }
    }
}

#[test]
fn the_fourier_transform_on_other_sizes() {
    for n in [1, 2, 5, 6] {
        for x in [0, 1, (1 << n) - 1, (1 << n) / 2 + 1] {
            let mut state = State::basis(n, x % (1 << n)).unwrap();
            state.qft();
            assert_amps(
                &state,
                &fourier(x % (1 << n), n),
                1e-12,
                &format!("QFT of |{x}⟩ on {n} qubits"),
            );
        }
    }
    // On one qubit it is H.
    let mut a = random_state(1, 3);
    let mut b = a.clone();
    a.qft();
    b.apply(&Gate::H, 0).unwrap();
    assert_amps(&a, b.amplitudes(), 1e-15, "the QFT of one qubit is H");
}

#[test]
fn the_inverse_undoes_the_transform() {
    for n in 1..=7 {
        let start = random_state(n, n as u64);
        let mut state = start.clone();
        state.qft();
        assert!(
            (state.norm() - 1.0).abs() < 1e-12,
            "the QFT keeps the length"
        );
        state.inverse_qft();
        assert_amps(
            &state,
            start.amplitudes(),
            1e-12,
            &format!("inverse of the QFT, {n} qubits"),
        );
        // And the other way round.
        let mut state = start.clone();
        state.inverse_qft();
        state.qft();
        assert_amps(&state, start.amplitudes(), 1e-12, "the QFT of the inverse");
    }
    for n in [3, 4] {
        for x in 0..1 << n {
            let mut state = State::from_amplitudes(fourier(x, n)).unwrap();
            state.inverse_qft();
            let mut want = vec![C::ZERO; 1 << n];
            want[x] = C::ONE;
            assert_amps(&state, &want, 1e-12, &format!("inverse QFT back to |{x}⟩"));
        }
    }
}

#[test]
fn zero_and_the_uniform_state_trade_places() {
    let mut state = State::new(5).unwrap();
    state.qft();
    assert_amps(
        &state,
        known::uniform(5).unwrap().amplitudes(),
        1e-12,
        "QFT of |0⟩",
    );
    let mut state = known::uniform(5).unwrap();
    state.qft();
    let mut want = vec![C::ZERO; 32];
    want[0] = C::ONE;
    assert_amps(&state, &want, 1e-12, "QFT of the uniform state");
}

#[test]
fn a_period_of_4_in_32_gives_peaks_at_multiples_of_8() {
    // The register of the period-finding lesson: x = 1, 5, 9, …, 29 with
    // equal amplitudes. After the transform the probability is all at
    // k = 0, 8, 16 and 24, a quarter each.
    let mut amps = vec![C::ZERO; 32];
    for x in (1..32).step_by(4) {
        amps[x] = C::new(1.0 / 8f64.sqrt(), 0.0);
    }
    let mut state = State::from_amplitudes(amps).unwrap();
    state.qft();
    for (k, p) in state.probabilities().iter().enumerate() {
        let want = if k.is_multiple_of(8) { 0.25 } else { 0.0 };
        assert!((p - want).abs() < 1e-12, "probability {p} at k = {k}");
    }
}
