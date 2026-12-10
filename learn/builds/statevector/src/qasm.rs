//! Milestone 7: a parser for a small part of OpenQASM 3.
//!
//! The subset, as the OpenQASM 3.1 specification writes it
//! (openqasm.com), one statement or more on a line, each ending with
//! `;`, and a statement never running over two lines:
//!
//! ```text
//! OPENQASM 3.1;               // optional, 3, 3.0 or 3.1, and only first
//! include "stdgates.inc";     // the standard gates; no other include
//! qubit[3] q;                 // one qubit register (`qubit q;` is one qubit)
//! bit[3] c;                   // at most one bit register, 1 to 64 bits
//! reset q;                    // or `reset q[0];`, only before the first gate
//! h q[0];                     // a gate on qubits q[i]
//! h q;                        // a one-qubit gate on every qubit of q
//! rz(pi/4) q[1];              // an angle: see below
//! cx q[0], q[1];              // control first, then target
//! ctrl(2) @ x q[0], q[1], q[2];   // controls first, then the target
//! c[0] = measure q[0];        // or `c = measure q;` for the whole register,
//! measure q[1] -> c[1];       // or the older arrow form
//! ```
//!
//! The gates: `x`, `y`, `z`, `h`, `s`, `sdg`, `t`, `tdg`, `p(λ)` and its
//! alias `phase(λ)`, `rz(θ)` on one qubit; `cx` (and `CX`), `cz`,
//! `cp(λ)` (and `cphase(λ)`) and `swap` on two; `ccx` on three. The
//! modifier `ctrl @` or `ctrl(k) @` goes before a one-qubit gate and adds
//! one or k controls, which come first among its qubits.
//!
//! An angle is a number (`0.5`, `2`, `1e-3`) or `pi` (also `π`), or such
//! terms joined by `*` and `/`, read left to right, each term with an
//! optional `-` before it, or several, and spaces anywhere: `pi/4`,
//! `-pi/2`, `--1`, `3*pi/4`, `pi*0.25`. Nothing else is an angle: not
//! `inf`, not `nan`.
//!
//! Comments run from `//` to the end of the line. A measurement comes
//! after every gate: this subset does not measure in the middle of a
//! circuit.
//!
//! Everything else is an error, with the number of the line it is on,
//! counted from 1. Statements of OpenQASM that the subset leaves out
//! (`qreg`, `creg`, `gate`, `def`, `if`, `for`, `while`, `barrier`, other
//! modifiers, `ctrl @` twice or on a gate of two or more qubits, another
//! include, a reset after a gate, another version) are
//! [`ErrorKind::Unsupported`], so that a file that is good OpenQASM is not
//! called wrong. Two cases are [`ErrorKind::Syntax`] all the same, to keep
//! the subset small: a whole register as an operand of a gate of two or
//! more qubits, and a measurement between registers of different sizes.

use std::fmt;

use crate::circuit::{Circuit, Op};
use crate::gates::Gate;
use crate::state::MAX_QUBITS;

/// What is wrong with a program, and on which line, counted from 1.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseError {
    /// The line of the statement, counted from 1.
    pub line: usize,
    /// What is wrong.
    pub kind: ErrorKind,
}

/// The kinds of [`ParseError`].
#[derive(Clone, Debug, PartialEq)]
pub enum ErrorKind {
    /// A statement that cannot be read; the text says what was expected.
    Syntax(String),
    /// Good OpenQASM that this subset leaves out; the text names it.
    Unsupported(String),
    /// A gate the subset does not know: any name not listed above, the
    /// built-in `U` and the other gates of `stdgates.inc` included.
    UnknownGate(String),
    /// A gate with the wrong number of qubits; `gate` is the gate as
    /// written with its modifier, for example `ctrl(2) @ x`.
    Arity {
        gate: String,
        expected: usize,
        found: usize,
    },
    /// A gate with the wrong number of angles.
    Parameters {
        gate: String,
        expected: usize,
        found: usize,
    },
    /// A qubit or a bit used before its register is declared.
    NoRegister,
    /// A register name that was not declared.
    UnknownRegister(String),
    /// A second qubit register, a second bit register, or a register
    /// named like the other.
    Redeclared(String),
    /// A register of this size: qubits 1 to MAX_QUBITS, bits 1 to 64.
    Size(usize),
    /// Index `index` of a register of `size`.
    OutOfRange { index: usize, size: usize },
    /// One qubit named twice in one gate.
    SameQubit(usize),
    /// A gate or a reset after a measurement.
    AfterMeasure,
}

impl fmt::Display for ParseError {
    /// `line 2: ` and then what is wrong.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

impl std::error::Error for ParseError {}

/// The angle that `text` writes, in the grammar of the module's
/// documentation, or `None` if it is not one.
pub fn angle(text: &str) -> Option<f64> {
    todo!()
}

/// The circuit that `text` writes, or the first error in it.
pub fn parse(text: &str) -> Result<Circuit, ParseError> {
    todo!()
}
