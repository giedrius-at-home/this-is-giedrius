//! Milestone 7: a half-precision exchange with a loss scale, and
//! accumulation.
//!
//! *Mixed precision and gradient accumulation*: a gradient below 2⁻²⁴
//! is zero in half precision, and multiplying first by a scale S lifts it
//! into range; divided by S again in `f32`, it comes back. Here the
//! weights and the arithmetic stay `f32` and only the exchange is half,
//! which halves the bytes every rank sends (the compression the bound of
//! *All-reduce and the network under it* leaves room for).
//!
//! **[`exchange`]**, in this order:
//!
//! 1. every value multiplied by the scale, in `f32` (`x * scale`), BEFORE
//!    anything is rounded to the wire: scaled after, a small gradient
//!    would already be zero;
//! 2. `all_reduce` with the algorithm and the wire;
//! 3. if any value of the sum is infinite or NaN, the exchange returns
//!    false and leaves the sums as they are: every rank holds the same
//!    bits, so every rank decides the same;
//! 4. otherwise every value divided by the scale, in `f32` (`x / scale`),
//!    and it returns true.
//!
//! With a scale of 1 and `Wire::F32` every step is exact: the result is
//! `all_reduce`'s, bit for bit.
//!
//! **[`update_scale`]** is GradScaler's rule with a back-off of 0.5 and a
//! growth of 2. With a `growth_interval` of 0 the scale never changes.
//! Otherwise: after an infinity, the scale is halved and the count of good
//! steps set to 0; after a good step the count goes up by one, and when it
//! reaches the interval, the scale is doubled (unless that would make it
//! infinite) and the count set to 0.
//!
//! **What milestone 7 writes:** [`exchange`] and [`update_scale`], and
//! then `ddp::Rank::step` calls them in place of its plain all-reduce, as
//! that module's steps 3 to 5 say.
//!
//! **Accumulation** is already written: `train::take_batches` has taken
//! `config.accumulate` = k micro-batches a step since milestone 1, and
//! `Trainer` and `Rank` sum whatever it gives them. Milestone 7's tests
//! check what that makes: their gradients go into the same running sum,
//! one micro-batch after another, and the sum is divided once by the count
//! of all of them; on R ranks the sum is exchanged once a step, not once a
//! micro-batch (`no_sync`). PyTorch divides each micro-batch's loss by k
//! instead, which is the same mean when the micro-batches are equal and is
//! equal to a large batch only up to rounding; summing first makes k
//! micro-batches of b exactly one batch of k·b, to the bit.

use std::io;

use crate::allreduce::{Algorithm, all_reduce};
use crate::config::State;
use crate::transport::{Transport, Wire};

/// Scales, all-reduces and unscales `grad` as the module says. Returns
/// whether every value of the sum was finite.
pub fn exchange(
    t: &mut dyn Transport,
    grad: &mut [f32],
    algorithm: Algorithm,
    wire: Wire,
    scale: f32,
) -> io::Result<bool> {
    for x in grad.iter_mut() {
        *x *= scale;
    }
    all_reduce(t, grad, algorithm, wire)?;
    if grad.iter().any(|x| !x.is_finite()) {
        return Ok(false);
    }
    for x in grad.iter_mut() {
        *x /= scale;
    }
    Ok(true)
}

/// GradScaler's rule on `state.scale` and `state.good_steps`.
pub fn update_scale(state: &mut State, found_inf: bool, growth_interval: u32) {
    if growth_interval == 0 {
        return;
    }
    if found_inf {
        state.scale *= 0.5;
        state.good_steps = 0;
        return;
    }
    state.good_steps += 1;
    if state.good_steps == growth_interval {
        if (state.scale * 2.0).is_finite() {
            state.scale *= 2.0;
        }
        state.good_steps = 0;
    }
}
