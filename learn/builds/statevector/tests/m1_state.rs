//! Milestone 1: an amplitude, and the vector of them.
//!
//! Run with `cargo test --test m1_state`.

mod common;

use std::f64::consts::{FRAC_PI_2, PI};

use common::{close, random_state};
use statevector::{C, Error, MAX_QUBITS, State, ket, vector_bytes};

#[test]
fn an_amplitude_is_two_f64_and_16_bytes() {
    assert_eq!(std::mem::size_of::<C>(), 16, "16 bytes, no more");
    assert_eq!(std::mem::align_of::<C>(), 8);
    let a = C::new(0.6, -0.8);
    assert_eq!((a.re, a.im), (0.6, -0.8));
    assert_eq!(C::ZERO, C::new(0.0, 0.0));
    assert_eq!(C::ONE, C::new(1.0, 0.0));
    assert_eq!(C::I, C::new(0.0, 1.0));
}

#[test]
fn complex_arithmetic_is_exact_where_it_can_be() {
    let (a, b) = (C::new(1.0, 2.0), C::new(3.0, 4.0));
    assert_eq!(a + b, C::new(4.0, 6.0));
    assert_eq!(a - b, C::new(-2.0, -2.0));
    assert_eq!(a * b, C::new(-5.0, 10.0), "(1 + 2i)(3 + 4i) = −5 + 10i");
    assert_eq!(-a, C::new(-1.0, -2.0));
    assert_eq!(a.conj(), C::new(1.0, -2.0));
    assert_eq!(C::I * C::I, C::new(-1.0, 0.0), "i² = −1");
    assert_eq!(b.norm_sqr(), 25.0);
    assert_eq!(b.abs(), 5.0);
    assert_eq!(a.scale(0.5), C::new(0.5, 1.0));
    assert_eq!(
        a * a.conj(),
        C::new(a.norm_sqr(), 0.0),
        "a times its conjugate"
    );
}

#[test]
fn the_product_and_the_squared_length_are_computed_in_the_stated_order() {
    // The parallel milestone compares bits, so the order of the
    // operations is part of the specification.
    let mut rng = statevector::SplitMix64::new(7);
    for _ in 0..1000 {
        let a = C::new(rng.next_f64() - 0.5, rng.next_f64() - 0.5);
        let b = C::new(rng.next_f64() - 0.5, rng.next_f64() - 0.5);
        let p = a * b;
        assert_eq!(p.re.to_bits(), (a.re * b.re - a.im * b.im).to_bits());
        assert_eq!(p.im.to_bits(), (a.re * b.im + a.im * b.re).to_bits());
        assert_eq!(
            a.norm_sqr().to_bits(),
            (a.re * a.re + a.im * a.im).to_bits()
        );
    }
}

#[test]
fn cis_is_a_turn() {
    assert_eq!(C::cis(0.0), C::ONE);
    assert!(close(C::cis(FRAC_PI_2), C::I, 1e-16), "a quarter turn is i");
    assert!(
        close(C::cis(PI), C::new(-1.0, 0.0), 1e-15),
        "a half turn is −1"
    );
    for k in 0..16 {
        let phi = k as f64 * 0.7;
        let z = C::cis(phi);
        assert_eq!((z.re, z.im), (phi.cos(), phi.sin()));
        assert!((z.abs() - 1.0).abs() < 1e-15, "e^(iφ) has length 1");
    }
}

#[test]
fn the_bytes_double_with_every_qubit() {
    assert_eq!(vector_bytes(1), Some(32));
    assert_eq!(vector_bytes(26), Some(1 << 30), "26 qubits are 1 GiB");
    assert_eq!(vector_bytes(30), Some(16 << 30), "30 qubits are 16 GiB");
    assert_eq!(vector_bytes(40), Some(16 << 40), "40 qubits are 16 TiB");
    assert_eq!(vector_bytes(59), Some(1 << 63));
    for n in [60, 63, 64, 65, 1000, usize::MAX] {
        assert_eq!(vector_bytes(n), None, "16 × 2^{n} does not fit in a u64");
    }
}

#[test]
fn a_new_state_is_all_zeros() {
    for n in 1..=12 {
        let state = State::new(n).expect("a small register");
        assert_eq!(state.qubits(), n);
        assert_eq!(state.amplitudes().len(), 1 << n);
        assert_eq!(state.bytes(), vector_bytes(n).unwrap());
        assert_eq!(state.amplitudes()[0], C::ONE, "|0…0⟩ is index 0");
        assert!(state.amplitudes()[1..].iter().all(|&a| a == C::ZERO));
        assert_eq!(state.norm(), 1.0);
    }
}

#[test]
fn a_register_that_is_too_large_or_empty_is_an_error() {
    assert_eq!(MAX_QUBITS, 32, "the stated limit: 64 GiB");
    for n in [0, MAX_QUBITS + 1, 40, 63, 64, 65, usize::MAX] {
        assert_eq!(
            State::new(n),
            Err(Error::Qubits { n, max: MAX_QUBITS }),
            "State::new({n})"
        );
        assert_eq!(
            State::basis(n, 0),
            Err(Error::Qubits { n, max: MAX_QUBITS }),
            "State::basis({n}, 0)"
        );
    }
}

#[test]
fn a_basis_state_has_its_one_where_its_index_is() {
    let state = State::basis(3, 6).unwrap();
    assert_eq!(state.amplitudes()[6], C::ONE);
    assert_eq!(state.probability(6), Ok(1.0));
    assert_eq!(
        ket(6, 3),
        "|110⟩",
        "qubits 1 and 2 set, qubit 0 on the right"
    );
    for n in 1..=5 {
        for index in 0..1 << n {
            let state = State::basis(n, index).unwrap();
            for (i, a) in state.amplitudes().iter().enumerate() {
                assert_eq!(*a, if i == index { C::ONE } else { C::ZERO });
            }
        }
        assert_eq!(
            State::basis(n, 1 << n),
            Err(Error::Index {
                index: 1 << n,
                len: 1 << n
            })
        );
    }
    assert_eq!(
        State::basis(2, usize::MAX),
        Err(Error::Index {
            index: usize::MAX,
            len: 4
        })
    );
}

#[test]
fn a_ket_has_qubit_0_on_the_right() {
    assert_eq!(ket(0, 1), "|0⟩");
    assert_eq!(ket(1, 1), "|1⟩");
    assert_eq!(ket(1, 3), "|001⟩");
    assert_eq!(ket(4, 3), "|100⟩");
    assert_eq!(ket(5, 4), "|0101⟩");
    assert_eq!(ket(0, 0), "|⟩");
    assert_eq!(ket(255, 8), "|11111111⟩");
    assert_eq!(ket(9, 3), "|001⟩", "a bit above the register is left out");
    assert_eq!(ket(usize::MAX, 2), "|11⟩");
}

#[test]
fn amplitudes_are_taken_as_they_are() {
    for len in [0, 1, 3, 5, 6, 12, 1000] {
        assert_eq!(
            State::from_amplitudes(vec![C::ONE; len]),
            Err(Error::Length(len)),
            "{len} amplitudes"
        );
    }
    let state = State::from_amplitudes(vec![C::new(3.0, 0.0), C::new(0.0, 4.0)]).unwrap();
    assert_eq!(state.qubits(), 1);
    assert_eq!(state.norm(), 5.0, "not normalised, and not changed");
    assert_eq!(state.probabilities(), vec![9.0, 16.0]);
    let four = State::from_amplitudes(vec![C::ZERO; 4]).unwrap();
    assert_eq!(four.qubits(), 2);
    assert_eq!(four.norm(), 0.0);
}

#[test]
fn a_probability_is_the_squared_length() {
    let state = State::from_amplitudes(vec![C::new(0.6, 0.0), C::new(0.0, 0.8)]).unwrap();
    assert_eq!(state.probability(0), Ok(0.6 * 0.6));
    assert_eq!(state.probability(1), Ok(0.8 * 0.8));
    assert_eq!(state.probability(2), Err(Error::Index { index: 2, len: 2 }));
    let state = random_state(6, 3);
    let p = state.probabilities();
    assert_eq!(p.len(), 64);
    for (i, a) in state.amplitudes().iter().enumerate() {
        assert_eq!(p[i], a.norm_sqr());
        assert_eq!(state.probability(i), Ok(a.norm_sqr()));
    }
    assert!((p.iter().sum::<f64>() - 1.0).abs() < 1e-12);
    assert!((state.norm() - 1.0).abs() < 1e-12);
}

#[test]
fn errors_say_what_is_wrong() {
    let errors = [
        Error::Qubits { n: 40, max: 32 },
        Error::Length(3),
        Error::Memory { bytes: 1 << 36 },
        Error::Index { index: 8, len: 8 },
        Error::Qubit {
            qubit: 3,
            qubits: 3,
        },
        Error::SameQubit(1),
        Error::NotUnitary,
    ];
    for e in errors {
        let boxed: Box<dyn std::error::Error> = Box::new(e.clone());
        assert!(!boxed.to_string().is_empty(), "{e:?} says nothing");
    }
}
