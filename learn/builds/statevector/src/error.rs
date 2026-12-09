//! GIVEN: what can go wrong with a state or a gate. You do not write
//! this file, but read it: every function that can fail returns one of
//! these, and the tests ask for the exact one.
//!
//! Nothing in this crate panics on a size, an index or a qubit it is
//! given. Errors of the OpenQASM parser, which carry a line number, are
//! [`crate::qasm::ParseError`].

use std::fmt;

/// An operation on a state that cannot be done.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A register of `n` qubits, where this crate takes 1 to `max`
    /// ([`crate::MAX_QUBITS`]).
    Qubits { n: usize, max: usize },
    /// A vector of this many amplitudes: not a power of two of at least
    /// 2, or more than 2^MAX_QUBITS.
    Length(usize),
    /// The memory for a vector of this many bytes could not be had.
    Memory { bytes: u64 },
    /// Basis state `index` of a vector of `len` amplitudes.
    Index { index: usize, len: usize },
    /// Qubit `qubit` of a register of `qubits`.
    Qubit { qubit: usize, qubits: usize },
    /// One qubit named twice in one gate: as a control and the target, or
    /// as two of the controls.
    SameQubit(usize),
    /// A matrix given as a gate that is not unitary.
    NotUnitary,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Qubits { n, max } => {
                write!(
                    f,
                    "a register of {n} qubits: this simulator takes 1 to {max}"
                )
            }
            Error::Length(len) => write!(
                f,
                "{len} amplitudes: a state has a power of two of them, at least 2"
            ),
            Error::Memory { bytes } => write!(f, "could not allocate {bytes} bytes"),
            Error::Index { index, len } => {
                write!(f, "basis state {index} of a vector of {len} amplitudes")
            }
            Error::Qubit { qubit, qubits } => {
                write!(f, "qubit {qubit} of a register of {qubits} qubits")
            }
            Error::SameQubit(q) => write!(f, "qubit {q} is named twice in one gate"),
            Error::NotUnitary => write!(f, "the matrix is not unitary"),
        }
    }
}

impl std::error::Error for Error {}
