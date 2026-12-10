//! Milestone 7: a circuit as data.
//!
//! A [`Circuit`] is what [`crate::qasm::parse`] reads from a file: the
//! size of the registers, the gates in order, and which qubit each
//! classical bit reads at the end. It runs on a fresh |0…0⟩, and its
//! measurements are sampled from the state the gates leave.

use std::collections::BTreeMap;

use crate::error::Error;
use crate::gates::Gate;
use crate::parallel::Threads;
use crate::rng::SplitMix64;
use crate::state::State;

/// One step of a circuit.
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// `gate` on `target` where every qubit of `controls` is 1 (no
    /// controls: a plain gate).
    Gate {
        gate: Gate,
        controls: Vec<usize>,
        target: usize,
    },
    /// The two qubits exchanged.
    Swap(usize, usize),
}

/// A circuit: `qubits` qubits starting at |0…0⟩, the `ops` in order, and
/// a classical register of `bits` bits, of which bit `b` reads qubit `q`
/// for each `(q, b)` in `measures`, after the last op.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Circuit {
    /// The size of the qubit register.
    pub qubits: usize,
    /// The size of the classical register (0 if there is none).
    pub bits: usize,
    /// The gates, in the order they are applied.
    pub ops: Vec<Op>,
    /// `(qubit, bit)`: the measurements, in the order they were written.
    pub measures: Vec<(usize, usize)>,
}

impl Circuit {
    /// The state after every op, applied to |0…0⟩ on `qubits` qubits with
    /// [`State::controlled_threads`] (a swap as [`State::swap`]). The
    /// errors are those of the state and the gates.
    pub fn run(&self, threads: &Threads) -> Result<State, Error> {
        let mut state = State::new(self.qubits)?;
        for op in &self.ops {
            match op {
                Op::Gate {
                    gate,
                    controls,
                    target,
                } => state.controlled_threads(gate, controls, *target, threads)?,
                Op::Swap(a, b) => state.swap(*a, *b)?,
            }
        }
        Ok(state)
    }

    /// The classical register's counts over `shots` shots of `state`.
    ///
    /// Each shot is an index from [`State::sample`] (one call for all the
    /// shots); bit `b` of the register is bit `q` of that index for each
    /// `(q, b)` in `measures`, a later measurement of the same bit winning,
    /// and a bit never measured is 0. The key is the register written as
    /// `bits` digits, bit 0 on the right, as OpenQASM writes a bit string:
    /// `"01"` is bit 0 set. With no classical register every shot is the
    /// empty string.
    pub fn counts(
        &self,
        state: &State,
        shots: usize,
        rng: &mut SplitMix64,
    ) -> BTreeMap<String, usize> {
        let mut counts = BTreeMap::new();
        for index in state.sample(shots, rng) {
            let mut register = vec![b'0'; self.bits];
            for &(q, b) in &self.measures {
                register[self.bits - 1 - b] = if index >> q & 1 == 1 { b'1' } else { b'0' };
            }
            let key = String::from_utf8(register).expect("digits");
            *counts.entry(key).or_insert(0) += 1;
        }
        counts
    }
}
