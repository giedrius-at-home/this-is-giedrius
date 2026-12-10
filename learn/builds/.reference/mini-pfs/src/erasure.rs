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

/// `EXP[i]` = 2ⁱ for i in 0..510 (twice round the cycle, so that a sum of
/// two logs needs no modulo), and `LOG[a]` its inverse for a ≠ 0.
const TABLES: ([u8; 510], [u8; 256]) = tables();

const fn tables() -> ([u8; 510], [u8; 256]) {
    let mut exp = [0u8; 510];
    let mut log = [0u8; 256];
    let mut x: u16 = 1;
    let mut i = 0;
    while i < 255 {
        exp[i] = x as u8;
        exp[i + 255] = x as u8;
        log[x as usize] = i as u8;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= POLY;
        }
        i += 1;
    }
    (exp, log)
}

/// 2ⁱ in the field, for any `i` (taken modulo 255).
pub fn gf_exp(i: usize) -> u8 {
    TABLES.0[i % 255]
}

/// The logarithm of `a` to the base 2: the i in 0..255 with 2ⁱ = a.
///
/// # Panics
///
/// If `a` is 0, which has none.
pub fn gf_log(a: u8) -> u8 {
    assert!(a != 0, "0 has no logarithm");
    TABLES.1[usize::from(a)]
}

/// a · b in the field.
pub fn gf_mul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 {
        0
    } else {
        TABLES.0[usize::from(TABLES.1[usize::from(a)]) + usize::from(TABLES.1[usize::from(b)])]
    }
}

/// The b with a · b = 1.
///
/// # Panics
///
/// If `a` is 0, which has none.
pub fn gf_inv(a: u8) -> u8 {
    assert!(a != 0, "0 has no inverse");
    TABLES.0[255 - usize::from(TABLES.1[usize::from(a)])]
}

/// The inverse of a square matrix over the field, by Gauss-Jordan
/// elimination, or `None` if it is singular (or not square).
pub fn invert(matrix: &[Vec<u8>]) -> Option<Vec<Vec<u8>>> {
    let n = matrix.len();
    if matrix.iter().any(|row| row.len() != n) {
        return None;
    }
    // Each row with the identity's row beside it: [A | I], reduced to
    // [I | A⁻¹].
    let mut rows: Vec<Vec<u8>> = matrix
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let mut wide = row.clone();
            wide.extend((0..n).map(|j| u8::from(i == j)));
            wide
        })
        .collect();
    for col in 0..n {
        let pivot = (col..n).find(|&r| rows[r][col] != 0)?;
        rows.swap(col, pivot);
        let f = gf_inv(rows[col][col]);
        for x in &mut rows[col] {
            *x = gf_mul(*x, f);
        }
        let pivot_row = rows[col].clone();
        for (r, row) in rows.iter_mut().enumerate() {
            let f = row[col];
            if r != col && f != 0 {
                for (x, &p) in row.iter_mut().zip(&pivot_row) {
                    *x ^= gf_mul(f, p);
                }
            }
        }
    }
    Some(rows.into_iter().map(|row| row[n..].to_vec()).collect())
}

/// A k + m Reed-Solomon code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    k: usize,
    m: usize,
    matrix: Vec<Vec<u8>>,
}

impl Code {
    /// The code with Plank and Ding's coding matrix.
    ///
    /// # Panics
    ///
    /// Unless 1 ≤ k, 1 ≤ m and k + m ≤ 256.
    pub fn new(k: usize, m: usize) -> Code {
        assert!(
            k >= 1 && m >= 1 && k + m <= 256,
            "a k + m code needs 1 ≤ k, 1 ≤ m, k + m ≤ 256"
        );
        let vandermonde: Vec<Vec<u8>> = (0..k + m)
            .map(|i| {
                (0..k)
                    .map(|j| match (i, j) {
                        (_, 0) => 1,
                        (0, _) => 0,
                        _ => gf_exp(usize::from(gf_log(i as u8)) * j),
                    })
                    .collect()
            })
            .collect();
        // Column operations are a multiplication on the right, so the
        // matrix they end at, with the identity on top, is V × T where T
        // is the inverse of V's top k rows.
        let t = invert(&vandermonde[..k]).expect("a Vandermonde matrix's top rows are invertible");
        let v = vandermonde
            .iter()
            .map(|row| {
                (0..k)
                    .map(|c| {
                        row.iter()
                            .zip(&t)
                            .fold(0, |acc, (&a, t_row)| acc ^ gf_mul(a, t_row[c]))
                    })
                    .collect()
            })
            .collect();
        Code { k, m, matrix: v }
    }

    pub fn k(&self) -> usize {
        self.k
    }

    pub fn m(&self) -> usize {
        self.m
    }

    /// All k + m rows of the coding matrix: the identity, then the parity
    /// rows.
    pub fn matrix(&self) -> &[Vec<u8>] {
        &self.matrix
    }

    /// The m parity units of k data units, which must all be the same
    /// length.
    ///
    /// # Panics
    ///
    /// If there are not k units, or their lengths differ.
    pub fn encode(&self, data: &[&[u8]]) -> Vec<Vec<u8>> {
        assert_eq!(
            data.len(),
            self.k,
            "a code of k = {} encodes k units",
            self.k
        );
        let len = data[0].len();
        assert!(
            data.iter().all(|d| d.len() == len),
            "the units differ in length"
        );
        self.matrix[self.k..]
            .iter()
            .map(|row| combine(row, data, len))
            .collect()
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
        assert_eq!(units.len(), self.k + self.m, "decode takes k + m entries");
        let alive: Vec<usize> = (0..units.len())
            .filter(|&s| units[s].is_some())
            .take(self.k)
            .collect();
        if alive.len() < self.k {
            return Err(FsError::Unavailable);
        }
        let chosen: Vec<&[u8]> = alive.iter().map(|&s| units[s].expect("alive")).collect();
        let len = chosen[0].len();
        assert!(
            chosen.iter().all(|u| u.len() == len),
            "the units differ in length"
        );
        if alive.iter().enumerate().all(|(i, &s)| i == s) {
            // The data units themselves: nothing to compute.
            return Ok(chosen.iter().map(|u| u.to_vec()).collect());
        }
        let rows: Vec<Vec<u8>> = alive.iter().map(|&s| self.matrix[s].clone()).collect();
        let inverse = invert(&rows).expect("every k rows of the matrix are invertible");
        Ok(inverse
            .iter()
            .map(|row| combine(row, &chosen, len))
            .collect())
    }
}

/// The sum over j of `row[j] · units[j]`, byte by byte.
fn combine(row: &[u8], units: &[&[u8]], len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    for (&c, unit) in row.iter().zip(units) {
        if c == 0 {
            continue;
        }
        if c == 1 {
            for (o, &b) in out.iter_mut().zip(unit.iter()) {
                *o ^= b;
            }
            continue;
        }
        // One row of the multiplication table for c.
        let mut times = [0u8; 256];
        for (b, t) in times.iter_mut().enumerate() {
            *t = gf_mul(c, b as u8);
        }
        for (o, &b) in out.iter_mut().zip(unit.iter()) {
            *o ^= times[usize::from(b)];
        }
    }
    out
}
