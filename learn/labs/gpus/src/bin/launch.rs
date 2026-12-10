//! `launch [--n N] [--block B] [--no-guard]`
//!
//! SAXPY's body run by the CPU launcher for every (block, thread) of a grid
//! of ceil(n / B) blocks, then compared with a plain loop. Without `--n` it
//! runs the awkward sizes of "Writing and launching a kernel". With
//! `--no-guard` the body has no `if (i < n)`, and the launcher's bounds check
//! reports the threads that asked for an index past the end.

use gpus_lab::{Args, launch, saxpy, saxpy_inputs};

fn run(n: usize, block: usize, guard: bool) {
    let (x, mut y) = saxpy_inputs(n);
    let want: Vec<f32> = x.iter().zip(&y).map(|(a, b)| 1.1 * a + b).collect();
    let blocks = n.div_ceil(block);
    let report = match launch((blocks, 1), (block, 1), |i| {
        saxpy(i, n, 1.1, &x, &mut y, guard)
    }) {
        Ok(r) => r,
        Err(e) => {
            println!("n = {n}: {blocks} blocks of {block}: {e}");
            return;
        }
    };
    let same = y.iter().zip(&want).filter(|(a, b)| a == b).count();
    println!(
        "n = {n}: {blocks} blocks of {block} = {} threads; {} wrote, {} idle, {} outside; {same} of {n} equal to the loop",
        report.threads, report.wrote, report.idle, report.outside
    );
    let last = n - (blocks - 1) * block;
    if guard {
        println!(
            "  the last block: threads 0 to {} write, {} sent home by the guard",
            last - 1,
            block - last
        );
    }
    if let Some((i, k)) = report.first_outside {
        println!(
            "  bounds check: block {} thread {} asked for index {k} of an array of {n}; {} threads did; a GPU would have written there",
            i.block.0, i.thread.0, report.outside
        );
    }
}

fn main() {
    let args = Args::read();
    let block = args.get("block", 256usize);
    let guard = !args.has("no-guard");
    if args.has("n") {
        run(args.get("n", 1000usize), block, guard);
    } else {
        for n in [0usize, 1, 255, 256, 257, 1000, 1_000_003] {
            run(n, block, guard);
        }
    }
}
