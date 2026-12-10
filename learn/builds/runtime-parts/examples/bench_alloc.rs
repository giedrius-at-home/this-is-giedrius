//! How fast are your allocators, beside the system's? Run it with
//!
//! ```text
//! cargo run --release --example bench_alloc
//! cargo run --release --example bench_alloc -- 2000000 16384
//! ```
//!
//! The two numbers are the steps of one measurement and the number of
//! places a block can be held in (so about half that many blocks are
//! alive at any moment). Without `--release` the figures mean nothing.
//!
//! The workload is a table of places. Each step picks a place at random:
//! if it holds a block, the block is given back; if it is empty, a block
//! of a random size is allocated and its first and last byte are written.
//! Sizes are mostly small: 15 in 16 are from 8 to 256 bytes, the rest up
//! to 4096.
//!
//! It needs milestones 1 and 3.

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::time::Instant;

use runtime_parts::alloc::{Bump, LockedHeap};

/// Each measurement is repeated and the best one kept: the others were
/// disturbed by something else on the machine.
const REPEATS: usize = 3;

/// Numbers that look random and are the same on every run (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 33) % n as u64) as usize
    }

    /// The size of the next block.
    fn size(&mut self) -> usize {
        if self.below(16) == 0 {
            257 + self.below(3840)
        } else {
            8 + self.below(249)
        }
    }
}

/// Run the workload on `allocator` and answer the seconds it took.
fn churn<A: GlobalAlloc>(allocator: &A, steps: usize, places: usize) -> f64 {
    let mut rng = Rng(0x5eed);
    let mut held: Vec<Option<(*mut u8, Layout)>> = vec![None; places];
    let start = Instant::now();
    for _ in 0..steps {
        let place = rng.below(places);
        match held[place].take() {
            // SAFETY: the block came from `alloc` on this allocator with
            // this layout, and `take` has removed it from the table.
            Some((block, layout)) => unsafe { allocator.dealloc(block, layout) },
            None => {
                let layout = Layout::from_size_align(rng.size(), 8).expect("a small layout");
                // SAFETY: the layout's size is not zero.
                let block = unsafe { allocator.alloc(layout) };
                assert!(!block.is_null(), "the allocator ran out of memory");
                // SAFETY: a fresh block of `layout.size()` bytes.
                unsafe {
                    block.write(place as u8);
                    block.add(layout.size() - 1).write(place as u8);
                }
                held[place] = Some((block, layout));
            }
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    for (block, layout) in held.into_iter().flatten() {
        // SAFETY: as above; every block left in the table is live.
        unsafe { allocator.dealloc(block, layout) };
    }
    seconds
}

/// Allocate `steps` blocks of the same sizes from an arena, resetting it
/// each time it is full, and answer the seconds it took.
fn bump(steps: usize) -> f64 {
    let mut buffer = vec![0_u8; 1 << 20];
    let mut arena = Bump::new(&mut buffer);
    let mut rng = Rng(0x5eed);
    let start = Instant::now();
    for _ in 0..steps {
        let layout = Layout::from_size_align(rng.size(), 8).expect("a small layout");
        let block = match arena.alloc_layout(layout) {
            Some(block) => block,
            None => {
                arena.reset();
                arena.alloc_layout(layout).expect("an empty arena has room")
            }
        };
        // SAFETY: a fresh block of `layout.size()` bytes.
        unsafe { block.as_ptr().write(1) };
        black_box(block);
    }
    start.elapsed().as_secs_f64()
}

/// The best of a few runs, in millions of steps a second.
fn best(steps: usize, mut run: impl FnMut() -> f64) -> f64 {
    (0..REPEATS)
        .map(|_| steps as f64 / run() / 1e6)
        .fold(0.0, f64::max)
}

fn main() {
    let mut args = std::env::args().skip(1).map(|arg| {
        arg.parse::<usize>()
            .expect("the arguments are two numbers: steps and places")
    });
    let steps = args.next().unwrap_or(2_000_000);
    let places = args.next().unwrap_or(256);
    println!("{steps} steps over {places} places, the best of {REPEATS} runs each");

    let system = best(steps, || churn(&System, steps, places));
    println!("the system's allocator: {system:8.1} million allocations and frees a second");

    // About half the places hold a block at any moment, of 300 bytes on
    // average: this leaves several times that for fragmentation.
    let heap = LockedHeap::new((places * 1024).max(1 << 20));
    let yours = best(steps, || churn(&heap, steps, places));
    println!("your free list:         {yours:8.1} million allocations and frees a second");
    assert_eq!(
        (heap.used_bytes(), heap.free_blocks()),
        (0, 1),
        "the heap is whole again"
    );

    let arena = best(steps, || bump(steps));
    println!("your arena:             {arena:8.1} million allocations a second, freed by reset");
}
