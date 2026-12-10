//! Milestones 2 and 3: the matrix product C = A·B of two n × n matrices,
//! row-major (element (r, c) is word r·n + c).
//!
//! The naive kernel is the one of *Writing and launching a kernel*: one
//! thread an element of C, x along the column (`col = blockIdx.x *
//! blockDim.x + threadIdx.x`), y along the row, and a guard on both. It
//! sums A[row][k] · B[k][col] for k = 0, 1, …, n − 1 into an `f32` that
//! starts at 0.0, reading A's element and then B's for each k: 2n global
//! loads for each element of C.
//!
//! The tiled kernel is the `matmulTiled` of *GPU memory: global, shared,
//! registers*, launched in blocks of T × T threads, one tile of C each. It
//! walks ⌈n ÷ T⌉ phases; in phase p thread (tx, ty) of the block that owns
//! rows by·T.. and columns bx·T.. stores A[row][p·T + tx] at shared word
//! ty·T + tx and B[p·T + ty][col] at word T² + ty·T + tx (0.0 for an index
//! at or past n, without a load), waits at a barrier, adds the T products
//! sA[ty][k] · sB[k][tx] for k = 0..T in order, and waits again before the
//! next phase overwrites the tiles. Every thread takes part in every phase,
//! also one whose row or column is past n (it loads for the others and
//! stores nothing). So each element of C is the same sum in the same order
//! as the naive kernel's (the padding adds products that are zero), equal
//! to the bit, and A and B are each read n² × ⌈n ÷ T⌉ times instead of n³.

use crate::exec::{Buf, Device, Kernel, KernelError, Stats, Thread, ThreadFuture};
use crate::launch::{Dim, Launch};

/// The naive product, launched over any two-dimensional grid that covers
/// n × n.
#[derive(Clone, Copy, Debug)]
pub struct MatmulNaive {
    pub n: usize,
    pub a: Buf,
    pub b: Buf,
    pub c: Buf,
}

impl Kernel for MatmulNaive {
    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            let g = t.global();
            let (row, col, n) = (g.y, g.x, self.n);
            if row < n && col < n {
                let mut sum = 0.0_f32;
                for k in 0..n {
                    let a = t.load(self.a, row * n + k)?;
                    let b = t.load(self.b, k * n + col)?;
                    sum += a * b;
                }
                t.store(self.c, row * n + col, sum)?;
            }
            Ok(())
        })
    }
}

/// A barrier the tiled kernel leaves out, to show what the executor finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skip {
    /// The barrier after the tiles are stored.
    First,
    /// The barrier after the products, before the next phase stores.
    Second,
}

/// The tiled product with tiles of `tile` × `tile`, both barriers unless
/// `skip` names one. Its shared memory is 2 × tile² words.
#[derive(Clone, Copy, Debug)]
pub struct MatmulTiled {
    pub n: usize,
    pub tile: usize,
    pub a: Buf,
    pub b: Buf,
    pub c: Buf,
    pub skip: Option<Skip>,
}

impl Kernel for MatmulTiled {
    fn shared_words(&self) -> usize {
        2 * self.tile * self.tile
    }

    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            let (n, tile) = (self.n, self.tile);
            let (tx, ty) = (t.thread_idx().x, t.thread_idx().y);
            let row = t.block_idx().y * tile + ty;
            let col = t.block_idx().x * tile + tx;
            let b_tile = tile * tile;
            let mut sum = 0.0_f32;
            for p in 0..n.div_ceil(tile) {
                let ka = p * tile + tx;
                let a = if row < n && ka < n {
                    t.load(self.a, row * n + ka)?
                } else {
                    0.0
                };
                t.shared_store(ty * tile + tx, a)?;
                let kb = p * tile + ty;
                let b = if kb < n && col < n {
                    t.load(self.b, kb * n + col)?
                } else {
                    0.0
                };
                t.shared_store(b_tile + ty * tile + tx, b)?;
                if self.skip != Some(Skip::First) {
                    t.sync().await;
                }
                for k in 0..tile {
                    sum += t.shared_load(ty * tile + k)? * t.shared_load(b_tile + k * tile + tx)?;
                }
                if self.skip != Some(Skip::Second) {
                    t.sync().await;
                }
            }
            if row < n && col < n {
                t.store(self.c, row * n + col, sum)?;
            }
            Ok(())
        })
    }
}

/// The naive product in blocks of 16 × 16, ⌈n ÷ 16⌉ × ⌈n ÷ 16⌉ of them.
pub fn matmul_naive(
    dev: &mut Device,
    n: usize,
    a: Buf,
    b: Buf,
    c: Buf,
) -> Result<Stats, KernelError> {
    let launch = Launch::over(n, n, Dim::new(16, 16))?;
    dev.launch(&MatmulNaive { n, a, b, c }, launch)
}

/// The tiled product with both barriers, in blocks of `tile` × `tile`,
/// ⌈n ÷ tile⌉ × ⌈n ÷ tile⌉ of them.
pub fn matmul_tiled(
    dev: &mut Device,
    n: usize,
    tile: usize,
    a: Buf,
    b: Buf,
    c: Buf,
) -> Result<Stats, KernelError> {
    let launch = Launch::over(n, n, Dim::new(tile, tile))?;
    dev.launch(
        &MatmulTiled {
            n,
            tile,
            a,
            b,
            c,
            skip: None,
        },
        launch,
    )
}
