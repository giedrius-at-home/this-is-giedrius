//! `tiles N T`
//!
//! The n x n product one thread an element, and tiled with T x T tiles as
//! `matmulTiled` does it, each counting its reads of global memory, on small
//! integers so that the two results must agree bit for bit.

use gpus_lab::{Args, plain, tiled};

fn main() {
    let args = Args::read();
    let n: usize = args.word(0, 256);
    let t: usize = args.word(1, 16);
    let a: Vec<f32> = (0..n * n).map(|i| (i % 7) as f32 - 3.0).collect();
    let b: Vec<f32> = (0..n * n).map(|i| (i % 5) as f32 - 2.0).collect();
    let (mut rp, mut rt) = (0u64, 0u64);
    let cp = plain(n, &a, &b, &mut rp);
    let ct = tiled(n, t, &a, &b, &mut rt);
    println!(
        "n = {n}, tile {t} x {t}, a block's shared memory {} bytes",
        2 * t * t * 4
    );
    println!(
        "  reads of global memory: plain {rp}, tiled {rt}, {} times fewer",
        rp / rt
    );
    println!(
        "  reads an element of C: plain {}, tiled {}",
        rp / (n * n) as u64,
        rt / (n * n) as u64
    );
    println!("  the two products equal: {}", cp == ct);
}
