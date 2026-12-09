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
    let n = u32::try_from(n).ok()?;
    16u64.checked_shl(n).filter(|bytes| bytes >> n == 16)
}

/// Basis state `index` of `qubits` qubits as a ket, one digit for each
/// qubit and qubit 0 on the right: `ket(6, 3)` is `"|110⟩"`, `ket(1, 4)`
/// is `"|0001⟩"`. Digits of `index` above `qubits` are left out.
pub fn ket(index: usize, qubits: usize) -> String {
    let digits: String = (0..qubits)
        .rev()
        .map(|q| {
            if q < usize::BITS as usize && index >> q & 1 == 1 {
                '1'
            } else {
                '0'
            }
        })
        .collect();
    format!("|{digits}⟩")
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
        let mut amps = zeros(n)?;
        amps[0] = C::ONE;
        Ok(State { amps })
    }

    /// Basis state `index` of `n` qubits: amplitude 1 at `index`, 0
    /// elsewhere. `n` as in [`State::new`]; an index of 2ⁿ or more is
    /// [`Error::Index`].
    pub fn basis(n: usize, index: usize) -> Result<State, Error> {
        let mut amps = zeros(n)?;
        let len = amps.len();
        let slot = amps.get_mut(index).ok_or(Error::Index { index, len })?;
        *slot = C::ONE;
        Ok(State { amps })
    }

    /// A state with exactly these amplitudes. Their number must be a power
    /// of two from 2 to 2^MAX_QUBITS, or it is [`Error::Length`]. They are
    /// taken as they are: nothing checks or changes their length, so a
    /// test can build a state that is not normalised on purpose.
    pub fn from_amplitudes(amps: Vec<C>) -> Result<State, Error> {
        let len = amps.len();
        if len < 2 || !len.is_power_of_two() || len.trailing_zeros() as usize > MAX_QUBITS {
            return Err(Error::Length(len));
        }
        Ok(State { amps })
    }

    /// The number of qubits, n.
    pub fn qubits(&self) -> usize {
        self.amps.len().trailing_zeros() as usize
    }

    /// The amplitudes, 2ⁿ of them, amplitude i at index i.
    pub fn amplitudes(&self) -> &[C] {
        &self.amps
    }

    /// The bytes the vector takes: 16 × 2ⁿ.
    pub fn bytes(&self) -> u64 {
        16 * self.amps.len() as u64
    }

    /// The length of the vector: the square root of the sum of the
    /// squared lengths of the amplitudes. 1 for a state; every gate keeps
    /// it.
    pub fn norm(&self) -> f64 {
        self.amps.iter().map(|a| a.norm_sqr()).sum::<f64>().sqrt()
    }

    /// The probability of reading basis state `index`: its amplitude's
    /// [`C::norm_sqr`]. An index of 2ⁿ or more is [`Error::Index`].
    pub fn probability(&self, index: usize) -> Result<f64, Error> {
        self.amps
            .get(index)
            .map(|a| a.norm_sqr())
            .ok_or(Error::Index {
                index,
                len: self.amps.len(),
            })
    }

    /// The probability of every index, in order: each amplitude's
    /// [`C::norm_sqr`].
    pub fn probabilities(&self) -> Vec<f64> {
        self.amps.iter().map(|a| a.norm_sqr()).collect()
    }

    /// The amplitudes, to change in place: for the gates of this crate.
    pub(crate) fn amps_mut(&mut self) -> &mut [C] {
        &mut self.amps
    }

    /// Qubit `q` exists in this register, or the error that says it does
    /// not.
    pub(crate) fn check(&self, q: usize) -> Result<(), Error> {
        let qubits = self.qubits();
        if q < qubits {
            Ok(())
        } else {
            Err(Error::Qubit { qubit: q, qubits })
        }
    }
}

/// 2ⁿ zeros, every page of them written, or the error that says why
/// not.
fn zeros(n: usize) -> Result<Vec<C>, Error> {
    if n == 0 || n > MAX_QUBITS {
        return Err(Error::Qubits { n, max: MAX_QUBITS });
    }
    let len = 1usize << n;
    let mut amps = Vec::new();
    amps.try_reserve_exact(len).map_err(|_| Error::Memory {
        bytes: 16 * len as u64,
    })?;
    amps.resize(len, C::ZERO);
    Ok(amps)
}
