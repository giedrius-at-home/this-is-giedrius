//! Milestone 1: indices and the launch configuration.
//!
//! *Threads, blocks, grids and the hardware under them*: a launch is a grid
//! of blocks of threads; thread (x, y) of block (x, y) finds its element
//! from `blockIdx * blockDim + threadIdx`, x moving fastest; the grid is
//! ⌈n ÷ threads⌉ blocks, so the last block may have threads with nothing to
//! do, which the guard sends home. The limits are those of compute
//! capability 8.6 in the Programming Guide v13.2 (Table 30) and of
//! `devq.cu` on laptopone: 1 024 threads a block, a block at most 1 024 ×
//! 1 024 (× 64), a grid at most 2³¹ − 1 × 65 535 (× 65 535). This crate
//! launches in two dimensions; z is always 1.
//!
//! A warp is 32 threads of one block with consecutive linear indices,
//! x + y × blockDim.x (the Programming Guide's numbering): in a block of
//! 16 × 16 a warp is two rows of 16.

/// Threads in a warp.
pub const WARP: usize = 32;
/// Threads a block may have at most.
pub const MAX_THREADS: usize = 1024;
/// The largest block, x and y.
pub const MAX_BLOCK: Dim = Dim { x: 1024, y: 1024 };
/// The largest grid, x and y.
pub const MAX_GRID: Dim = Dim {
    x: 2_147_483_647,
    y: 65_535,
};

/// A pair of sizes or indices, x and y: CUDA's `dim3` without z.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Dim {
    pub x: usize,
    pub y: usize,
}

impl Dim {
    pub const fn new(x: usize, y: usize) -> Dim {
        Dim { x, y }
    }

    /// x × y.
    pub fn count(self) -> usize {
        self.x * self.y
    }
}

/// Why a launch is refused before it runs, in the order they are checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchError {
    /// A block with no threads (x or y is 0).
    EmptyBlock,
    /// A grid with no blocks (x or y is 0): what n = 0 gives. CUDA refuses
    /// it too, with `cudaErrorInvalidValue`.
    EmptyGrid,
    /// A block wider or taller than [`MAX_BLOCK`].
    BlockTooLarge { block: Dim },
    /// A block of more than [`MAX_THREADS`] threads, though each side is
    /// within its limit (32 × 64, say).
    TooManyThreads { threads: usize },
    /// A grid wider or taller than [`MAX_GRID`].
    GridTooLarge { grid: Dim },
}

/// The blocks of `threads` threads that cover n elements: ⌈n ÷ threads⌉.
/// Panics if `threads` is 0.
pub fn blocks_for(n: usize, threads: usize) -> usize {
    assert!(threads > 0, "a block of 0 threads covers nothing");
    n.div_ceil(threads)
}

/// The warp and the lane of thread `thread` in a block of size `block`:
/// the thread's linear index x + y × block.x, divided by 32 and its
/// remainder.
pub fn warp_lane(block: Dim, thread: Dim) -> (usize, usize) {
    let linear = thread.x + thread.y * block.x;
    (linear / WARP, linear % WARP)
}

/// A launch configuration that CUDA would accept: `<<<grid, block>>>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Launch {
    pub grid: Dim,
    pub block: Dim,
}

impl Launch {
    /// Checks the limits in the order of [`LaunchError`]'s variants and
    /// answers the first that fails.
    pub fn new(grid: Dim, block: Dim) -> Result<Launch, LaunchError> {
        if block.x == 0 || block.y == 0 {
            return Err(LaunchError::EmptyBlock);
        }
        if grid.x == 0 || grid.y == 0 {
            return Err(LaunchError::EmptyGrid);
        }
        if block.x > MAX_BLOCK.x || block.y > MAX_BLOCK.y {
            return Err(LaunchError::BlockTooLarge { block });
        }
        if block.count() > MAX_THREADS {
            return Err(LaunchError::TooManyThreads {
                threads: block.count(),
            });
        }
        if grid.x > MAX_GRID.x || grid.y > MAX_GRID.y {
            return Err(LaunchError::GridTooLarge { grid });
        }
        Ok(Launch { grid, block })
    }

    /// One dimension over n elements: ⌈n ÷ threads⌉ blocks of `threads`.
    /// n = 0 is [`LaunchError::EmptyGrid`]; `threads` = 0 is
    /// [`LaunchError::EmptyBlock`].
    pub fn linear(n: usize, threads: usize) -> Result<Launch, LaunchError> {
        if threads == 0 {
            return Err(LaunchError::EmptyBlock);
        }
        Launch::new(Dim::new(blocks_for(n, threads), 1), Dim::new(threads, 1))
    }

    /// Two dimensions over a `width` × `height` array, x along the width:
    /// ⌈width ÷ block.x⌉ × ⌈height ÷ block.y⌉ blocks of `block`.
    pub fn over(width: usize, height: usize, block: Dim) -> Result<Launch, LaunchError> {
        if block.x == 0 || block.y == 0 {
            return Err(LaunchError::EmptyBlock);
        }
        let grid = Dim::new(blocks_for(width, block.x), blocks_for(height, block.y));
        Launch::new(grid, block)
    }

    /// Threads in one block.
    pub fn threads_per_block(&self) -> usize {
        self.block.count()
    }

    /// Threads in the whole grid.
    pub fn threads(&self) -> usize {
        self.grid.count() * self.block.count()
    }

    /// Warps in one block: a block whose threads are not a multiple of 32
    /// still takes a whole warp for its last ones.
    pub fn warps_per_block(&self) -> usize {
        self.threads_per_block().div_ceil(WARP)
    }

    /// The global index of thread `thread` of block `block`:
    /// `blockIdx * blockDim + threadIdx`, in x and in y.
    pub fn global(&self, block: Dim, thread: Dim) -> Dim {
        Dim::new(
            block.x * self.block.x + thread.x,
            block.y * self.block.y + thread.y,
        )
    }

    /// The threads whose global index falls outside a `width` × `height`
    /// array: the ones the guard sends home.
    pub fn idle(&self, width: usize, height: usize) -> usize {
        let wide = self.grid.x * self.block.x;
        let tall = self.grid.y * self.block.y;
        wide * tall - width.min(wide) * height.min(tall)
    }
}
