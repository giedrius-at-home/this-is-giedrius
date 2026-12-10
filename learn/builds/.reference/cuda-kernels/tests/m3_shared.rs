//! Milestone 3: shared memory and barriers; the tiled product, and the
//! bugs a missing barrier makes. `cargo test --test m3_shared`

mod common;

use common::{bits, plain_matmul, values, within};
use cuda_kernels::exec::SHARED_LIMIT;
use cuda_kernels::{
    Access, Device, Dim, Kernel, KernelError, Launch, MatmulTiled, RaceKind, Skip, Space, Thread,
    ThreadFuture, matmul_naive, matmul_tiled,
};

fn d(x: usize, y: usize) -> Dim {
    Dim::new(x, y)
}

/// What [`Words`] does after every thread has stored its own word t and
/// passed a barrier.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Then {
    /// Store word t again, then load word t − 1: a load after another
    /// thread's store in the same round.
    StoreThenLoadLeft,
    /// Load word t + 1, then store word t: another thread's store after
    /// this load, in the same round.
    LoadRightThenStore,
    /// Load word t + 1, wait at a barrier, then store word t: the same
    /// shift done right.
    LoadRightSyncStore,
    /// Store word t ÷ 2: two threads store one word.
    StoreHalf,
    /// Store word t and load it back: a thread's own word.
    StoreThenLoadOwn,
    /// Every thread loads word 0.
    AllLoadZero,
    /// Thread 0 stores 0 in word 31; after a barrier every thread adds 1
    /// to it atomically and loads it, without a barrier between.
    AddThenLoad,
    /// The same with a barrier between the adds and the loads.
    AddSyncLoad,
    /// Threads 0 and 1 load word 0, then thread 1 stores it: a store over
    /// a word that another thread loaded too.
    LoadsThenStore,
    /// Thread 0 stores word 0 and thread 32, of the next warp, loads it.
    StoreLoadOtherWarp,
    /// Thread 0 adds to word 0 atomically, then thread 1 stores it.
    AddThenStore,
    /// Thread 0 stores word 0, then thread 1 adds to it atomically.
    StoreThenAdd,
    /// Thread 0 stores word 0 and loads it back, then thread 1 stores it:
    /// a store after both a load and a store of another thread.
    OwnThenStore,
}

/// One block's shared words, one a thread; the threads' results go to
/// global memory.
struct Words {
    then: Then,
    out: cuda_kernels::Buf,
}

impl Kernel for Words {
    fn shared_words(&self) -> usize {
        64
    }

    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            let me = t.thread_idx().x;
            let last = t.block_dim().x - 1;
            t.shared_store(me, me as f32)?;
            t.sync().await;
            let mut got = -1.0;
            match self.then {
                Then::StoreThenLoadLeft => {
                    t.shared_store(me, 2.0 * me as f32)?;
                    if me > 0 {
                        got = t.shared_load(me - 1)?;
                    }
                }
                Then::LoadRightThenStore => {
                    if me < last {
                        got = t.shared_load(me + 1)?;
                    }
                    t.shared_store(me, 0.5)?;
                }
                Then::LoadRightSyncStore => {
                    if me < last {
                        got = t.shared_load(me + 1)?;
                    }
                    t.sync().await;
                    t.shared_store(me, 0.5)?;
                }
                Then::StoreHalf => t.shared_store(me / 2, me as f32)?,
                Then::StoreThenLoadOwn => {
                    t.shared_store(me, 10.0 + me as f32)?;
                    got = t.shared_load(me)?;
                }
                Then::AllLoadZero => got = t.shared_load(0)?,
                Then::AddThenLoad | Then::AddSyncLoad => {
                    if me == 0 {
                        t.shared_store_u32(31, 0)?;
                    }
                    t.sync().await;
                    t.shared_atomic_add(31, 1)?;
                    if self.then == Then::AddSyncLoad {
                        t.sync().await;
                    }
                    got = t.shared_load_u32(31)? as f32;
                }
                Then::LoadsThenStore => {
                    if me < 2 {
                        got = t.shared_load(0)?;
                    }
                    if me == 1 {
                        t.shared_store(0, 5.0)?;
                    }
                }
                Then::StoreLoadOtherWarp => {
                    if me == 0 {
                        t.shared_store(0, 5.0)?;
                    }
                    if me == 32 {
                        got = t.shared_load(0)?;
                    }
                }
                Then::AddThenStore => match me {
                    0 => got = t.shared_atomic_add(0, 1)? as f32,
                    1 => t.shared_store(0, 5.0)?,
                    _ => {}
                },
                Then::StoreThenAdd => match me {
                    0 => t.shared_store(0, 5.0)?,
                    1 => got = t.shared_atomic_add(0, 1)? as f32,
                    _ => {}
                },
                Then::OwnThenStore => match me {
                    0 => {
                        t.shared_store(0, 5.0)?;
                        got = t.shared_load(0)?;
                    }
                    1 => t.shared_store(0, 6.0)?,
                    _ => {}
                },
            }
            t.store(self.out, t.global().x, got)?;
            Ok(())
        })
    }
}

fn words(then: Then, threads: usize) -> (Result<cuda_kernels::Stats, KernelError>, Vec<f32>) {
    within("a launch of Words", move || {
        let mut dev = Device::new();
        let out = dev.alloc(threads);
        let result = dev.launch(
            &Words { then, out },
            Launch::linear(threads, threads).expect("a launch"),
        );
        (result, dev.download(out))
    })
}

fn race(kind: RaceKind, index: usize, thread: usize) -> KernelError {
    KernelError::Race {
        space: Space::Shared,
        kind,
        buf: None,
        index,
        block: d(0, 0),
        thread: d(thread, 0),
    }
}

#[test]
fn a_load_of_another_threads_store_in_the_same_round_is_a_race() {
    // Thread 0 stores word 0 and thread 1 then loads it: this schedule
    // gives thread 1 the new value, another would give the old one.
    let (result, _) = words(Then::StoreThenLoadLeft, 32);
    assert_eq!(result, Err(race(RaceKind::ReadAfterWrite, 0, 1)));
}

#[test]
fn a_store_over_a_word_another_thread_loaded_in_the_same_round_is_a_race() {
    // Thread 0 loads word 1, then thread 1 stores it. In this schedule
    // thread 0 got the right value; in another it would not, so the
    // executor reports it all the same.
    let (result, _) = words(Then::LoadRightThenStore, 32);
    assert_eq!(result, Err(race(RaceKind::WriteAfterRead, 1, 1)));
}

#[test]
fn two_stores_to_one_word_in_the_same_round_are_a_race() {
    let (result, _) = words(Then::StoreHalf, 32);
    assert_eq!(result, Err(race(RaceKind::WriteAfterWrite, 0, 1)));
}

#[test]
fn an_atomic_and_a_load_of_one_word_need_a_barrier_between_them() {
    // Thread 0 adds and loads; thread 1's add comes after that load.
    let (result, _) = words(Then::AddThenLoad, 32);
    assert_eq!(result, Err(race(RaceKind::WriteAfterRead, 31, 1)));
    let (result, got) = words(Then::AddSyncLoad, 32);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(got, vec![32.0; 32], "every thread sees all 32 adds");
}

#[test]
fn a_store_over_a_word_several_threads_loaded_is_a_race_with_each() {
    // Threads 0 and 1 load word 0, then thread 1 stores it: thread 1's own
    // load is ordered before its store, thread 0's is not.
    let (result, _) = words(Then::LoadsThenStore, 32);
    assert_eq!(result, Err(race(RaceKind::WriteAfterRead, 0, 1)));
}

#[test]
fn a_race_between_two_warps_of_a_block_is_a_race() {
    // Warps of a block run in any order between barriers, like threads.
    let (result, _) = words(Then::StoreLoadOtherWarp, 64);
    assert_eq!(result, Err(race(RaceKind::ReadAfterWrite, 0, 32)));
}

#[test]
fn a_store_and_an_atomic_race_in_either_order() {
    let (result, _) = words(Then::AddThenStore, 32);
    assert_eq!(result, Err(race(RaceKind::WriteAfterWrite, 0, 1)));
    let (result, _) = words(Then::StoreThenAdd, 32);
    assert_eq!(result, Err(race(RaceKind::WriteAfterWrite, 0, 1)));
}

#[test]
fn a_store_after_another_threads_load_and_store_is_a_write_after_read() {
    // It races with both; loads are checked first.
    let (result, _) = words(Then::OwnThenStore, 32);
    assert_eq!(result, Err(race(RaceKind::WriteAfterRead, 0, 1)));
}

#[test]
fn what_a_barrier_orders_is_not_a_race() {
    let (result, got) = words(Then::LoadRightSyncStore, 32);
    let stats = result.expect("the shift with its barrier runs");
    let mut want: Vec<f32> = (1..32).map(|t| t as f32).collect();
    want.push(-1.0);
    assert_eq!(got, want);
    assert_eq!(stats.barriers, 2);
    // A thread's own word, and a word many threads only load, are fine.
    let (result, got) = words(Then::StoreThenLoadOwn, 32);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(got, (0..32).map(|t| 10.0 + t as f32).collect::<Vec<_>>());
    let (result, got) = words(Then::AllLoadZero, 32);
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(got, vec![0.0; 32]);
    // One thread alone races with nobody.
    for then in [
        Then::StoreThenLoadLeft,
        Then::LoadRightThenStore,
        Then::StoreHalf,
    ] {
        let (result, _) = words(then, 1);
        assert!(result.is_ok(), "{result:?}");
    }
}

/// Loads shared word `at` without storing it first, in the blocks below
/// `stores_in` stores it first.
struct Fresh {
    at: usize,
    stores_in: usize,
    atomic: bool,
}

impl Kernel for Fresh {
    fn shared_words(&self) -> usize {
        8
    }

    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            if t.block_idx().x < self.stores_in && t.thread_idx().x == 0 {
                t.shared_store(self.at, 1.0)?;
            }
            t.sync().await;
            if t.thread_idx().x == 0 {
                if self.atomic {
                    t.shared_atomic_add(self.at, 1)?;
                } else {
                    t.shared_load(self.at)?;
                }
            }
            Ok(())
        })
    }
}

fn fresh(kernel: Fresh, blocks: usize) -> Result<cuda_kernels::Stats, KernelError> {
    within("a launch of Fresh", move || {
        Device::new().launch(
            &kernel,
            Launch::new(d(blocks, 1), d(4, 1)).expect("a launch"),
        )
    })
}

#[test]
fn shared_memory_starts_uninitialised_in_every_block() {
    let never = Fresh {
        at: 3,
        stores_in: 0,
        atomic: false,
    };
    assert_eq!(
        fresh(never, 1),
        Err(KernelError::Uninitialised {
            index: 3,
            block: d(0, 0),
            thread: d(0, 0)
        })
    );
    let add = Fresh {
        at: 5,
        stores_in: 0,
        atomic: true,
    };
    assert!(matches!(
        fresh(add, 1),
        Err(KernelError::Uninitialised { index: 5, .. })
    ));
    // Block 0 stores the word; block 1 has shared memory of its own, and
    // in it the word was never stored.
    let first_only = Fresh {
        at: 2,
        stores_in: 1,
        atomic: false,
    };
    assert_eq!(
        fresh(first_only, 3),
        Err(KernelError::Uninitialised {
            index: 2,
            block: d(1, 0),
            thread: d(0, 0)
        })
    );
    let all = Fresh {
        at: 2,
        stores_in: 3,
        atomic: false,
    };
    let stats = fresh(all, 3).expect("every block stores before it loads");
    assert_eq!((stats.shared.stores, stats.shared.loads), (3, 3));
    assert_eq!(stats.barriers, 3, "one barrier in each of three blocks");
}

/// Stores one shared word: `at`, in a block of `words`.
struct Reach {
    words: usize,
    at: usize,
}

impl Kernel for Reach {
    fn shared_words(&self) -> usize {
        self.words
    }

    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move { t.shared_store(self.at, 0.0) })
    }
}

#[test]
fn shared_memory_has_its_bounds_and_its_limit() {
    let one = Launch::linear(1, 1).expect("a launch");
    let mut dev = Device::new();
    assert!(dev.launch(&Reach { words: 4, at: 3 }, one).is_ok());
    assert_eq!(
        dev.launch(&Reach { words: 4, at: 4 }, one),
        Err(KernelError::SharedOutOfBounds {
            index: 4,
            len: 4,
            block: d(0, 0),
            thread: d(0, 0)
        })
    );
    // 99 KB a block on compute capability 8.6: 25 344 words.
    assert_eq!(SHARED_LIMIT, 25_344);
    assert!(
        dev.launch(
            &Reach {
                words: SHARED_LIMIT,
                at: 0
            },
            one
        )
        .is_ok()
    );
    assert_eq!(
        dev.launch(
            &Reach {
                words: SHARED_LIMIT + 1,
                at: 0
            },
            one
        ),
        Err(KernelError::TooMuchShared { words: 25_345 })
    );
}

/// Threads below `early` end before the barrier the others wait at, or,
/// with `twice`, thread 0 waits at a second barrier the others skip.
struct Uneven {
    early: usize,
    twice: bool,
}

impl Kernel for Uneven {
    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            let me = t.thread_idx().x;
            if me < self.early {
                return Ok(());
            }
            t.sync().await;
            if self.twice && me == 0 {
                t.sync().await;
            }
            Ok(())
        })
    }
}

#[test]
fn a_barrier_that_not_every_thread_reaches_is_an_error() {
    let launch = Launch::new(d(2, 1), d(32, 1)).expect("a launch");
    let run = move |kernel: Uneven| {
        within("a launch of Uneven", move || {
            Device::new().launch(&kernel, launch)
        })
    };
    assert_eq!(
        run(Uneven {
            early: 5,
            twice: false
        }),
        Err(KernelError::BarrierDivergence {
            block: d(0, 0),
            waiting: 27,
            finished: 5
        })
    );
    assert_eq!(
        run(Uneven {
            early: 0,
            twice: true
        }),
        Err(KernelError::BarrierDivergence {
            block: d(0, 0),
            waiting: 1,
            finished: 31
        })
    );
    let stats = run(Uneven {
        early: 0,
        twice: false,
    })
    .expect("every thread at every barrier");
    assert_eq!(stats.barriers, 2);
    // Ending early is fine when no thread waits at a barrier after it.
    let all_early = run(Uneven {
        early: 32,
        twice: false,
    });
    assert_eq!(all_early.map(|s| s.barriers), Ok(0));
}

/// Awaits a future that is not a barrier and never ends.
struct Elsewhere;

impl Kernel for Elsewhere {
    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            if t.thread_idx().x == 3 {
                std::future::pending::<()>().await;
            }
            Ok(())
        })
    }
}

#[test]
fn awaiting_anything_but_a_barrier_is_an_error_not_a_hang() {
    let result = within("a launch of Elsewhere", || {
        Device::new().launch(&Elsewhere, Launch::linear(8, 8).expect("a launch"))
    });
    assert_eq!(
        result,
        Err(KernelError::NotABarrier {
            block: d(0, 0),
            thread: d(3, 0)
        })
    );
}

fn tiled(
    n: usize,
    tile: usize,
    skip: Option<Skip>,
) -> (Result<cuda_kernels::Stats, KernelError>, Vec<f32>, Vec<f32>) {
    within("the tiled product", move || {
        let (a, b) = (values(20, n * n), values(21, n * n));
        let mut dev = Device::new();
        let (da, db, dc) = (dev.upload(&a), dev.upload(&b), dev.alloc(n * n));
        let kernel = MatmulTiled {
            n,
            tile,
            a: da,
            b: db,
            c: dc,
            skip,
        };
        let launch = Launch::over(n, n, d(tile, tile)).expect("a launch");
        let result = dev.launch(&kernel, launch);
        (result, dev.download(dc), plain_matmul(n, &a, &b))
    })
}

#[test]
fn the_tiled_product_equals_the_naive_one_to_the_bit() {
    for n in [1, 2, 16, 37, 64] {
        for tile in [4, 8, 16] {
            let (result, got, want) = tiled(n, tile, None);
            assert!(result.is_ok(), "n = {n}, tile {tile}: {result:?}");
            assert_eq!(bits(&got), bits(&want), "n = {n}, tile {tile}");
        }
    }
    // And through the helper, against the naive kernel on the same device.
    let n = 48;
    let mut dev = Device::new();
    let (a, b) = (
        dev.upload(&values(22, n * n)),
        dev.upload(&values(23, n * n)),
    );
    let (c1, c2) = (dev.alloc(n * n), dev.alloc(n * n));
    matmul_naive(&mut dev, n, a, b, c1).expect("naive");
    matmul_tiled(&mut dev, n, 16, a, b, c2).expect("tiled");
    assert_eq!(bits(&dev.download(c1)), bits(&dev.download(c2)));
}

#[test]
fn tiles_read_global_memory_t_times_less() {
    // n = 64, T = 16: A and B are each read n² × n/T = 16 384 times, 2n³/T
    // in all, against 2n³ = 524 288 for the naive kernel.
    let (result, _, _) = tiled(64, 16, None);
    let stats = result.expect("the tiled product runs");
    let (a, b, c) = (
        cuda_kernels::Buf(0),
        cuda_kernels::Buf(1),
        cuda_kernels::Buf(2),
    );
    assert_eq!(stats.counts(a).loads, 16_384);
    assert_eq!(stats.counts(b).loads, 16_384);
    assert_eq!(stats.counts(c).stores, 4096);
    // Every thread stores two words a phase and loads 2T.
    assert_eq!(stats.shared.stores, 4096 * 4 * 2);
    assert_eq!(stats.shared.loads, 4096 * 4 * 32);
    // Two barriers a phase, four phases, sixteen blocks.
    assert_eq!(stats.barriers, 2 * 4 * 16);
    // n = 37: three phases of 16, the padding loaded by nobody.
    let (result, _, _) = tiled(37, 16, None);
    let stats = result.expect("the tiled product runs");
    assert_eq!(stats.counts(a).loads, 37 * 37 * 3);
    assert_eq!(stats.counts(b).loads, 37 * 37 * 3);
    assert_eq!(stats.counts(c).stores, 37 * 37);
    assert_eq!(stats.barriers, 2 * 3 * 9);
}

#[test]
fn leaving_out_the_second_barrier_is_found_when_there_is_a_next_phase() {
    // The next phase's stores overwrite tiles another thread still reads.
    let (result, _, _) = tiled(32, 16, Some(Skip::Second));
    assert!(
        matches!(
            result,
            Err(KernelError::Race {
                space: Space::Shared,
                ..
            })
        ),
        "{result:?}"
    );
    let (result, _, _) = tiled(37, 8, Some(Skip::Second));
    assert!(
        matches!(
            result,
            Err(KernelError::Race {
                space: Space::Shared,
                ..
            })
        ),
        "{result:?}"
    );
    // With one phase there is no next store, and no bug: the lesson's
    // T = 8 on an 8 × 8 product.
    let (result, got, want) = tiled(16, 16, Some(Skip::Second));
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(bits(&got), bits(&want));
}

#[test]
fn leaving_out_the_first_barrier_is_found() {
    // A thread reads tile words other threads have not stored yet: in the
    // first phase they were never stored, later they are this round's.
    for (n, tile) in [(16, 16), (32, 16), (37, 8)] {
        let (result, _, _) = tiled(n, tile, Some(Skip::First));
        assert!(
            matches!(
                result,
                Err(KernelError::Uninitialised { .. }
                    | KernelError::Race {
                        space: Space::Shared,
                        ..
                    })
            ),
            "n = {n}, tile {tile}: {result:?}"
        );
    }
}

/// Each thread loads x[i], waits at a barrier, then stores y[i].
struct LoadSyncStore {
    x: cuda_kernels::Buf,
    y: cuda_kernels::Buf,
}

impl Kernel for LoadSyncStore {
    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            let i = t.global().x;
            let v = t.load(self.x, i)?;
            t.sync().await;
            t.store(self.y, i, v)?;
            Ok(())
        })
    }
}

#[test]
fn a_trace_goes_by_round_and_then_by_warp() {
    let mut dev = Device::new();
    dev.set_trace(true);
    let (x, y) = (dev.upload(&values(24, 128)), dev.alloc(128));
    let stats = within("a launch of LoadSyncStore", move || {
        dev.launch(
            &LoadSyncStore { x, y },
            Launch::linear(128, 64).expect("a launch"),
        )
        .map(|stats| (stats, dev.address(x), dev.address(y)))
    });
    let (stats, ax, ay) = stats.expect("the copy runs");
    assert_eq!(stats.barriers, 2);
    // In each block: both warps' loads (the round before the barrier),
    // then both warps' stores (the round after), each access j = 0 of its
    // round.
    let order: Vec<(Dim, usize, cuda_kernels::Buf, Access)> = stats
        .trace
        .iter()
        .map(|w| (w.block, w.warp, w.buf, w.access))
        .collect();
    assert_eq!(
        order,
        [
            (d(0, 0), 0, x, Access::Load),
            (d(0, 0), 1, x, Access::Load),
            (d(0, 0), 0, y, Access::Store),
            (d(0, 0), 1, y, Access::Store),
            (d(1, 0), 0, x, Access::Load),
            (d(1, 0), 1, x, Access::Load),
            (d(1, 0), 0, y, Access::Store),
            (d(1, 0), 1, y, Access::Store),
        ]
    );
    // Warp 1 of block 1 holds elements 96 to 127.
    let lanes = |base: u64| -> Vec<(usize, u64)> {
        (0..32).map(|l| (l, base + 4 * (96 + l) as u64)).collect()
    };
    assert_eq!(stats.trace[5].lanes, lanes(ax));
    assert_eq!(stats.trace[7].lanes, lanes(ay));
}
