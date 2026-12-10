//! What the lab's programs share: a CPU "launcher" that runs a kernel's body
//! once for every (block, thread), as a launch would; SAXPY as a kernel body,
//! with its guard; a histogram counted by two real threads; the tiled matrix
//! product with its reads counted; the 32-byte sector rule of coalescing;
//! occupancy on compute capability 8.6 by hand; and the matrices whose
//! product the GPU programs in `cuda/` are checked against.
//!
//! None of it says anything about speed: it checks a kernel's logic.

use std::sync::Barrier;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::thread;

/// `--name value` options, `--name` alone for a switch, and the rest in order.
pub struct Args {
    pub words: Vec<String>,
    flags: Vec<(String, Option<String>)>,
}

impl Args {
    pub fn read() -> Args {
        let mut words = Vec::new();
        let mut flags = Vec::new();
        let mut it = std::env::args().skip(1).peekable();
        while let Some(w) = it.next() {
            if let Some(name) = w.strip_prefix("--") {
                let value = match it.peek() {
                    Some(v) if !v.starts_with("--") => it.next(),
                    _ => None,
                };
                flags.push((name.to_owned(), value));
            } else {
                words.push(w);
            }
        }
        Args { words, flags }
    }

    pub fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|(n, _)| n == name)
    }

    /// The value of `--name`, parsed, or `default`.
    pub fn get<T: std::str::FromStr>(&self, name: &str, default: T) -> T {
        self.flags
            .iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, v)| v.as_deref())
            .map(|v| {
                v.parse()
                    .unwrap_or_else(|_| panic!("--{name}: not a value: {v}"))
            })
            .unwrap_or(default)
    }

    /// Word `i`, parsed, or `default`.
    pub fn word<T: std::str::FromStr>(&self, i: usize, default: T) -> T {
        self.words
            .get(i)
            .map(|w| {
                w.parse()
                    .unwrap_or_else(|_| panic!("argument {}: not a value: {w}", i + 1))
            })
            .unwrap_or(default)
    }
}

// ---- The launcher ---------------------------------------------------------

/// What a thread knows: blockIdx, threadIdx and blockDim, as (x, y).
#[derive(Clone, Copy, Debug)]
pub struct Idx {
    pub block: (usize, usize),
    pub thread: (usize, usize),
    pub dim: (usize, usize),
}

impl Idx {
    /// blockIdx.x * blockDim.x + threadIdx.x
    pub fn x(&self) -> usize {
        self.block.0 * self.dim.0 + self.thread.0
    }
    /// blockIdx.y * blockDim.y + threadIdx.y
    pub fn y(&self) -> usize {
        self.block.1 * self.dim.1 + self.thread.1
    }
}

/// What one thread did.
pub enum Done {
    /// It wrote its element.
    Wrote,
    /// The guard sent it home.
    Idle,
    /// It asked for an index past the end of an array: the launcher's bounds
    /// check caught it. A GPU has no such check.
    Outside(usize),
}

/// What a launch did, thread by thread.
#[derive(Debug, Default)]
pub struct Report {
    pub threads: usize,
    pub wrote: usize,
    pub idle: usize,
    pub outside: usize,
    /// The first thread that went outside, and the index it asked for.
    pub first_outside: Option<(Idx, usize)>,
}

/// Runs `body` once for every block of `grid` and every thread of `block`,
/// blocks in order and threads in order: one legal schedule of many. Refuses
/// what CUDA refuses: a grid with no blocks, a block with no threads or with
/// more than 1 024 (compute capability 8.6).
pub fn launch(
    grid: (usize, usize),
    block: (usize, usize),
    mut body: impl FnMut(Idx) -> Done,
) -> Result<Report, String> {
    let threads = block.0 * block.1;
    if grid.0 * grid.1 == 0 || threads == 0 || threads > 1024 {
        return Err(format!(
            "launch refused: invalid argument (grid {} x {}, block {} x {})",
            grid.0, grid.1, block.0, block.1
        ));
    }
    let mut r = Report::default();
    for by in 0..grid.1 {
        for bx in 0..grid.0 {
            for ty in 0..block.1 {
                for tx in 0..block.0 {
                    let i = Idx {
                        block: (bx, by),
                        thread: (tx, ty),
                        dim: block,
                    };
                    r.threads += 1;
                    match body(i) {
                        Done::Wrote => r.wrote += 1,
                        Done::Idle => r.idle += 1,
                        Done::Outside(k) => {
                            r.outside += 1;
                            r.first_outside.get_or_insert((i, k));
                        }
                    }
                }
            }
        }
    }
    Ok(r)
}

/// SAXPY's body: y[i] = a x[i] + y[i], with the guard `if (i < n)` or without.
/// `get` stands for the launcher's bounds check; on a GPU the write would go
/// to whatever lies past the end.
pub fn saxpy(i: Idx, n: usize, a: f32, x: &[f32], y: &mut [f32], guard: bool) -> Done {
    let k = i.x();
    if guard && k >= n {
        return Done::Idle;
    }
    match (x.get(k), y.get_mut(k)) {
        (Some(&xv), Some(yv)) => {
            *yv += a * xv;
            Done::Wrote
        }
        _ => Done::Outside(k),
    }
}

/// The inputs of SAXPY, as in the lesson "Writing and launching a kernel".
pub fn saxpy_inputs(n: usize) -> (Vec<f32>, Vec<f32>) {
    let x = (0..n).map(|i| (0.001 * i as f32).sin()).collect();
    let y = (0..n).map(|i| (0.003 * i as f32).cos()).collect();
    (x, y)
}

// ---- The histogram ----------------------------------------------------------

pub const BINS: usize = 64;

/// n bins drawn by a fixed generator, or all in bin 0.
pub fn bins(n: usize, one_bin: bool) -> Vec<usize> {
    let mut s = 12345u32;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            if one_bin {
                0
            } else {
                (s >> 16) as usize % BINS
            }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// `h[b] += 1` as a load and then a store: another thread's store can fall between.
    Plain,
    /// One atomic read-modify-write in the shared counts for every element.
    Atomic,
    /// Each block counts in its own array, then adds its counts once.
    Private,
}

/// Counts `data` into BINS bins with two "blocks", each a real OS thread
/// with half the data, started together. Returns the counts and the atomic
/// additions made to the shared counts.
pub fn histogram(data: &[usize], mode: Mode) -> (Vec<u32>, u64) {
    let h: Vec<AtomicU32> = (0..BINS).map(|_| AtomicU32::new(0)).collect();
    let adds = AtomicU64::new(0);
    let start = Barrier::new(2);
    let half = data.len().div_ceil(2).max(1);
    thread::scope(|sc| {
        for part in data.chunks(half) {
            let (h, adds, start) = (&h, &adds, &start);
            sc.spawn(move || {
                start.wait();
                let mut mine = [0u32; BINS]; // the block's shared memory
                for &b in part {
                    match mode {
                        Mode::Plain => {
                            let v = h[b].load(Relaxed);
                            h[b].store(v + 1, Relaxed);
                        }
                        Mode::Atomic => {
                            h[b].fetch_add(1, Relaxed);
                            adds.fetch_add(1, Relaxed);
                        }
                        Mode::Private => mine[b] += 1,
                    }
                }
                if mode == Mode::Private {
                    for (b, c) in mine.iter().enumerate() {
                        h[b].fetch_add(*c, Relaxed);
                        adds.fetch_add(1, Relaxed);
                    }
                }
            });
        }
    });
    (
        h.iter().map(|c| c.load(Relaxed)).collect(),
        adds.load(Relaxed),
    )
}

// ---- The tiled product ------------------------------------------------------

/// C = A B, one "thread" an element, counting the reads from global memory.
pub fn plain(n: usize, a: &[f32], b: &[f32], reads: &mut u64) -> Vec<f32> {
    let mut c = vec![0.0f32; n * n];
    for row in 0..n {
        for col in 0..n {
            let mut sum = 0.0f32;
            for k in 0..n {
                sum += a[row * n + k] * b[k * n + col];
                *reads += 2;
            }
            c[row * n + col] = sum;
        }
    }
    c
}

/// C = A B as `matmulTiled` does it: blocks of t x t threads, each phase
/// loading one tile of A and one of B into "shared memory", one read of
/// global memory per thread and tile.
pub fn tiled(n: usize, t: usize, a: &[f32], b: &[f32], reads: &mut u64) -> Vec<f32> {
    assert!(t > 0 && n % t == 0, "n must be a multiple of the tile");
    let mut c = vec![0.0f32; n * n];
    let (mut sa, mut sb) = (vec![0.0f32; t * t], vec![0.0f32; t * t]);
    for by in 0..n / t {
        for bx in 0..n / t {
            let mut acc = vec![0.0f32; t * t]; // each thread's register
            for p in 0..n / t {
                for ty in 0..t {
                    for tx in 0..t {
                        let (row, col) = (by * t + ty, bx * t + tx);
                        sa[ty * t + tx] = a[row * n + p * t + tx];
                        sb[ty * t + tx] = b[(p * t + ty) * n + col];
                        *reads += 2;
                    }
                }
                // __syncthreads(): the tiles are whole
                for ty in 0..t {
                    for tx in 0..t {
                        for k in 0..t {
                            acc[ty * t + tx] += sa[ty * t + k] * sb[k * t + tx];
                        }
                    }
                }
                // __syncthreads(): nobody still reads them
            }
            for ty in 0..t {
                for tx in 0..t {
                    c[(by * t + ty) * n + bx * t + tx] = acc[ty * t + tx];
                }
            }
        }
    }
    c
}

// ---- Coalescing ---------------------------------------------------------------

/// The distinct 32-byte sectors a warp's 32 byte addresses touch.
pub fn sectors(addrs: &[u64]) -> usize {
    let mut s: Vec<u64> = addrs.iter().map(|a| a / 32).collect();
    s.sort_unstable();
    s.dedup();
    s.len()
}

/// The byte addresses of 32 lanes reading `float`s: lane l reads word
/// `offset + l * stride`.
pub fn strided(stride: u64, offset: u64) -> Vec<u64> {
    (0..32).map(|l| 4 * (offset + l * stride)).collect()
}

/// Warp `w`'s addresses in the scatter of "Coalescing, occupancy and other
/// reasons a kernel is slow": lane i reads `in[(i * 2654435761) & (n - 1)]`.
pub fn scattered(w: u64, n: u64) -> Vec<u64> {
    (0..32)
        .map(|l| {
            let i = w * 32 + l;
            4 * ((i as u32).wrapping_mul(2_654_435_761) as u64 & (n - 1))
        })
        .collect()
}

// ---- Occupancy ----------------------------------------------------------------

/// The blocks each limit of an SM of compute capability 8.6 allows: 16
/// blocks, 48 warps, 65 536 registers handed out 256 at a time a warp (the
/// warps they allow rounded down to a multiple of 4), 100 KB of shared
/// memory with 1 KB reserved a block. As "Coalescing, occupancy and other
/// reasons a kernel is slow" works it out.
pub fn limits(threads: u32, regs: u32, smem: u32) -> [(u32, &'static str); 4] {
    let warps = threads.div_ceil(32);
    let per_warp = (regs * 32).div_ceil(256) * 256;
    let by_regs = if regs == 0 {
        u32::MAX
    } else {
        (65_536 / per_warp) / 4 * 4 / warps
    };
    let by_smem = if smem == 0 {
        u32::MAX
    } else {
        100 * 1024 / (smem + 1024)
    };
    [
        (16, "blocks"),
        (48 / warps, "warps"),
        (by_regs, "registers"),
        (by_smem, "shared memory"),
    ]
}

/// Resident blocks, resident warps and the limit that binds.
pub fn occupancy(threads: u32, regs: u32, smem: u32) -> (u32, u32, &'static str) {
    let all = limits(threads, regs, smem);
    let mut best = all[0];
    for l in &all[1..] {
        if l.0 < best.0 {
            best = *l;
        }
    }
    (best.0, best.0 * threads.div_ceil(32), best.1)
}

// ---- The reference product ------------------------------------------------------

/// A[i] = a(i) / 32 and B[i] = b(i) / 32, i the row-major index, both in
/// -32..=31. `cuda/common.h` and `torchlab.py` compute the same numbers.
pub fn a_num(i: u64) -> i32 {
    ((i.wrapping_mul(2_654_435_761) >> 13) & 63) as i32 - 32
}
pub fn b_num(i: u64) -> i32 {
    ((i.wrapping_mul(2_246_822_519).wrapping_add(374_761_393) >> 13) & 63) as i32 - 32
}

/// C = A B in units of 1/1024 (each product is a(i) b(j) / 1024), exactly.
/// Every element and every partial sum is a multiple of 1/1024 below n in
/// size, so for n up to 16 384 a float holds it exactly: any order of
/// addition gives the same bits, and a GPU's answer must match to the bit.
pub fn reference(n: usize) -> Vec<i32> {
    let a: Vec<i32> = (0..n * n).map(|i| a_num(i as u64)).collect();
    let b: Vec<i32> = (0..n * n).map(|i| b_num(i as u64)).collect();
    let mut c = vec![0i32; n * n];
    for i in 0..n {
        for k in 0..n {
            let aik = a[i * n + k];
            let (row, brow) = (&mut c[i * n..(i + 1) * n], &b[k * n..(k + 1) * n]);
            for (cj, bj) in row.iter_mut().zip(brow) {
                *cj += aik * bj;
            }
        }
    }
    c
}

/// The sums of each row and of each column of C, in units of 1/1024.
pub fn sums(n: usize, c: &[i32]) -> (Vec<i64>, Vec<i64>) {
    let mut rows = vec![0i64; n];
    let mut cols = vec![0i64; n];
    for i in 0..n {
        for j in 0..n {
            rows[i] += i64::from(c[i * n + j]);
            cols[j] += i64::from(c[i * n + j]);
        }
    }
    (rows, cols)
}

/// The elements the expected file names one by one: the corners and one inside.
pub fn spots(n: usize) -> [(usize, usize); 5] {
    [
        (0, 0),
        (0, n - 1),
        (n - 1, 0),
        (n - 1, n - 1),
        (n / 2, n / 3),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launcher_runs_saxpy_as_a_loop_would() {
        for (n, b) in [
            (1usize, 256usize),
            (255, 256),
            (257, 256),
            (1000, 128),
            (1000, 1000),
        ] {
            let (x, mut y) = saxpy_inputs(n);
            let want: Vec<f32> = x.iter().zip(&y).map(|(a, b)| 1.1 * a + b).collect();
            let r = launch((n.div_ceil(b), 1), (b, 1), |i| {
                saxpy(i, n, 1.1, &x, &mut y, true)
            })
            .unwrap();
            assert_eq!(y, want);
            assert_eq!(r.wrote, n);
            assert_eq!(r.idle, n.div_ceil(b) * b - n);
            assert_eq!(r.outside, 0);
        }
        // Without the guard, 1 000 in 4 blocks of 256: 24 writes past the end.
        let (x, mut y) = saxpy_inputs(1000);
        let r = launch((4, 1), (256, 1), |i| saxpy(i, 1000, 1.1, &x, &mut y, false)).unwrap();
        assert_eq!((r.wrote, r.outside), (1000, 24));
        let (i, k) = r.first_outside.unwrap();
        assert_eq!((i.block.0, i.thread.0, k), (3, 232, 1000));
        // What CUDA refuses.
        assert!(launch((0, 1), (256, 1), |_| Done::Idle).is_err());
        assert!(launch((1, 1), (2048, 1), |_| Done::Idle).is_err());
    }

    #[test]
    fn the_repairs_count_every_element() {
        for one in [false, true] {
            let data = bins(1 << 16, one);
            let mut truth = vec![0u32; BINS];
            for &b in &data {
                truth[b] += 1;
            }
            assert_eq!(histogram(&data, Mode::Atomic), (truth.clone(), 1 << 16));
            assert_eq!(histogram(&data, Mode::Private), (truth, 2 * BINS as u64));
        }
    }

    #[test]
    fn tiles_read_less_and_agree() {
        for (n, t) in [(8usize, 4usize), (64, 16), (96, 32)] {
            let a: Vec<f32> = (0..n * n).map(|i| (i % 7) as f32 - 3.0).collect();
            let b: Vec<f32> = (0..n * n).map(|i| (i % 5) as f32 - 2.0).collect();
            let (mut rp, mut rt) = (0, 0);
            assert_eq!(plain(n, &a, &b, &mut rp), tiled(n, t, &a, &b, &mut rt));
            assert_eq!(rp, 2 * (n as u64).pow(3));
            assert_eq!(rt, rp / t as u64);
        }
    }

    #[test]
    fn sectors_follow_the_rule() {
        let got: Vec<usize> = [1, 2, 3, 4, 8, 16, 32]
            .iter()
            .map(|&s| sectors(&strided(s, 0)))
            .collect();
        assert_eq!(got, [4, 8, 12, 16, 32, 32, 32]);
        assert_eq!(sectors(&strided(1, 1)), 5);
        assert_eq!(sectors(&strided(1, 8)), 4);
        assert!((0..1024).all(|w| sectors(&scattered(w, 1 << 22)) == 32));
    }

    #[test]
    fn occupancy_is_the_lessons() {
        // The lines of slowcpu.rs in "Coalescing, occupancy and other reasons
        // a kernel is slow", and the question of that lesson.
        for (t, r, s, blocks, why) in [
            (32, 10, 0, 16, "blocks"),
            (128, 10, 0, 12, "warps"),
            (1024, 10, 0, 1, "warps"),
            (256, 12, 24 * 1024, 4, "shared memory"),
            (256, 12, 96 * 1024, 1, "shared memory"),
            (256, 40, 0, 6, "warps"),
            (256, 48, 0, 5, "registers"),
            (256, 64, 0, 4, "registers"),
            (128, 56, 0, 9, "registers"),
            (96, 48, 0, 13, "registers"),
        ] {
            let (b, _, w) = occupancy(t, r, s);
            assert_eq!((b, w), (blocks, why), "{t} {r} {s}");
        }
    }

    #[test]
    fn the_product_at_1024_is_the_size_the_lab_says() {
        // The autocast question: C at n = 1 024 runs from -7 816 to 8 923
        // in units of 1/1024 (-7.63 to 8.71), and 370 428 of its 1 048 576
        // elements are 2 or more in size (2 048 units), where float16's 11
        // significant bits no longer reach down to 1/1024.
        let c = reference(1024);
        assert_eq!(c.iter().min(), Some(&-7816));
        assert_eq!(c.iter().max(), Some(&8923));
        assert_eq!(c.iter().filter(|v| v.abs() >= 2048).count(), 370_428);
    }

    #[test]
    fn the_reference_is_exact() {
        let n = 48;
        let c = reference(n);
        for (i, j) in spots(n) {
            let mut want = 0f64;
            for k in 0..n {
                want += f64::from(a_num((i * n + k) as u64)) / 32.0
                    * (f64::from(b_num((k * n + j) as u64)) / 32.0);
            }
            assert_eq!(f64::from(c[i * n + j]) / 1024.0, want);
        }
        assert!((0..4096).all(|i| (-32..32).contains(&a_num(i)) && (-32..32).contains(&b_num(i))));
        let (rows, cols) = sums(n, &c);
        assert_eq!(rows.iter().sum::<i64>(), cols.iter().sum::<i64>());
        // A's rows differ, so a product that mixed up rows would be caught.
        assert_ne!(
            (0..n).map(|k| a_num(k as u64)).collect::<Vec<_>>(),
            (0..n).map(|k| a_num((n + k) as u64)).collect::<Vec<_>>()
        );
    }
}
