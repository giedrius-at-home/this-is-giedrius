//! Milestones 4 and 5: the micro-kernel, the one loop where nearly all
//! the time of a fast product is spent.
//!
//! A micro-kernel multiplies two small packed pieces and returns a small
//! tile of the result, [`MR`] rows by [`NR`] columns, which it keeps in
//! registers the whole time (that is **register blocking**):
//!
//! - `a` is a **micro-panel of A**: [`MR`] rows by `depth` columns,
//!   stored column by column, so `a[k * MR + r]` is row `r` of column
//!   `k`;
//! - `b` is a **micro-panel of B**: `depth` rows by [`NR`] columns,
//!   stored row by row, so `b[k * NR + c]` is column `c` of row `k`;
//! - the tile is stored row by row: `out[r * NR + c]`.
//!
//! Both panels are read front to back, [`MR`] and [`NR`] values a step,
//! which is why they are packed that way ([`crate::packed`]).
//!
//! # What a kernel computes, exactly
//!
//! Every cell of the tile is one sum, taken in order from `0.0`:
//!
//! ```text
//! out[r * NR + c] = a[r]·b[c] + a[MR + r]·b[NR + c] + … (depth terms, k = 0, 1, …)
//! ```
//!
//! - [`Kernel::Portable`] rounds each product and then each sum, as
//!   `sum += x * y` does. It is safe Rust, written so that the compiler
//!   vectorises it.
//! - [`Kernel::Neon`] and [`Kernel::Avx2Fma`] use a fused multiply-add
//!   for every step, which rounds once, as `sum = x.mul_add(y, sum)`
//!   does. They are written with the intrinsics of `std::arch`.
//!
//! So the two kinds differ in the last bits, each is the same on every
//! run, and the tests hold each to its own sum exactly.
//!
//! # Two architectures in one file
//!
//! `std::arch::aarch64` exists only when the crate is compiled for
//! AArch64, and `std::arch::x86_64` only for x86-64. Code that names
//! either must be compiled only there: put
//! `#[cfg(target_arch = "aarch64")]` on everything that is NEON and
//! `#[cfg(target_arch = "x86_64")]` on everything that is AVX2, or the
//! crate will not build on the other kind of machine. The three names of
//! [`Kernel`] exist everywhere; what differs is whether a kernel is
//! available.
//!
//! # The rule for `unsafe`
//!
//! This module is the only place in the crate where `unsafe` is allowed,
//! and only for two things: loading and storing a register through a
//! pointer, and calling a function compiled for instructions
//! (`#[target_feature(enable = "…")]`) that the processor was asked
//! about first. Every block is as small as it can be and has a
//! `// SAFETY:` comment that says why it is sound at that place.
//! [`Kernel::run`] is a safe function: no slices a caller passes and no
//! kernel a caller names may cause undefined behaviour.

/// The rows of a micro-tile.
pub const MR: usize = 4;

/// The columns of a micro-tile.
///
/// 4 × 8 is 32 running sums of `f64`: 16 registers of two lanes with
/// NEON, 8 registers of four lanes with AVX2. Each sum is a chain (the
/// lesson on vectorisation), and there are enough of them here to keep
/// the fused multiply-add units of a current core busy.
pub const NR: usize = 8;

/// A micro-kernel: which code computes the [`MR`] × [`NR`] tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    /// Safe Rust with no intrinsics, for any processor. Named
    /// `portable`.
    Portable,
    /// NEON intrinsics from `std::arch::aarch64`, with a fused
    /// multiply-add. For AArch64: an ARM server, an Apple silicon Mac.
    /// Named `neon`.
    Neon,
    /// AVX2 and FMA intrinsics from `std::arch::x86_64`. For an x86-64
    /// processor that has both. Named `avx2+fma`.
    Avx2Fma,
}

impl Kernel {
    /// Every kernel, the portable one first.
    pub const ALL: [Kernel; 3] = [Kernel::Portable, Kernel::Neon, Kernel::Avx2Fma];

    /// Its name: `portable`, `neon` or `avx2+fma`.
    pub fn name(self) -> &'static str {
        todo!()
    }

    /// Whether the processor this program is running on can run it,
    /// asked at run time.
    ///
    /// `Portable` always can. `Neon` can on AArch64 when the processor
    /// reports NEON (`is_aarch64_feature_detected!`), and never on
    /// another architecture. `Avx2Fma` can on x86-64 when the processor
    /// reports both `avx2` and `fma` (`is_x86_feature_detected!`), and
    /// never on another architecture.
    pub fn is_available(self) -> bool {
        todo!()
    }

    /// The fastest kernel this processor can run: `Neon` or `Avx2Fma`
    /// when it is available, and `Portable` otherwise.
    pub fn detect() -> Kernel {
        todo!()
    }

    /// Computes the tile: `out` is overwritten with the product of the
    /// micro-panel `a` and the micro-panel `b`, as the top of this
    /// module sets out. What `out` held before does not matter.
    ///
    /// The `depth` is `a.len() / MR`. A depth of 0 gives a tile of
    /// zeros.
    ///
    /// # Panics
    ///
    /// - When this kernel is not available on this processor, with a
    ///   message that contains `is not available`.
    /// - When the panels do not fit together, with a message that
    ///   contains `micro-panels`: `a.len()` must be a multiple of
    ///   [`MR`], `b.len()` a multiple of [`NR`], and both the same
    ///   depth.
    pub fn run(self, a: &[f64], b: &[f64], out: &mut [f64; MR * NR]) {
        todo!()
    }
}
