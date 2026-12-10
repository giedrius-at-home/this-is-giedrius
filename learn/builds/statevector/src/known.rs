//! Milestone 4: known states and the quantum Fourier transform.
//!
//! Each is built from the gates of milestones 2 and 3, as a circuit
//! would build it, except [`uniform`], which is written directly because
//! the measurements need it at 26 qubits and more, where n passes over
//! the vector would take seconds.

use crate::complex::C;
use crate::error::Error;
use crate::gates::Gate;
use crate::state::State;

/// The Bell state (|00⟩ + |11⟩)/√2: H on qubit 0, then CNOT from qubit 0
/// to qubit 1, on |00⟩.
pub fn bell() -> State {
    todo!()
}

/// The GHZ state of `n` qubits, (|0…0⟩ + |1…1⟩)/√2: H on qubit 0, then a
/// CNOT from each qubit to the next, 0 to 1, 1 to 2 and so on. For n = 1
/// it is (|0⟩ + |1⟩)/√2, and for n = 2 the Bell state. `n` as in
/// [`State::new`].
pub fn ghz(n: usize) -> Result<State, Error> {
    todo!()
}

/// The uniform superposition of `n` qubits, what H on every qubit makes
/// of |0…0⟩: every amplitude 1/√(2ⁿ), computed once as
/// `1.0 / (2ⁿ as f64).sqrt()` and written into every slot. `n` as in
/// [`State::new`].
pub fn uniform(n: usize) -> Result<State, Error> {
    todo!()
}

impl State {
    /// The quantum Fourier transform on all n qubits, which takes basis
    /// state x to the amplitudes e^(2πi·x·k/N)/√N for every k, N = 2ⁿ.
    ///
    /// Build it as a circuit, not from the formula: for each qubit j from
    /// the top, n − 1, down to 0, H on j and then, for each lower qubit k
    /// from j − 1 down to 0, the controlled phase of angle π/2^(j−k) on k
    /// and j; at the end, swap qubit q with qubit n − 1 − q for every q
    /// below n/2. That is n(n − 1)/2 controlled phases, n H and ⌊n/2⌋
    /// swaps.
    pub fn qft(&mut self) {
        todo!()
    }

    /// The inverse of [`State::qft`]: its gates in reverse order, each
    /// replaced by its inverse (the controlled phases with the angle
    /// negated). It takes the amplitudes e^(2πi·x·k/N)/√N back to basis
    /// state x.
    pub fn inverse_qft(&mut self) {
        todo!()
    }
}
