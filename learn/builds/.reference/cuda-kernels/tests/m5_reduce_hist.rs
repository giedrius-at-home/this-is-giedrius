//! Milestone 5: the sum by a tree; the histogram's race and its two
//! repairs; races in global memory. `cargo test --test m5_reduce_hist`

mod common;

use common::{ints, values, within};
use cuda_kernels::rng::Rng;
use cuda_kernels::{
    BlockSum, Buf, Device, Dim, HistMode, Kernel, KernelError, Launch, LaunchError, RaceKind,
    Space, Stats, Thread, ThreadFuture, histogram, sum,
};

fn d(x: usize, y: usize) -> Dim {
    Dim::new(x, y)
}

fn tree_sum(input: Vec<f32>, threads: usize) -> Result<f32, KernelError> {
    within("a sum", move || {
        let mut dev = Device::new();
        let buf = dev.upload(&input);
        sum(&mut dev, buf, input.len(), threads)
    })
}

#[test]
fn a_sum_of_whole_numbers_is_exact_at_any_size() {
    for n in [1, 2, 255, 256, 257, 1000, 4097, 100_003] {
        for threads in [256, 64, 2] {
            let input = ints(n as u64, n, 1000);
            let truth: i64 = input.iter().map(|&v| v as i64).sum();
            let got = tree_sum(input, threads).expect("the sum runs");
            assert_eq!(got, truth as f32, "n = {n}, {threads} threads a block");
        }
    }
}

#[test]
#[should_panic(expected = "a tree needs a power of two")]
fn one_thread_a_block_is_refused_not_looped() {
    let _ = tree_sum(vec![1.0; 10], 1);
}

#[test]
#[should_panic(expected = "a tree needs a power of two")]
fn a_block_that_is_not_a_power_of_two_is_refused() {
    let _ = tree_sum(vec![1.0; 10], 96);
}

#[test]
fn a_sum_of_nothing_is_refused() {
    let mut dev = Device::new();
    let buf = dev.alloc(0);
    assert_eq!(
        sum(&mut dev, buf, 0, 256),
        Err(KernelError::Launch(LaunchError::EmptyGrid))
    );
}

/// The bits of the reference's tree sum of 1 000 values from seed 40 in
/// blocks of 256, the order the module states: what the plain sum from
/// left to right gives differs in its last bits.
const TREE_BITS: u32 = 1_101_445_304;

#[test]
fn the_sum_adds_in_the_trees_order() {
    let input = values(40, 1000);
    let mut left_to_right = 0.0_f32;
    for v in &input {
        left_to_right += v;
    }
    assert_ne!(
        left_to_right.to_bits(),
        TREE_BITS,
        "the test tells the two orders apart"
    );
    let got = tree_sum(input, 256).expect("the sum runs");
    assert_eq!(got.to_bits(), TREE_BITS, "got {got}");
    // Four values a float cannot add in just any order: 2²⁵ + 1 rounds
    // to 2²⁵. Halving the stride from 2 adds word 0 to word 2 and word 1
    // to word 3, then the two: 2²⁵ and −2²⁵, which make 0. Pairs of
    // neighbours (0 + 1, then 2 + 3) or a plain loop make 2.
    let big = 33_554_432.0;
    assert_eq!(tree_sum(vec![big, -big, 1.0, 1.0], 4), Ok(0.0));
    assert_eq!(tree_sum(vec![big, -big, 1.0, 1.0, 5.0], 4), Ok(5.0));
}

#[test]
fn a_block_sums_in_log2_levels_with_a_barrier_each() {
    let stats = within("one level of BlockSum", || {
        let mut dev = Device::new();
        let input = dev.upload(&ints(41, 1000, 50));
        let partial = dev.alloc(4);
        let kernel = BlockSum {
            n: 1000,
            threads: 256,
            input,
            partial,
        };
        assert_eq!(kernel.shared_words(), 256);
        dev.launch(&kernel, Launch::linear(1000, 256).expect("a launch"))
    })
    .expect("BlockSum runs");
    // Four blocks; each stores 256 values and then 128 + 64 + … + 1 = 255
    // sums, each sum two loads; a barrier after the stores and one after
    // each of the 8 levels; thread 0 stores the block's sum.
    assert_eq!(stats.blocks, 4);
    assert_eq!(stats.shared.stores, 4 * (256 + 255));
    assert_eq!(stats.shared.loads, 4 * (2 * 255 + 1));
    assert_eq!(stats.barriers, 4 * 9);
    assert_eq!(
        stats.counts(Buf(0)).loads,
        1000,
        "nothing past the end is loaded"
    );
    assert_eq!(stats.counts(Buf(1)).stores, 4);
}

/// `n` bin numbers below `bins`: spread evenly, or three in four in bin 0
/// (the lesson's skewed data).
fn bins(n: usize, bins: usize, skewed: bool) -> Vec<u32> {
    let mut rng = Rng::new(42);
    (0..n)
        .map(|_| {
            if skewed && rng.below(4) != 0 {
                0
            } else {
                rng.below(bins as u64) as u32
            }
        })
        .collect()
}

fn truth(data: &[u32], bins: usize) -> Vec<u32> {
    let mut counts = vec![0; bins];
    for &b in data {
        counts[b as usize] += 1;
    }
    counts
}

fn count(
    data: Vec<u32>,
    nbins: usize,
    mode: HistMode,
    blocks: usize,
    threads: usize,
) -> Result<(Vec<u32>, Stats), KernelError> {
    within("a histogram", move || {
        let mut dev = Device::new();
        let buf = dev.upload_u32(&data);
        histogram(&mut dev, buf, data.len(), nbins, mode, blocks, threads)
    })
}

#[test]
fn the_plain_histogram_is_a_race_in_global_memory() {
    for (blocks, threads) in [(4, 64), (1, 64), (16, 1)] {
        let result = count(bins(4096, 16, false), 16, HistMode::Plain, blocks, threads);
        assert!(
            matches!(
                result,
                Err(KernelError::Race {
                    space: Space::Global,
                    buf: Some(Buf(1)),
                    ..
                })
            ),
            "{blocks} blocks of {threads}: {result:?}"
        );
    }
}

#[test]
fn the_plain_histogram_is_right_when_no_two_threads_share_a_bin() {
    // One thread alone; and 64 threads where thread t only ever sees bin t
    // (element i is in bin i mod 64, and the grid strides by 64).
    let data = bins(500, 16, false);
    let (counts, _) = count(data.clone(), 16, HistMode::Plain, 1, 1).expect("one thread");
    assert_eq!(counts, truth(&data, 16));
    let own: Vec<u32> = (0..4096).map(|i| i % 64).collect();
    let (counts, stats) = count(own, 64, HistMode::Plain, 1, 64).expect("a bin a thread");
    assert_eq!(counts, vec![64; 64]);
    assert_eq!(stats.counts(Buf(1)).loads, 4096);
    assert_eq!(stats.counts(Buf(1)).stores, 4096);
}

#[test]
fn the_atomic_histogram_is_right_with_one_atomic_an_element() {
    for skewed in [false, true] {
        let data = bins(1 << 14, 64, skewed);
        let (counts, stats) =
            count(data.clone(), 64, HistMode::Atomic, 8, 128).expect("atomics never race");
        assert_eq!(counts, truth(&data, 64), "skewed {skewed}");
        assert_eq!(stats.counts(Buf(1)).atomics, 1 << 14);
        assert_eq!(stats.counts(Buf(0)).loads, 1 << 14);
    }
}

#[test]
fn the_private_histogram_is_right_with_one_atomic_a_bin_a_block() {
    for skewed in [false, true] {
        let data = bins(1 << 14, 64, skewed);
        let (counts, stats) =
            count(data.clone(), 64, HistMode::Private, 8, 128).expect("private counts");
        assert_eq!(counts, truth(&data, 64), "skewed {skewed}");
        // The lesson's count: blocks × bins global atomics, whatever n.
        assert_eq!(stats.counts(Buf(1)).atomics, 8 * 64);
        assert_eq!(stats.shared.atomics, 1 << 14);
        assert_eq!(stats.shared.stores, 8 * 64, "every bin zeroed once a block");
        assert_eq!(stats.barriers, 8 * 2);
    }
    // More bins than threads: each thread zeroes and adds several.
    let data = bins(5000, 100, false);
    let (counts, stats) = count(data.clone(), 100, HistMode::Private, 3, 32).expect("100 bins");
    assert_eq!(counts, truth(&data, 100));
    assert_eq!(stats.counts(Buf(1)).atomics, 3 * 100);
    // A block with nothing to count still adds its zeros.
    let data = bins(10, 8, false);
    let (counts, stats) = count(data.clone(), 8, HistMode::Private, 4, 64).expect("few elements");
    assert_eq!(counts, truth(&data, 8));
    assert_eq!(stats.counts(Buf(1)).atomics, 4 * 8);
}

#[test]
fn a_bin_past_the_last_is_caught() {
    let mut data = bins(100, 8, false);
    data[37] = 8;
    let result = count(data.clone(), 8, HistMode::Atomic, 1, 64);
    assert!(
        matches!(
            result,
            Err(KernelError::OutOfBounds {
                buf: Buf(1),
                index: 8,
                len: 8,
                ..
            })
        ),
        "{result:?}"
    );
    let result = count(data, 8, HistMode::Private, 1, 64);
    assert!(
        matches!(
            result,
            Err(KernelError::SharedOutOfBounds {
                index: 8,
                len: 8,
                ..
            })
        ),
        "{result:?}"
    );
}

/// One word of global memory, stored or loaded by thread 0 of each block
/// of 64 as `plan` says: `plan[b]` for block b.
struct Word {
    buf: Buf,
    plan: Vec<Step>,
}

#[derive(Clone, Copy)]
enum Step {
    Store,
    Load,
    Add,
    /// Store, wait at a barrier, then load with another thread.
    StoreSyncLoadOther,
    /// Store, then load with another thread, no barrier.
    StoreLoadOther,
    /// Store with thread 0, then load with thread 32, of the next warp, no
    /// barrier.
    StoreLoadOtherWarp,
    /// Store, then every thread waits at a barrier.
    StoreSync,
    /// Threads 0 and 1 load, then thread 1 stores.
    LoadsThenStore,
    /// Nothing.
    Quiet,
}

impl Kernel for Word {
    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            let me = t.thread_idx().x;
            match self.plan[t.block_idx().x] {
                Step::Store if me == 0 => t.store(self.buf, 0, 1.0)?,
                Step::Load if me == 0 => {
                    t.load(self.buf, 0)?;
                }
                Step::Add if me == 0 => {
                    t.atomic_add(self.buf, 0, 1)?;
                }
                Step::StoreSyncLoadOther => {
                    if me == 0 {
                        t.store(self.buf, 0, 2.0)?;
                    }
                    t.sync().await;
                    if me == 1 {
                        t.load(self.buf, 0)?;
                    }
                }
                Step::StoreLoadOther => {
                    if me == 0 {
                        t.store(self.buf, 0, 2.0)?;
                    }
                    if me == 1 {
                        t.load(self.buf, 0)?;
                    }
                }
                Step::StoreLoadOtherWarp => {
                    if me == 0 {
                        t.store(self.buf, 0, 2.0)?;
                    }
                    if me == 32 {
                        t.load(self.buf, 0)?;
                    }
                }
                Step::StoreSync => {
                    if me == 0 {
                        t.store(self.buf, 0, 2.0)?;
                    }
                    t.sync().await;
                }
                Step::LoadsThenStore => {
                    if me < 2 {
                        t.load(self.buf, 0)?;
                    }
                    if me == 1 {
                        t.store(self.buf, 0, 3.0)?;
                    }
                }
                _ => {}
            }
            Ok(())
        })
    }
}

fn word(plan: Vec<Step>) -> Result<Stats, KernelError> {
    within("a launch of Word", move || {
        let mut dev = Device::new();
        let buf = dev.alloc(1);
        let blocks = plan.len();
        dev.launch(
            &Word { buf, plan },
            Launch::new(d(blocks, 1), d(64, 1)).expect("a launch"),
        )
    })
}

fn global_race(kind: RaceKind, block: usize, thread: usize) -> KernelError {
    KernelError::Race {
        space: Space::Global,
        kind,
        buf: Some(Buf(0)),
        index: 0,
        block: d(block, 0),
        thread: d(thread, 0),
    }
}

#[test]
fn blocks_are_not_ordered_within_a_launch() {
    // Block 1 runs after block 0 here, but a GPU may run them the other
    // way round, or at once.
    use Step::*;
    assert_eq!(
        word(vec![Store, Load]),
        Err(global_race(RaceKind::ReadAfterWrite, 1, 0))
    );
    assert_eq!(
        word(vec![Load, Store]),
        Err(global_race(RaceKind::WriteAfterRead, 1, 0))
    );
    assert_eq!(
        word(vec![Store, Store]),
        Err(global_race(RaceKind::WriteAfterWrite, 1, 0))
    );
    assert_eq!(
        word(vec![Add, Load]),
        Err(global_race(RaceKind::ReadAfterWrite, 1, 0))
    );
    assert_eq!(
        word(vec![Store, Add]),
        Err(global_race(RaceKind::WriteAfterWrite, 1, 0))
    );
    assert_eq!(
        word(vec![Add, Store]),
        Err(global_race(RaceKind::WriteAfterWrite, 1, 0)),
        "a store after another block's atomic"
    );
    // A barrier in block 0 orders block 0's threads, not block 1: what the
    // word saw is kept for the whole launch.
    assert_eq!(
        word(vec![StoreSync, Load]),
        Err(global_race(RaceKind::ReadAfterWrite, 1, 0))
    );
    // A word written in block 0 is read in block 2, with a quiet block 1
    // between them.
    assert_eq!(
        word(vec![Store, Quiet, Load]),
        Err(global_race(RaceKind::ReadAfterWrite, 2, 0))
    );
    // Loads alone, and atomics alone, are no race.
    assert!(word(vec![Load, Load, Load]).is_ok());
    assert!(word(vec![Add, Add, Add]).is_ok());
}

#[test]
fn within_a_block_a_barrier_orders_global_memory_too() {
    use Step::*;
    assert!(word(vec![StoreSyncLoadOther]).is_ok());
    assert_eq!(
        word(vec![StoreLoadOther]),
        Err(global_race(RaceKind::ReadAfterWrite, 0, 1))
    );
    // Two warps of one block are no more ordered than two threads.
    assert_eq!(
        word(vec![StoreLoadOtherWarp]),
        Err(global_race(RaceKind::ReadAfterWrite, 0, 32))
    );
    // Threads 0 and 1 load, then thread 1 stores: it races with thread 0's
    // load, though not with its own.
    assert_eq!(
        word(vec![LoadsThenStore]),
        Err(global_race(RaceKind::WriteAfterRead, 0, 1))
    );
    // Both blocks store and load the word: the second block races with the
    // first even though each is ordered inside. Block 1's store comes after
    // block 0's store and its load, and loads are checked first.
    assert_eq!(
        word(vec![StoreSyncLoadOther, StoreSyncLoadOther]),
        Err(global_race(RaceKind::WriteAfterRead, 1, 0))
    );
}
