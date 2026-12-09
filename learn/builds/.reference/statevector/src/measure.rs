//! Milestone 5: measurement.
//!
//! A measurement is a sample. Reading all n qubits returns one index,
//! drawn with the probabilities of [`State::probabilities`]; reading one
//! qubit returns one bit, and leaves the state with that bit, the other
//! amplitudes gone and the rest stretched back to length 1.
//!
//! Every draw comes from a [`SplitMix64`] the caller hands in, one
//! `next_f64` a shot, so a test can say exactly which outcomes a seed
//! gives.

use std::collections::BTreeMap;

use crate::complex::C;
use crate::error::Error;
use crate::rng::SplitMix64;
use crate::state::State;

impl State {
    /// The probability that qubit `q` reads 1: the sum of the
    /// probabilities of the indices whose bit q is set, added in index
    /// order. A qubit out of range is [`Error::Qubit`].
    pub fn probability_one(&self, q: usize) -> Result<f64, Error> {
        Ok(self.halves(q)?.1)
    }

    /// The expectation of Z on qubit `q`: the probability that it reads 0
    /// minus the probability that it reads 1, each summed in index order.
    /// 1 for |0⟩, −1 for |1⟩, 0 for (|0⟩ + |1⟩)/√2. A qubit out of range
    /// is [`Error::Qubit`].
    pub fn expectation_z(&self, q: usize) -> Result<f64, Error> {
        let (zero, one) = self.halves(q)?;
        Ok(zero - one)
    }

    /// `shots` indices drawn from the state, one for each shot, in order.
    ///
    /// For each shot draw one `u = rng.next_f64()`, and walk the running
    /// sums of the probabilities in index order, s_i = s_(i−1) + p_i with
    /// s_(−1) = 0, each added as an `f64`: the outcome is the first index
    /// i with u < s_i. Where rounding leaves u at or above the last sum,
    /// the outcome is the last index whose probability is not 0 (and 0 if
    /// there is none).
    ///
    /// The walk costs 2ⁿ steps a shot. A binary search over the running
    /// sums, computed once, gives the same outcomes in n steps.
    pub fn sample(&self, shots: usize, rng: &mut SplitMix64) -> Vec<usize> {
        let mut sums = Vec::with_capacity(self.amplitudes().len());
        let mut sum = 0.0;
        let mut last = 0;
        for (i, a) in self.amplitudes().iter().enumerate() {
            let p = a.norm_sqr();
            if p > 0.0 {
                last = i;
            }
            sum += p;
            sums.push(sum);
        }
        (0..shots)
            .map(|_| {
                let u = rng.next_f64();
                let i = sums.partition_point(|&s| s <= u);
                if i < sums.len() { i } else { last }
            })
            .collect()
    }

    /// [`State::sample`] counted: how many times each index came out, for
    /// the indices that came out at least once.
    pub fn counts(&self, shots: usize, rng: &mut SplitMix64) -> BTreeMap<usize, usize> {
        let mut counts = BTreeMap::new();
        for i in self.sample(shots, rng) {
            *counts.entry(i).or_insert(0) += 1;
        }
        counts
    }

    /// Reads qubit `q`, and leaves the state as the reading left it.
    ///
    /// With p0 and p1 the probabilities that q reads 0 and 1, each summed
    /// in index order, draw one `u = rng.next_f64()`: the outcome is 0 if
    /// u < p0 or if p1 is 0, and 1 otherwise. Then every amplitude whose
    /// bit q is not the outcome becomes 0, and every other one is
    /// multiplied by 1/√p of the outcome ([`C::scale`] by `1.0 /
    /// p.sqrt()`), so the state has length 1 again.
    ///
    /// A qubit out of range is [`Error::Qubit`], and then nothing is
    /// drawn.
    pub fn measure(&mut self, q: usize, rng: &mut SplitMix64) -> Result<u8, Error> {
        let (zero, one) = self.halves(q)?;
        let u = rng.next_f64();
        let (outcome, p) = if u < zero || one == 0.0 {
            (0, zero)
        } else {
            (1, one)
        };
        let k = 1.0 / p.sqrt();
        for (i, a) in self.amps_mut().iter_mut().enumerate() {
            *a = if (i >> q & 1) as u8 == outcome {
                a.scale(k)
            } else {
                C::ZERO
            };
        }
        Ok(outcome)
    }

    /// The probabilities that qubit `q` reads 0 and 1, each summed in
    /// index order.
    fn halves(&self, q: usize) -> Result<(f64, f64), Error> {
        self.check(q)?;
        let (mut zero, mut one) = (0.0, 0.0);
        for (i, a) in self.amplitudes().iter().enumerate() {
            if i >> q & 1 == 0 {
                zero += a.norm_sqr();
            } else {
                one += a.norm_sqr();
            }
        }
        Ok((zero, one))
    }
}
