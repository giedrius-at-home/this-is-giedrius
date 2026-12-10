//! Milestone 6: Reed-Solomon erasure coding over GF(2⁸).
//!
//! # The field
//!
//! A byte is an element of GF(2⁸) built on the polynomial x⁸ + x⁴ + x³ +
//! x² + 1, [`POLY`] `0x11D`: Plank's `0435` (octal) and Linux's RAID 6
//! polynomial. Adding is XOR. Multiplying goes through two tables, as in
//! the lesson *RAID and erasure coding*: `exp[i]` is 2ⁱ (start at 1; to
//! go from 2ⁱ to 2ⁱ⁺¹ shift left one bit, and if the result has bit 8 set,
//! XOR it with `0x11D`), and `log` is its inverse; then a · b =
//! `exp[(log[a] + log[b]) mod 255]` for non-zero a and b, and 0 if either
//! is 0. The 255 non-zero elements form one cycle: 2²⁵⁵ = 1.
//!
//! # The code
//!
//! A k + m code multiplies k data units by a (k + m) × k **coding
//! matrix** whose top k rows are the identity, so the data units are
//! stored as they are, and whose bottom m rows give the parity units, byte
//! by byte: parity unit i, byte t, is the sum over j of
//! `matrix[k + i][j] · data[j][t]`. Every k × k matrix made of any k of its
//! rows must be invertible, so that any k surviving units give the data
//! back. The matrix is built as Plank and Ding's correction (2005) to
//! Plank's 1997 tutorial builds it, the construction of the lesson's
//! script:
//!
//! 1. Start from the (k + m) × k Vandermonde matrix: row i is i⁰, i¹, …,
//!    iᵏ⁻¹, with i the field element of the number i (row 0 is 1, 0, …, 0)
//!    and powers in the field.
//! 2. For each column r from 0 to k − 1, using only column operations
//!    (which keep every k × k submatrix invertible):
//!    - if `V[r][r]` is 0, swap column r with the first column c > r whose
//!      `V[r][c]` is not 0;
//!    - multiply column r by the inverse of `V[r][r]`, making it 1;
//!    - for every other column c with `V[r][c]` not 0, subtract
//!      `V[r][c]` × column r from column c (subtracting is XOR).
//!
//! Column operations are a multiplication on the right, and only one
//! matrix of the form V × T has the identity on top, so the same matrix is
//! V × (V's top k rows)⁻¹: compute it either way. For k = 4, m = 2 the
//! parity rows come out `1b 1c 12 14` and `1c 1b 14 12`, as the lesson
//! printed.
//!
//! **Decoding.** Take the rows of k surviving units, any k of them (the
//! first k that survive, in order), as a k × k matrix; invert it by
//! Gauss-Jordan elimination in the field; multiply the surviving units by
//! the inverse, byte by byte: that gives the k data units.

use crate::wire::FsError;

/// x⁸ + x⁴ + x³ + x² + 1.
pub const POLY: u16 = 0x11D;

/// 2ⁱ in the field, for any `i` (taken modulo 255).
pub fn gf_exp(i: usize) -> u8 {
    todo!()
}

/// The logarithm of `a` to the base 2: the i in 0..255 with 2ⁱ = a.
///
/// # Panics
///
/// If `a` is 0, which has none.
pub fn gf_log(a: u8) -> u8 {
    todo!()
}

/// a · b in the field.
pub fn gf_mul(a: u8, b: u8) -> u8 {
    todo!()
}

/// The b with a · b = 1.
///
/// # Panics
///
/// If `a` is 0, which has none.
pub fn gf_inv(a: u8) -> u8 {
    todo!()
}

/// The inverse of a square matrix over the field, by Gauss-Jordan
/// elimination, or `None` if it is singular (or not square).
pub fn invert(matrix: &[Vec<u8>]) -> Option<Vec<Vec<u8>>> {
    todo!()
}

/// A k + m Reed-Solomon code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    // Your fields: k, m and the coding matrix.
}

impl Code {
    /// The code with Plank and Ding's coding matrix.
    ///
    /// # Panics
    ///
    /// Unless 1 ≤ k, 1 ≤ m and k + m ≤ 256.
    pub fn new(k: usize, m: usize) -> Code {
        todo!()
    }

    pub fn k(&self) -> usize {
        todo!()
    }

    pub fn m(&self) -> usize {
        todo!()
    }

    /// All k + m rows of the coding matrix: the identity, then the parity
    /// rows.
    pub fn matrix(&self) -> &[Vec<u8>] {
        todo!()
    }

    /// The m parity units of k data units, which must all be the same
    /// length.
    ///
    /// # Panics
    ///
    /// If there are not k units, or their lengths differ.
    pub fn encode(&self, data: &[&[u8]]) -> Vec<Vec<u8>> {
        todo!()
    }

    /// The k data units from any k of the k + m units: `units[s]` is unit
    /// `s` (data units first, then parity) if it survived. The surviving
    /// units must be the same length. [`FsError::Unavailable`] if fewer
    /// than k survive.
    ///
    /// # Panics
    ///
    /// If `units` does not have k + m entries, or the surviving units
    /// differ in length.
    pub fn decode(&self, units: &[Option<&[u8]>]) -> Result<Vec<Vec<u8>>, FsError> {
        todo!()
    }
}
