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

/// Where pixel (x, y), perhaps outside the image, comes from: an index of
/// the image, or nothing (zero).
fn source(width: usize, height: usize, border: Border, x: isize, y: isize) -> Option<usize> {
    let (w, h) = (width as isize, height as isize);
    match border {
        Border::Zero => ((0..w).contains(&x) && (0..h).contains(&y)).then(|| (y * w + x) as usize),
        Border::Clamp => Some((y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize),
    }
}

impl Kernel for Conv2d {
    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            let g = t.global();
            let (w, h, r) = (self.width, self.height, self.radius);
            if g.x < w && g.y < h {
                let k = 2 * r + 1;
                let mut sum = 0.0_f32;
                for fy in 0..k {
                    for fx in 0..k {
                        let weight = t.load(self.filter, fy * k + fx)?;
                        let x = (g.x + fx) as isize - r as isize;
                        let y = (g.y + fy) as isize - r as isize;
                        let pixel = match source(w, h, self.border, x, y) {
                            Some(i) => t.load(self.input, i)?,
                            None => 0.0,
                        };
                        sum += weight * pixel;
                    }
                }
                t.store(self.output, g.y * w + g.x, sum)?;
            }
            Ok(())
        })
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
        let side = self.tile + 2 * self.radius;
        side * side
    }

    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            let (w, h, r, tile) = (self.width, self.height, self.radius, self.tile);
            let side = tile + 2 * r;
            let (b, th) = (t.block_idx(), t.thread_idx());
            let me = th.y * tile + th.x;
            for j in (me..side * side).step_by(tile * tile) {
                let (sx, sy) = (j % side, j / side);
                let x = (b.x * tile + sx) as isize - r as isize;
                let y = (b.y * tile + sy) as isize - r as isize;
                let pixel = match source(w, h, self.border, x, y) {
                    Some(i) => t.load(self.input, i)?,
                    None => 0.0,
                };
                t.shared_store(j, pixel)?;
            }
            t.sync().await;
            let g = t.global();
            if g.x < w && g.y < h {
                let k = 2 * r + 1;
                let mut sum = 0.0_f32;
                for fy in 0..k {
                    for fx in 0..k {
                        let weight = t.load(self.filter, fy * k + fx)?;
                        sum += weight * t.shared_load((th.y + fy) * side + th.x + fx)?;
                    }
                }
                t.store(self.output, g.y * w + g.x, sum)?;
            }
            Ok(())
        })
    }
}

/// The direct convolution in blocks of 16 × 16 over the image.
pub fn conv2d(dev: &mut Device, conv: Conv2d) -> Result<Stats, KernelError> {
    let launch = Launch::over(conv.width, conv.height, Dim::new(16, 16))?;
    dev.launch(&conv, launch)
}

/// The tiled convolution in blocks of `tile` × `tile` over the image.
pub fn conv2d_tiled(dev: &mut Device, conv: Conv2dTiled) -> Result<Stats, KernelError> {
    let launch = Launch::over(conv.width, conv.height, Dim::new(conv.tile, conv.tile))?;
    dev.launch(&conv, launch)
}
