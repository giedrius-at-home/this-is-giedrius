//! Milestone 7: reference data for the CUDA half.
//!
//! The programs in `cuda/` read their inputs and the expected outputs from
//! files this module writes, so that a kernel on the GPU is checked against
//! numbers computed somewhere else, by other code. A **case** is a folder:
//!
//! ```text
//! data/saxpy/params.txt   x.f32  y.f32  want.f32  scale.f32
//! data/matmul/params.txt  a.f32  b.f32  want.f32  scale.f32
//! data/conv2d/params.txt  input.f32  filter.f32  want.f32  scale.f32
//! ```
//!
//! `params.txt` has one `key value` a line, in the order the case gives
//! them, each line ending in `\n`; numbers are written as Rust's `{}` prints
//! them. An **array file** (`.f32`) is a 16-byte header, then rows × cols
//! floats, row-major, each 4 bytes little-endian:
//!
//! ```text
//! bytes 0..4    the magic "CKF1"
//! bytes 4..8    rows, u32 little-endian
//! bytes 8..12   cols, u32 little-endian
//! bytes 12..16  0, u32 (reserved)
//! ```
//!
//! **Inputs** come from [`Rng::new`]`(seed)` by [`Rng::signed`], in the
//! order the case lists its input arrays, each array whole before the next.
//! **Expected outputs** are computed in `f64` from the `f32` inputs, in the
//! order of the kernel's sum, and rounded once to `f32`: the exact answer,
//! nearly. The order of that `f64` sum is not part of the contract: a
//! product of two `f32` is exact in `f64`, and another order of the `f64`
//! additions moves the sum by at most about (terms) × 2⁻⁵³ × `scale`,
//! which changes the `f32` it rounds to in hardly any element. The tests
//! compare `want` bit for bit with the sum in the kernel's order on inputs
//! where the order does not show, and do not try to tell orders apart: an
//! `f64` sum in another order is not wrong, and the check below is some
//! hundred million times wider than the difference.
//! A GPU's answer differs from it (a fused multiply-add, another
//! order of additions), so the check allows `tol` × u × `scale[i]` at
//! element i, u = 2⁻²⁴: `scale[i]` is the sum of the absolute values of the
//! terms that make element i, computed in `f64` and rounded to `f32`, and
//! `tol` covers the roundings of a sum of that many terms (the bound of
//! *Floating-point error and when it grows*) and once more for each side's
//! last rounding: 2 for SAXPY, n + 2 for the product, k² + 2 for the
//! convolution with k² taps. A wrong index, a missing term or TF32's ten
//! bits of mantissa exceed it by far.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use crate::rng::Rng;

/// The first four bytes of an array file.
pub const MAGIC: [u8; 4] = *b"CKF1";
/// The bytes before the floats.
pub const HEADER: usize = 16;
/// u, the unit of `tol`: half the gap between 1.0 and the next `f32`.
pub const U: f64 = 1.0 / 16_777_216.0;

/// Why an array file was refused, in the order they are checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataError {
    /// Fewer than [`HEADER`] bytes.
    TooShort { len: usize },
    /// The first four bytes are not [`MAGIC`].
    BadMagic,
    /// The reserved word is not 0.
    Reserved,
    /// The file is not HEADER + 4 × rows × cols bytes long.
    WrongLength { expected: usize, got: usize },
    /// The file could not be read: the `io::Error`'s text.
    Io(String),
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

/// A named array of rows × cols floats.
#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    pub name: String,
    pub rows: usize,
    pub cols: usize,
    pub values: Vec<f32>,
}

/// A case: its folder's name, its parameters and its arrays, inputs
/// first, then `want` and `scale`.
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub arrays: Vec<Array>,
}

impl Case {
    /// The array called `name`. Panics if there is none.
    pub fn array(&self, name: &str) -> &[f32] {
        &self
            .arrays
            .iter()
            .find(|a| a.name == name)
            .unwrap_or_else(|| panic!("the case {} has no array {name}", self.name))
            .values
    }

    /// The parameter called `key`. Panics if there is none.
    pub fn param(&self, key: &str) -> &str {
        &self
            .params
            .iter()
            .find(|(k, _)| k == key)
            .unwrap_or_else(|| panic!("the case {} has no parameter {key}", self.name))
            .1
    }
}

/// The bytes of an array file holding `values` as rows × cols. Panics
/// unless there are rows × cols values.
pub fn encode(rows: usize, cols: usize, values: &[f32]) -> Vec<u8> {
    assert_eq!(values.len(), rows * cols, "rows × cols values");
    let mut out = Vec::with_capacity(HEADER + 4 * values.len());
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&(rows as u32).to_le_bytes());
    out.extend_from_slice(&(cols as u32).to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// The rows, cols and values of an array file's bytes.
pub fn decode(bytes: &[u8]) -> Result<(usize, usize, Vec<f32>), DataError> {
    if bytes.len() < HEADER {
        return Err(DataError::TooShort { len: bytes.len() });
    }
    if bytes[..4] != MAGIC {
        return Err(DataError::BadMagic);
    }
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 bytes"));
    if word(12) != 0 {
        return Err(DataError::Reserved);
    }
    let (rows, cols) = (word(4) as usize, word(8) as usize);
    let expected = HEADER + 4 * rows * cols;
    if bytes.len() != expected {
        return Err(DataError::WrongLength {
            expected,
            got: bytes.len(),
        });
    }
    let values = bytes[HEADER..]
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes(c.try_into().expect("4 bytes")))
        .collect();
    Ok((rows, cols, values))
}

/// Writes an array file.
pub fn write_array(path: &Path, rows: usize, cols: usize, values: &[f32]) -> io::Result<()> {
    fs::write(path, encode(rows, cols, values))
}

/// Reads an array file.
pub fn read_array(path: &Path) -> Result<(usize, usize, Vec<f32>), DataError> {
    let bytes = fs::read(path).map_err(|e| DataError::Io(e.to_string()))?;
    decode(&bytes)
}

/// Writes `case` into `dir/<case.name>/`, making the folders it needs:
/// `params.txt` and one `<name>.f32` for each array.
pub fn write_case(dir: &Path, case: &Case) -> io::Result<()> {
    let folder = dir.join(&case.name);
    fs::create_dir_all(&folder)?;
    let params: String = case
        .params
        .iter()
        .map(|(k, v)| format!("{k} {v}\n"))
        .collect();
    fs::write(folder.join("params.txt"), params)?;
    for a in &case.arrays {
        write_array(
            &folder.join(format!("{}.f32", a.name)),
            a.rows,
            a.cols,
            &a.values,
        )?;
    }
    Ok(())
}

fn array(name: &str, rows: usize, cols: usize, values: Vec<f32>) -> Array {
    Array {
        name: name.to_owned(),
        rows,
        cols,
        values,
    }
}

fn params(pairs: &[(&str, String)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

/// SAXPY on n elements: parameters `kernel saxpy`, `n`, `a`, `tol` (2),
/// `seed`; arrays x and y (1 × n, from the generator in that order),
/// want = a·x + y and scale = |a·x| + |y|.
pub fn saxpy_case(n: usize, a: f32, seed: u64) -> Case {
    let mut rng = Rng::new(seed);
    let x = rng.signed_vec(n);
    let y = rng.signed_vec(n);
    let (a64, mut want, mut scale) = (f64::from(a), Vec::with_capacity(n), Vec::with_capacity(n));
    for (&xi, &yi) in x.iter().zip(&y) {
        let ax = a64 * f64::from(xi);
        want.push((ax + f64::from(yi)) as f32);
        scale.push((ax.abs() + f64::from(yi).abs()) as f32);
    }
    Case {
        name: "saxpy".to_owned(),
        params: params(&[
            ("kernel", "saxpy".to_owned()),
            ("n", n.to_string()),
            ("a", a.to_string()),
            ("tol", "2".to_owned()),
            ("seed", seed.to_string()),
        ]),
        arrays: vec![
            array("x", 1, n, x),
            array("y", 1, n, y),
            array("want", 1, n, want),
            array("scale", 1, n, scale),
        ],
    }
}

/// C = A·B of n × n matrices: parameters `kernel matmul`, `n`, `tol`
/// (n + 2), `seed`; arrays a and b (n × n, in that order), want and scale
/// (n × n, the sums over k = 0..n).
pub fn matmul_case(n: usize, seed: u64) -> Case {
    let mut rng = Rng::new(seed);
    let a = rng.signed_vec(n * n);
    let b = rng.signed_vec(n * n);
    let mut want = vec![0.0; n * n];
    let mut scale = vec![0.0; n * n];
    let mut sum = vec![0.0_f64; n];
    let mut abs = vec![0.0_f64; n];
    for row in 0..n {
        sum.fill(0.0);
        abs.fill(0.0);
        for k in 0..n {
            let aik = f64::from(a[row * n + k]);
            for (col, bkj) in b[k * n..(k + 1) * n].iter().enumerate() {
                let term = aik * f64::from(*bkj);
                sum[col] += term;
                abs[col] += term.abs();
            }
        }
        for col in 0..n {
            want[row * n + col] = sum[col] as f32;
            scale[row * n + col] = abs[col] as f32;
        }
    }
    Case {
        name: "matmul".to_owned(),
        params: params(&[
            ("kernel", "matmul".to_owned()),
            ("n", n.to_string()),
            ("tol", (n + 2).to_string()),
            ("seed", seed.to_string()),
        ]),
        arrays: vec![
            array("a", n, n, a),
            array("b", n, n, b),
            array("want", n, n, want),
            array("scale", n, n, scale),
        ],
    }
}

/// The convolution with [`crate::conv::Border::Zero`]: parameters `kernel
/// conv2d`, `width`, `height`, `radius`, `border zero`, `tol` (k² + 2),
/// `seed`; arrays input (height × width) and filter (k × k, where k is
/// 2·radius + 1), in that order, want and scale (height × width, the sums
/// over the taps in the kernel's order).
pub fn conv_case(width: usize, height: usize, radius: usize, seed: u64) -> Case {
    let k = 2 * radius + 1;
    let mut rng = Rng::new(seed);
    let input = rng.signed_vec(width * height);
    let filter = rng.signed_vec(k * k);
    let mut want = Vec::with_capacity(width * height);
    let mut scale = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let (mut sum, mut abs) = (0.0_f64, 0.0_f64);
            for fy in 0..k {
                for fx in 0..k {
                    let (sx, sy) = ((x + fx).wrapping_sub(radius), (y + fy).wrapping_sub(radius));
                    if sx < width && sy < height {
                        let term =
                            f64::from(filter[fy * k + fx]) * f64::from(input[sy * width + sx]);
                        sum += term;
                        abs += term.abs();
                    }
                }
            }
            want.push(sum as f32);
            scale.push(abs as f32);
        }
    }
    Case {
        name: "conv2d".to_owned(),
        params: params(&[
            ("kernel", "conv2d".to_owned()),
            ("width", width.to_string()),
            ("height", height.to_string()),
            ("radius", radius.to_string()),
            ("border", "zero".to_owned()),
            ("tol", (k * k + 2).to_string()),
            ("seed", seed.to_string()),
        ]),
        arrays: vec![
            array("input", height, width, input),
            array("filter", k, k, filter),
            array("want", height, width, want),
            array("scale", height, width, scale),
        ],
    }
}

/// The result of comparing an answer with the expected one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Check {
    /// Elements whose difference exceeds tol × u × scale, or that are not
    /// numbers.
    pub bad: usize,
    /// The first of them.
    pub first_bad: Option<usize>,
    /// The largest |got − want| ÷ (u × scale), over all elements; a
    /// difference where scale is 0, or a NaN, makes it infinite.
    pub worst: f64,
}

impl Check {
    /// Whether every element is within the tolerance.
    pub fn passed(&self) -> bool {
        self.bad == 0
    }
}

/// Compares `got` with `want`, element by element, as the module says,
/// in `f64`. Panics unless the three have one length.
pub fn check(got: &[f32], want: &[f32], scale: &[f32], tol: f64) -> Check {
    assert!(got.len() == want.len() && want.len() == scale.len());
    let mut result = Check {
        bad: 0,
        first_bad: None,
        worst: 0.0,
    };
    for (i, ((&g, &w), &s)) in got.iter().zip(want).zip(scale).enumerate() {
        let diff = (f64::from(g) - f64::from(w)).abs();
        let units = if diff == 0.0 {
            0.0
        } else if diff.is_nan() || s == 0.0 {
            f64::INFINITY
        } else {
            diff / (U * f64::from(s))
        };
        result.worst = result.worst.max(units);
        if units > tol {
            result.bad += 1;
            result.first_bad.get_or_insert(i);
        }
    }
    result
}
