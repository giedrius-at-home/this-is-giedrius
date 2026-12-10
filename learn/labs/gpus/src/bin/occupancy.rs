//! `occupancy THREADS REGISTERS [SHARED_BYTES]`
//!
//! The blocks an SM of compute capability 8.6 holds for a kernel of THREADS
//! a block, REGISTERS a thread and SHARED_BYTES of shared memory a block: what
//! each limit allows, which binds, and the occupancy.

use gpus_lab::{Args, limits, occupancy};

fn main() {
    let args = Args::read();
    let threads: u32 = args.word(0, 256);
    let regs: u32 = args.word(1, 32);
    let smem: u32 = args.word(2, 0);
    let warps = threads.div_ceil(32);
    println!(
        "{threads} threads ({warps} warps) a block, {regs} registers a thread, {smem} bytes of shared memory a block"
    );
    for (blocks, why) in limits(threads, regs, smem) {
        if blocks == u32::MAX {
            println!("  {why:14} no limit");
        } else {
            println!("  {why:14} {blocks:>2} blocks");
        }
    }
    let (b, w, why) = occupancy(threads, regs, smem);
    println!(
        "  resident: {b} blocks, {w} of 48 warps, occupancy {:.1}%, bound by {why}",
        100.0 * f64::from(w) / 48.0
    );
}
