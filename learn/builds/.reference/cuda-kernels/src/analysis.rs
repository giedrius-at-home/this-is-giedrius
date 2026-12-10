//! Milestone 6: the analysis, the two key numbers of a profile worked out
//! from the rules, and the reads tiling saves.
//!
//! **Sectors.** *Coalescing, occupancy and other reasons a kernel is slow*:
//! "Global memory is accessed via 32-byte memory transactions"
//! (Programming Guide v13.2, 2.2.4.1). A warp-wide access costs one 32-byte
//! **sector** for every different aligned 32 bytes its lanes' addresses
//! fall in. Here the addresses come from the executor's traces of your own
//! kernels, so the counts are those of the code you wrote.
//!
//! **Occupancy.** The same lesson's formula, for an SM with the limits of
//! [`Sm`]: with w = ⌈threads ÷ 32⌉ warps a block,
//!
//! ```text
//! by blocks     max_blocks
//! by warps      ⌊max_warps ÷ w⌋
//! by registers  ⌊⌊registers ÷ (⌈32 × regs ÷ unit⌉ × unit)⌋ rounded down to a multiple of 4 ÷ w⌋
//! by shared     ⌊shared ÷ (shared a block + reserved)⌋, no limit if the kernel has none
//! ```
//!
//! and the resident blocks are the least of the four; the limit that
//! gives it binds (the first in this order when two give the same). The
//! rounding to 4 is the one the lesson found that reproduces the guide's
//! examples and every answer of `cudaOccupancyMaxActiveBlocksPerMultiprocessor`
//! on laptopone. A block that cannot fit at all (more shared memory than
//! [`Sm::max_shared_block`], or registers for fewer warps than it has)
//! gives 0 blocks, bound by that limit; CUDA refuses to launch it.
//!
//! **Reads.** *GPU memory: global, shared, registers*: the naive product
//! reads 2n for each element of C, 2n³ in all; the tiled one 2n² × ⌈n ÷ T⌉,
//! which is 2n³ ÷ T when T divides n.

use std::collections::BTreeSet;

use crate::exec::{Access, Buf, WarpAccess};

/// The bytes of a sector.
pub const SECTOR: u64 = 32;

/// The different sectors that `addresses` (byte addresses) fall in.
pub fn sectors(addresses: &[u64]) -> usize {
    addresses
        .iter()
        .map(|a| a / SECTOR)
        .collect::<BTreeSet<_>>()
        .len()
}

/// The warp-wide accesses of one buffer and kind, and the sectors they
/// cost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Requests {
    /// Warp-wide accesses.
    pub requests: u64,
    /// Their sectors, summed.
    pub sectors: u64,
}

impl Requests {
    /// Sectors per request; 0.0 when there are none.
    pub fn per_request(&self) -> f64 {
        if self.requests == 0 {
            0.0
        } else {
            self.sectors as f64 / self.requests as f64
        }
    }
}

/// The requests of `trace` to `buf` of kind `access`, with their sectors.
pub fn requests(trace: &[WarpAccess], buf: Buf, access: Access) -> Requests {
    let mut r = Requests::default();
    for w in trace.iter().filter(|w| w.buf == buf && w.access == access) {
        let addresses: Vec<u64> = w.lanes.iter().map(|&(_, a)| a).collect();
        r.requests += 1;
        r.sectors += sectors(&addresses) as u64;
    }
    r
}

/// The limits of one SM that decide occupancy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sm {
    /// Resident blocks.
    pub max_blocks: u32,
    /// Resident warps.
    pub max_warps: u32,
    /// 32-bit registers.
    pub registers: u32,
    /// A warp's registers are allocated in multiples of this.
    pub register_unit: u32,
    /// Shared memory, in bytes.
    pub shared: u32,
    /// Shared memory one block may have, in bytes.
    pub max_shared_block: u32,
    /// Shared memory CUDA reserves for each block, in bytes.
    pub reserved: u32,
}

impl Sm {
    /// Compute capability 8.6, laptopone's: the Programming Guide v13.2's
    /// Tables 30 and 31, with shared memory at its largest carveout and
    /// the 1 KB CUDA reserves a block.
    pub const CC_8_6: Sm = Sm {
        max_blocks: 16,
        max_warps: 48,
        registers: 65_536,
        register_unit: 256,
        shared: 100 * 1024,
        max_shared_block: 99 * 1024,
        reserved: 1024,
    };
}

/// What limits the resident blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Blocks,
    Warps,
    Registers,
    Shared,
}

/// The resident blocks and warps of one SM, and the limit that binds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Occupancy {
    pub blocks: u32,
    pub warps: u32,
    pub bound: Limit,
}

impl Occupancy {
    /// Resident warps over the SM's most.
    pub fn ratio(&self, sm: &Sm) -> f64 {
        f64::from(self.warps) / f64::from(sm.max_warps)
    }
}

/// The occupancy of a kernel with blocks of `threads` threads,
/// `registers` registers a thread and `shared` bytes of shared memory a
/// block, by the module's formula. Panics if `threads` is 0.
pub fn occupancy(sm: &Sm, threads: u32, registers: u32, shared: u32) -> Occupancy {
    assert!(threads > 0, "a block of no threads");
    let warps = threads.div_ceil(32);
    let per_warp = (32 * registers).div_ceil(sm.register_unit) * sm.register_unit;
    let by_registers = sm
        .registers
        .checked_div(per_warp)
        .map_or(u32::MAX, |per_sm| per_sm / 4 * 4 / warps);
    let by_shared = if shared > sm.max_shared_block {
        0
    } else if shared == 0 {
        u32::MAX
    } else {
        sm.shared / (shared + sm.reserved)
    };
    let mut best = (sm.max_blocks, Limit::Blocks);
    for (blocks, limit) in [
        (sm.max_warps / warps, Limit::Warps),
        (by_registers, Limit::Registers),
        (by_shared, Limit::Shared),
    ] {
        if blocks < best.0 {
            best = (blocks, limit);
        }
    }
    Occupancy {
        blocks: best.0,
        warps: best.0 * warps,
        bound: best.1,
    }
}

/// Global reads of the naive product of two n × n matrices: 2n³.
pub fn naive_reads(n: u64) -> u64 {
    2 * n * n * n
}

/// Global reads of the tiled product with tiles of t: 2n² × ⌈n ÷ t⌉.
pub fn tiled_reads(n: u64, t: u64) -> u64 {
    2 * n * n * n.div_ceil(t)
}

/// The least time, in ms, that moving `bytes` takes at `gb_per_s` (10⁹
/// bytes a second): the bound of *The roofline: compute bound or memory
/// bound*.
pub fn bound_ms(bytes: f64, gb_per_s: f64) -> f64 {
    bytes / (gb_per_s * 1e9) * 1e3
}
