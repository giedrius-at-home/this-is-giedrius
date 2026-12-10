//! Milestone 1: the state.
//!
//! A state of n qubits is a vector of 2ⁿ amplitudes, indexed 0 to
//! 2ⁿ − 1. Qubit q is bit q of the index, and qubit 0 is the least
//! significant bit, as in Qiskit and OpenQASM; a ket is written with
//! qubit 0 on the right, so |110⟩ is index 6, qubits 1 and 2 set.
//! Nielsen and Chuang, and most textbooks, draw the first qubit as the
//! most significant instead: keep that in mind when you check a test
//! against a book.
//!
//! An amplitude is two `f64`, 16 bytes, so n qubits take 16 × 2ⁿ bytes:
//! 26 qubits 1 GiB, 30 qubits 16 GiB, 40 qubits 16 TiB. A size that does
//! not fit is refused with an [`Error`], never with a panic or an abort.

use crate::complex::C;
use crate::error::Error;

/// The most qubits a state of this crate may have: 32, a vector of
/// 64 GiB. More than one machine's memory needs ranks, which this crate
/// leaves out.
pub const MAX_QUBITS: usize = 32;

/// The bytes of the vector of `n` qubits, 16 × 2ⁿ, or `None` where that
/// does not fit in a `u64` (from n = 60 on).
pub fn vector_bytes(n: usize) -> Option<u64> {
    todo!()
}

/// Basis state `index` of `qubits` qubits as a ket, one digit for each
/// qubit and qubit 0 on the right: `ket(6, 3)` is `"|110⟩"`, `ket(1, 4)`
/// is `"|0001⟩"`. Digits of `index` above `qubits` are left out.
pub fn ket(index: usize, qubits: usize) -> String {
    todo!()
}

/// The state of a register of 1 to [`MAX_QUBITS`] qubits: its 2ⁿ
/// amplitudes, amplitude i at index i.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    amps: Vec<C>,
}

impl State {
    /// |0…0⟩ on `n` qubits: amplitude 1 at index 0 and 0 everywhere else.
    ///
    /// `n` from 1 to [`MAX_QUBITS`], or [`Error::Qubits`]. Memory that
    /// cannot be had is [`Error::Memory`], not an abort: reserve it with
    /// `Vec::try_reserve_exact` before you fill it.
    pub fn new(n: usize) -> Result<State, Error> {
        todo!()
    }

    /// Basis state `index` of `n` qubits: amplitude 1 at `index`, 0
    /// elsewhere. `n` as in [`State::new`]; an index of 2ⁿ or more is
    /// [`Error::Index`].
    pub fn basis(n: usize, index: usize) -> Result<State, Error> {
        todo!()
    }

    /// A state with exactly these amplitudes. Their number must be a power
    /// of two from 2 to 2^MAX_QUBITS, or it is [`Error::Length`]. They are
    /// taken as they are: nothing checks or changes their length, so a
    /// test can build a state that is not normalised on purpose.
    pub fn from_amplitudes(amps: Vec<C>) -> Result<State, Error> {
        todo!()
    }

    /// The number of qubits, n.
    pub fn qubits(&self) -> usize {
        todo!()
    }

    /// The amplitudes, 2ⁿ of them, amplitude i at index i.
    pub fn amplitudes(&self) -> &[C] {
        todo!()
    }

    /// The bytes the vector takes: 16 × 2ⁿ.
    pub fn bytes(&self) -> u64 {
        todo!()
    }

    /// The length of the vector: the square root of the sum of the
    /// squared lengths of the amplitudes. 1 for a state; every gate keeps
    /// it.
    pub fn norm(&self) -> f64 {
        todo!()
    }

    /// The probability of reading basis state `index`: its amplitude's
    /// [`C::norm_sqr`]. An index of 2ⁿ or more is [`Error::Index`].
    pub fn probability(&self, index: usize) -> Result<f64, Error> {
        todo!()
    }

    /// The probability of every index, in order: each amplitude's
    /// [`C::norm_sqr`].
    pub fn probabilities(&self) -> Vec<f64> {
        todo!()
    }
}
