//! Milestones 2 and 3: gates, applied in place by the pair loop.
//!
//! A gate on qubit q of n is a 2 × 2 matrix applied to every **pair** of
//! indices that differ only in bit q: i, whose bit q is 0, and
//! i + 2^q. Within a pair every other bit is fixed, so the pair is
//! changed as one qubit would be:
//!
//! ```text
//! new a_i       = m[0][0] · a_i + m[0][1] · a_(i+2^q)
//! new a_(i+2^q) = m[1][0] · a_i + m[1][1] · a_(i+2^q)
//! ```
//!
//! The 2ⁿ amplitudes fall into 2ⁿ⁻¹ pairs, every amplitude in exactly
//! one, so a gate is one pass over the vector, in place. A controlled
//! gate changes only the pairs whose control bits are all 1.
//!
//! The arithmetic of a pair is [`pair`]. Write it once and call it from
//! every loop you write, the parallel ones of milestone 6 included: then
//! every loop gives the same bits.

use crate::complex::C;
use crate::error::Error;
use crate::parallel::sweep;
use crate::state::State;

/// A 2 × 2 matrix of complex numbers, row by row: `m[row][column]`.
pub type Matrix = [[C; 2]; 2];

/// A gate on one qubit. The matrices are those of Nielsen and Chuang
/// (section 4.2): see [`Gate::matrix`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gate {
    /// Pauli X, the NOT: `[[0, 1], [1, 0]]`.
    X,
    /// Pauli Y: `[[0, −i], [i, 0]]`.
    Y,
    /// Pauli Z: `diag(1, −1)`.
    Z,
    /// Hadamard: `[[1, 1], [1, −1]] / √2`, with 1/√2 as
    /// `std::f64::consts::FRAC_1_SQRT_2`.
    H,
    /// S = `diag(1, i)`.
    S,
    /// S† = `diag(1, −i)`, OpenQASM's `sdg`.
    Sdg,
    /// T = `diag(1, e^(iπ/4))`, with e^(iπ/4) as
    /// `(FRAC_1_SQRT_2, FRAC_1_SQRT_2)`.
    T,
    /// T† = `diag(1, e^(−iπ/4))`, OpenQASM's `tdg`.
    Tdg,
    /// The phase gate P(φ) = `diag(1, e^(iφ))`, with e^(iφ) as
    /// [`C::cis`]: OpenQASM's `p`.
    P(f64),
    /// Rz(θ) = `diag(e^(−iθ/2), e^(iθ/2))`, each as [`C::cis`].
    Rz(f64),
    /// Any 2 × 2 matrix that is unitary (see [`is_unitary`]); one that
    /// is not is refused when it is applied, with [`Error::NotUnitary`].
    U(Matrix),
}

impl Gate {
    /// The gate's matrix. Entries that are 0, 1 or −1 are exact, and the
    /// others are computed as the variants say.
    pub fn matrix(&self) -> Matrix {
        use std::f64::consts::FRAC_1_SQRT_2 as R;
        let (o, l) = (C::ZERO, C::ONE);
        let diag = |d: C| [[l, o], [o, d]];
        match *self {
            Gate::X => [[o, l], [l, o]],
            Gate::Y => [[o, -C::I], [C::I, o]],
            Gate::Z => diag(-l),
            Gate::H => [
                [C::new(R, 0.0), C::new(R, 0.0)],
                [C::new(R, 0.0), C::new(-R, 0.0)],
            ],
            Gate::S => diag(C::I),
            Gate::Sdg => diag(-C::I),
            Gate::T => diag(C::new(R, R)),
            Gate::Tdg => diag(C::new(R, -R)),
            Gate::P(phi) => diag(C::cis(phi)),
            Gate::Rz(theta) => [[C::cis(-theta / 2.0), o], [o, C::cis(theta / 2.0)]],
            Gate::U(m) => m,
        }
    }

    /// The gate that undoes this one: X, Y, Z and H are their own; S and
    /// S†, T and T† undo each other; P(φ) and Rz(θ) are undone by P(−φ)
    /// and Rz(−θ); U(m) by U of m's conjugate transpose.
    pub fn inverse(&self) -> Gate {
        match *self {
            Gate::S => Gate::Sdg,
            Gate::Sdg => Gate::S,
            Gate::T => Gate::Tdg,
            Gate::Tdg => Gate::T,
            Gate::P(phi) => Gate::P(-phi),
            Gate::Rz(theta) => Gate::Rz(-theta),
            Gate::U(m) => Gate::U([
                [m[0][0].conj(), m[1][0].conj()],
                [m[0][1].conj(), m[1][1].conj()],
            ]),
            gate => gate,
        }
    }
}

/// Whether `m` is unitary: every entry of m†·m is within 1e-9 of the
/// identity's.
pub fn is_unitary(m: &Matrix) -> bool {
    (0..2).all(|i| {
        (0..2).all(|j| {
            let entry = m[0][i].conj() * m[0][j] + m[1][i].conj() * m[1][j];
            let want = if i == j { C::ONE } else { C::ZERO };
            (entry - want).abs() <= 1e-9
        })
    })
}

/// The arithmetic of one pair: the new `(a, b)` is
/// `(m[0][0] * a + m[0][1] * b, m[1][0] * a + m[1][1] * b)`, each product
/// and sum with the operators of [`C`], in exactly this order.
pub fn pair(m: &Matrix, a: C, b: C) -> (C, C) {
    (m[0][0] * a + m[0][1] * b, m[1][0] * a + m[1][1] * b)
}

impl State {
    /// Milestone 2: `gate` on qubit `target`, in place, one pass of the
    /// pair loop.
    ///
    /// A target of n or more is [`Error::Qubit`], and a `U` that is not
    /// unitary is [`Error::NotUnitary`]; either way the state is left as
    /// it was.
    pub fn apply(&mut self, gate: &Gate, target: usize) -> Result<(), Error> {
        self.controlled(gate, &[], target)
    }

    /// Milestone 3: `gate` on qubit `target` where every qubit in
    /// `controls` is 1, in place. No controls is [`State::apply`]; one
    /// control and X is CNOT; two and X is the Toffoli gate. The order of
    /// the controls does not matter.
    ///
    /// Only the pairs whose index has every control bit set are touched.
    /// A qubit out of range is [`Error::Qubit`], a qubit named twice
    /// (two equal controls, or a control that is the target) is
    /// [`Error::SameQubit`], and a `U` that is not unitary is
    /// [`Error::NotUnitary`]; in each case the state is left as it was.
    pub fn controlled(
        &mut self,
        gate: &Gate,
        controls: &[usize],
        target: usize,
    ) -> Result<(), Error> {
        let mask = self.prepare(gate, controls, target)?;
        let m = gate.matrix();
        sweep(self.amps_mut(), 0, target, mask, &m);
        Ok(())
    }

    /// CNOT: X on `target` where `control` is 1.
    pub fn cnot(&mut self, control: usize, target: usize) -> Result<(), Error> {
        self.controlled(&Gate::X, &[control], target)
    }

    /// CZ: the amplitudes whose bits `a` and `b` are both 1 multiplied by
    /// −1. It is symmetric: `cz(a, b)` and `cz(b, a)` are the same gate.
    pub fn cz(&mut self, a: usize, b: usize) -> Result<(), Error> {
        self.controlled(&Gate::Z, &[a], b)
    }

    /// The controlled phase, OpenQASM's `cp(φ)`: the amplitudes whose bits
    /// `a` and `b` are both 1 multiplied by e^(iφ). Symmetric, like CZ.
    pub fn cphase(&mut self, a: usize, b: usize, phi: f64) -> Result<(), Error> {
        self.controlled(&Gate::P(phi), &[a], b)
    }

    /// SWAP: qubits `a` and `b` exchanged, so that the amplitude at an
    /// index moves to the index with bits a and b exchanged. Three CNOTs
    /// make it. `swap(a, a)` is [`Error::SameQubit`].
    pub fn swap(&mut self, a: usize, b: usize) -> Result<(), Error> {
        self.prepare(&Gate::X, &[a], b)?;
        self.cnot(a, b)?;
        self.cnot(b, a)?;
        self.cnot(a, b)
    }

    /// Checks a gate before it is applied, and gives the mask of its
    /// control bits.
    pub(crate) fn prepare(
        &self,
        gate: &Gate,
        controls: &[usize],
        target: usize,
    ) -> Result<usize, Error> {
        self.check(target)?;
        let mut mask = 0;
        for &c in controls {
            self.check(c)?;
            if c == target || mask & (1 << c) != 0 {
                return Err(Error::SameQubit(c));
            }
            mask |= 1 << c;
        }
        if let Gate::U(m) = gate
            && !is_unitary(m)
        {
            return Err(Error::NotUnitary);
        }
        Ok(mask)
    }
}
