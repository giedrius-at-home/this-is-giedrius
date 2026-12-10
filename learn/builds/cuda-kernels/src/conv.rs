//! Milestone 4: a two-dimensional convolution with its border.
//!
//! An image of `width` × `height` floats, row-major, and a square filter
//! of side k = 2r + 1 (r the radius), row-major. Output pixel (x, y) is
//!
//! ```text
//! sum over fy = 0..k, then fx = 0..k, of  filter[fy·k + fx] · pixel(x + fx − r, y + fy − r)
//! ```
//!
//! added in that order into an `f32` that starts at 0.0, each term the
//! weight times the pixel, rounded, then added. This is cross-correlation,
//! what PyTorch's `conv2d` computes (it does not flip the filter). A pixel
//! outside the image is 0.0 with [`Border::Zero`] (PyTorch's
//! `padding = r`) and the nearest pixel of the image with
//! [`Border::Clamp`] (each coordinate clamped to the image). The heat
//! stencil of *Domain decomposition and halo exchange* is one such
//! convolution, with a fixed filter.
//!
//! The direct kernel gives each thread one output pixel, x along the
//! width, and reads for each tap the weight and then the pixel from global
//! memory (no pixel load for a tap outside the image with `Zero`).
//!
//! The tiled kernel gives each block of T × T threads a T × T tile of the
//! output, and first copies the input tile it needs, with its **halo** of r
//! pixels on every side, (T + 2r)² words, into shared memory: word
//! sy·(T + 2r) + sx holds pixel (bx·T + sx − r, by·T + sy − r), with the
//! border applied as it is copied (with `Zero`, 0.0 and no load). The
//! block's T² threads share the copying: thread j (its linear index) copies
//! words j, j + T², j + 2T², … Then a barrier, and each thread whose pixel
//! is inside the image sums its taps in the same order, the weights from
//! global memory and the pixels from shared memory, and stores. Every
//! thread copies and reaches the barrier, also those past the image's edge.
//! The result equals the direct kernel's to the bit.

use crate::exec::{Buf, Device, Kernel, KernelError, Stats, Thread, ThreadFuture};
use crate::launch::{Dim, Launch};

/// What lies outside the image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Border {
    Zero,
    Clamp,
}

/// The direct convolution, over any two-dimensional grid that covers the
/// image.
#[derive(Clone, Copy, Debug)]
pub struct Conv2d {
    pub width: usize,
    pub height: usize,
    pub radius: usize,
    pub border: Border,
    pub input: Buf,
    pub filter: Buf,
    pub output: Buf,
}

impl Kernel for Conv2d {
    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        todo!()
    }
}

/// The tiled convolution with tiles of `tile` × `tile` output pixels,
/// launched in blocks of `tile` × `tile`. Its shared memory is
/// (tile + 2·radius)² words.
#[derive(Clone, Copy, Debug)]
pub struct Conv2dTiled {
    pub width: usize,
    pub height: usize,
    pub radius: usize,
    pub border: Border,
    pub tile: usize,
    pub input: Buf,
    pub filter: Buf,
    pub output: Buf,
}

impl Kernel for Conv2dTiled {
    fn shared_words(&self) -> usize {
        todo!()
    }

    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        todo!()
    }
}

/// The direct convolution in blocks of 16 × 16 over the image.
pub fn conv2d(dev: &mut Device, conv: Conv2d) -> Result<Stats, KernelError> {
    todo!()
}

/// The tiled convolution in blocks of `tile` × `tile` over the image.
pub fn conv2d_tiled(dev: &mut Device, conv: Conv2dTiled) -> Result<Stats, KernelError> {
    todo!()
}
