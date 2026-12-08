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
        match self {
            Kernel::Portable => "portable",
            Kernel::Neon => "neon",
            Kernel::Avx2Fma => "avx2+fma",
        }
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
        match self {
            Kernel::Portable => true,
            Kernel::Neon => neon_detected(),
            Kernel::Avx2Fma => avx2_fma_detected(),
        }
    }

    /// The fastest kernel this processor can run: `Neon` or `Avx2Fma`
    /// when it is available, and `Portable` otherwise.
    pub fn detect() -> Kernel {
        [Kernel::Neon, Kernel::Avx2Fma]
            .into_iter()
            .find(|kernel| kernel.is_available())
            .unwrap_or(Kernel::Portable)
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
        assert!(
            self.is_available(),
            "the {} kernel is not available on this processor",
            self.name()
        );
        assert!(
            a.len().is_multiple_of(MR)
                && b.len().is_multiple_of(NR)
                && a.len() / MR == b.len() / NR,
            "the micro-panels do not fit: {} values of A ({MR} a step) and {} of B ({NR} a step)",
            a.len(),
            b.len()
        );
        match self {
            Kernel::Portable => portable(a, b, out),
            #[cfg(target_arch = "aarch64")]
            Kernel::Neon => {
                // SAFETY: `neon` needs a processor with NEON, and the
                // first assertion of this function found it on this one.
                unsafe { neon(a, b, out) }
            }
            #[cfg(target_arch = "x86_64")]
            Kernel::Avx2Fma => {
                // SAFETY: `avx2_fma` needs a processor with AVX2 and FMA,
                // and the first assertion of this function found both on
                // this one.
                unsafe { avx2_fma(a, b, out) }
            }
            _ => unreachable!("a kernel for another architecture is never available"),
        }
    }
}

#[cfg(target_arch = "aarch64")]
fn neon_detected() -> bool {
    std::arch::is_aarch64_feature_detected!("neon")
}

#[cfg(not(target_arch = "aarch64"))]
fn neon_detected() -> bool {
    false
}

#[cfg(target_arch = "x86_64")]
fn avx2_fma_detected() -> bool {
    std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma")
}

#[cfg(not(target_arch = "x86_64"))]
fn avx2_fma_detected() -> bool {
    false
}

/// The tile in safe Rust. The 32 running sums are a local array, each
/// step reads two arrays whose lengths the compiler knows, and nothing
/// in the loop can panic, so the compiler keeps the sums in registers
/// and turns the inner two loops into vector multiplies and adds.
fn portable(a: &[f64], b: &[f64], out: &mut [f64; MR * NR]) {
    // The panels as steps: `[f64; MR]` of A and `[f64; NR]` of B.
    let (a, _) = a.as_chunks::<MR>();
    let (b, _) = b.as_chunks::<NR>();
    let mut tile = [[0.0; NR]; MR];
    for (a, b) in a.iter().zip(b) {
        for (row, a_r) in tile.iter_mut().zip(a) {
            for (sum, b_c) in row.iter_mut().zip(b) {
                *sum += a_r * b_c;
            }
        }
    }
    out.copy_from_slice(tile.as_flattened());
}

/// The tile with NEON: sixteen registers of two running sums each, four
/// to a row of the tile. A step loads the eight values of B's row into
/// four registers and does sixteen fused multiply-adds, each a pair of
/// B's values times one value of A.
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
fn neon(a: &[f64], b: &[f64], out: &mut [f64; MR * NR]) {
    use std::arch::aarch64::{vdupq_n_f64, vfmaq_n_f64, vld1q_f64, vst1q_f64};

    /// The lanes of a NEON register of `f64`.
    const LANES: usize = 2;
    /// The registers that hold one row of the tile.
    const WIDE: usize = NR / LANES;

    let (a, _) = a.as_chunks::<MR>();
    let (b, _) = b.as_chunks::<NR>();
    // `tile[r][q]` holds columns 2q and 2q + 1 of row r.
    let mut tile = [[vdupq_n_f64(0.0); WIDE]; MR];
    for (a, b) in a.iter().zip(b) {
        let (pairs, _) = b.as_chunks::<LANES>();
        let mut b = [vdupq_n_f64(0.0); WIDE];
        for (register, pair) in b.iter_mut().zip(pairs) {
            // SAFETY: `pair` is a `[f64; 2]`, and the load reads two
            // `f64` from its start. A NEON load needs no alignment
            // beyond that of an `f64`.
            *register = unsafe { vld1q_f64(pair.as_ptr()) };
        }
        for (row, &a_r) in tile.iter_mut().zip(a) {
            for (sums, b_pair) in row.iter_mut().zip(b) {
                // sums + b_pair · a_r, fused, in both lanes.
                *sums = vfmaq_n_f64(*sums, b_pair, a_r);
            }
        }
    }
    let (pairs, _) = out.as_chunks_mut::<LANES>();
    for (pair, sums) in pairs.iter_mut().zip(tile.as_flattened()) {
        // SAFETY: `pair` is a `[f64; 2]` that nothing else borrows, and
        // the store writes two `f64` at its start.
        unsafe { vst1q_f64(pair.as_mut_ptr(), *sums) };
    }
}

/// The tile with AVX2 and FMA: eight registers of four running sums
/// each, two to a row of the tile. A step loads the eight values of B's
/// row into two registers, and for each of the four values of A copies
/// it into every lane of a register and does two fused multiply-adds.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
fn avx2_fma(a: &[f64], b: &[f64], out: &mut [f64; MR * NR]) {
    use std::arch::x86_64::{
        _mm256_fmadd_pd, _mm256_loadu_pd, _mm256_set1_pd, _mm256_setzero_pd, _mm256_storeu_pd,
    };

    /// The lanes of an AVX register of `f64`.
    const LANES: usize = 4;
    /// The registers that hold one row of the tile.
    const WIDE: usize = NR / LANES;

    let (a, _) = a.as_chunks::<MR>();
    let (b, _) = b.as_chunks::<NR>();
    // `tile[r][q]` holds columns 4q to 4q + 3 of row r.
    let mut tile = [[_mm256_setzero_pd(); WIDE]; MR];
    for (a, b) in a.iter().zip(b) {
        let (fours, _) = b.as_chunks::<LANES>();
        let mut b = [_mm256_setzero_pd(); WIDE];
        for (register, four) in b.iter_mut().zip(fours) {
            // SAFETY: `four` is a `[f64; 4]`, and the load reads four
            // `f64` from its start. `loadu` needs no alignment.
            *register = unsafe { _mm256_loadu_pd(four.as_ptr()) };
        }
        for (row, &a_r) in tile.iter_mut().zip(a) {
            // The value of A in all four lanes.
            let a_r = _mm256_set1_pd(a_r);
            for (sums, b_four) in row.iter_mut().zip(b) {
                // a_r · b_four + sums, fused, in all four lanes.
                *sums = _mm256_fmadd_pd(a_r, b_four, *sums);
            }
        }
    }
    let (fours, _) = out.as_chunks_mut::<LANES>();
    for (four, sums) in fours.iter_mut().zip(tile.as_flattened()) {
        // SAFETY: `four` is a `[f64; 4]` that nothing else borrows, and
        // the store writes four `f64` at its start. `storeu` needs no
        // alignment.
        unsafe { _mm256_storeu_pd(four.as_mut_ptr(), *sums) };
    }
}
