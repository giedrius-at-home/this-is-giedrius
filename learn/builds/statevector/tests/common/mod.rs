//! What the milestones' tests share: states that are the same on every
//! run, a second way to apply a gate to compare with, and ways to compare
//! amplitudes.
//!
//! The second way is the textbook's: a gate on n qubits is a 2ⁿ × 2ⁿ
//! matrix, built here entry by entry from its definition and multiplied
//! with the vector. It is slow and plain, and it shares no code with the
//! pair loop, so where the two agree the pair loop is right.
//!
//! Every test file uses some of this and none uses all of it.
#![allow(dead_code)]

use statevector::{C, Matrix, SplitMix64, State};

/// Within `tol` in both parts.
pub fn close(a: C, b: C, tol: f64) -> bool {
    (a.re - b.re).abs() <= tol && (a.im - b.im).abs() <= tol
}

/// Every amplitude of `state` within `tol` of `want`, or a message that
/// names the first that is not.
pub fn assert_amps(state: &State, want: &[C], tol: f64, what: &str) {
    let have = state.amplitudes();
    assert_eq!(have.len(), want.len(), "{what}: the number of amplitudes");
    for (i, (h, w)) in have.iter().zip(want).enumerate() {
        assert!(
            close(*h, *w, tol),
            "{what}: amplitude {i} is {h:?}, expected {w:?} (within {tol})"
        );
    }
}

/// The same amplitudes to the last bit of every part.
pub fn same_bits(a: &[C], b: &[C]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.re.to_bits() == y.re.to_bits() && x.im.to_bits() == y.im.to_bits())
}

/// A state of `n` qubits with every amplitude different and none 0,
/// scaled to length 1: the same for the same seed.
pub fn random_state(n: usize, seed: u64) -> State {
    let mut rng = SplitMix64::new(seed);
    let mut amps: Vec<C> = (0..1usize << n)
        .map(|_| C::new(rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0))
        .collect();
    let norm = amps
        .iter()
        .map(|a| a.re * a.re + a.im * a.im)
        .sum::<f64>()
        .sqrt();
    for a in &mut amps {
        *a = C::new(a.re / norm, a.im / norm);
    }
    State::from_amplitudes(amps).expect("a power of two of amplitudes")
}

/// The product of two complex numbers, written out here so that the model
/// does not lean on the code under test.
fn mul(a: C, b: C) -> C {
    C::new(a.re * b.re - a.im * b.im, a.re * b.im + a.im * b.re)
}

fn add(a: C, b: C) -> C {
    C::new(a.re + b.re, a.im + b.im)
}

/// The full 2ⁿ × 2ⁿ matrix of `m` on `target` where every qubit of
/// `controls` is 1. Column j is what basis state j becomes: if j's
/// control bits are all 1, row j with bit `target` set to b gets
/// m[b][bit target of j]; otherwise row j gets 1.
// The indices are the definition here, so the loops are over them.
#[allow(clippy::needless_range_loop)]
pub fn full(m: &Matrix, controls: &[usize], target: usize, n: usize) -> Vec<Vec<C>> {
    let len = 1usize << n;
    let mut u = vec![vec![C::new(0.0, 0.0); len]; len];
    for j in 0..len {
        if controls.iter().all(|&c| j >> c & 1 == 1) {
            let bit = j >> target & 1;
            for b in 0..2 {
                let i = (j & !(1 << target)) | (b << target);
                u[i][j] = m[b][bit];
            }
        } else {
            u[j][j] = C::new(1.0, 0.0);
        }
    }
    u
}

/// `u` times the amplitudes.
pub fn times(u: &[Vec<C>], amps: &[C]) -> Vec<C> {
    u.iter()
        .map(|row| {
            row.iter()
                .zip(amps)
                .fold(C::new(0.0, 0.0), |sum, (&x, &a)| add(sum, mul(x, a)))
        })
        .collect()
}

/// The amplitudes after `m` on `target`, controlled by `controls`, by the
/// full matrix.
pub fn by_matrix(state: &State, m: &Matrix, controls: &[usize], target: usize) -> Vec<C> {
    times(
        &full(m, controls, target, state.qubits()),
        state.amplitudes(),
    )
}

/// The outcome of one shot by the walk: the first index whose running sum
/// of probabilities is above `u`, or the last index with a probability
/// that is not 0.
pub fn walk(probabilities: &[f64], u: f64) -> usize {
    let mut sum = 0.0;
    let mut last = 0;
    for (i, &p) in probabilities.iter().enumerate() {
        sum += p;
        if u < sum {
            return i;
        }
        if p > 0.0 {
            last = i;
        }
    }
    last
}

/// A unitary matrix that is none of the named gates: a rotation by
/// `theta` about an axis, with phases, built from cos and sin.
pub fn some_unitary(theta: f64, phi: f64, lambda: f64) -> Matrix {
    let (c, s) = ((theta / 2.0).cos(), (theta / 2.0).sin());
    [
        [C::new(c, 0.0), C::new(-s * lambda.cos(), -s * lambda.sin())],
        [
            C::new(s * phi.cos(), s * phi.sin()),
            C::new(c * (phi + lambda).cos(), c * (phi + lambda).sin()),
        ],
    ]
}

/// A folder of the test's own under the system's temporary folder,
/// removed when it is dropped.
pub struct Scratch(pub std::path::PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Scratch {
        let dir =
            std::env::temp_dir().join(format!("statevector-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a scratch folder");
        Scratch(dir)
    }

    /// Writes `text` to the file `name` in the folder, and gives its path.
    pub fn file(&self, name: &str, text: &str) -> std::path::PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("a scratch file");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
