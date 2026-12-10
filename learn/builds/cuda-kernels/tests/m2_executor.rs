//! Milestone 2: the executor without shared memory; SAXPY and the naive
//! product against plain loops. `cargo test --test m2_executor`

mod common;

use common::{bits, plain_matmul, values};
use cuda_kernels::{
    Access, Buf, Device, Dim, Kernel, KernelError, Launch, LaunchError, MatmulNaive, Saxpy, Thread,
    ThreadFuture, matmul_naive, saxpy,
};

fn d(x: usize, y: usize) -> Dim {
    Dim::new(x, y)
}

/// y = a·x + y on the CPU, each operation rounded, as the kernel does it.
fn plain_saxpy(a: f32, x: &[f32], y: &[f32]) -> Vec<f32> {
    x.iter().zip(y).map(|(x, y)| a * x + y).collect()
}

#[test]
fn saxpy_equals_a_plain_loop_at_awkward_sizes() {
    for n in [1, 255, 256, 257, 1000, 4099] {
        for threads in [256, 32, 100, 1024] {
            let (x, y) = (values(1, n), values(2, n));
            let mut dev = Device::new();
            let (dx, dy) = (dev.upload(&x), dev.upload(&y));
            let stats = saxpy(&mut dev, n, 1.1, dx, dy, threads).expect("saxpy runs");
            assert_eq!(
                bits(&dev.download(dy)),
                bits(&plain_saxpy(1.1, &x, &y)),
                "n = {n}, {threads} threads a block"
            );
            assert_eq!(dev.download(dx), x, "x is only read");
            let blocks = n.div_ceil(threads);
            assert_eq!((stats.blocks, stats.threads), (blocks, blocks * threads));
            let (cx, cy) = (stats.counts(dx), stats.counts(dy));
            assert_eq!((cx.loads, cx.stores, cx.atomics), (n as u64, 0, 0));
            assert_eq!((cy.loads, cy.stores, cy.atomics), (n as u64, n as u64, 0));
            assert_eq!(stats.barriers, 0);
            assert!(stats.trace.is_empty(), "tracing is off unless asked for");
        }
    }
}

#[test]
fn saxpy_of_nothing_is_refused_as_on_the_gpu() {
    let mut dev = Device::new();
    let (x, y) = (dev.alloc(0), dev.alloc(0));
    assert_eq!(
        saxpy(&mut dev, 0, 2.0, x, y, 256),
        Err(KernelError::Launch(LaunchError::EmptyGrid))
    );
}

#[test]
fn without_the_guard_the_first_thread_past_the_end_is_caught() {
    let n = 1000;
    let (x, y) = (values(3, n), values(4, n));
    let mut dev = Device::new();
    let (dx, dy) = (dev.upload(&x), dev.upload(&y));
    let unguarded = Saxpy {
        n,
        a: 2.0,
        x: dx,
        y: dy,
        guard: false,
    };
    let result = dev.launch(&unguarded, Launch::linear(n, 256).expect("a launch"));
    assert_eq!(
        result,
        Err(KernelError::OutOfBounds {
            buf: dx,
            index: 1000,
            len: 1000,
            block: d(3, 0),
            thread: d(232, 0),
        }),
        "thread 232 of block 3 is the first past the end, and it reads x first"
    );
    // What ran before the fault stays done, and the device still works.
    assert_eq!(bits(&dev.download(dy)), bits(&plain_saxpy(2.0, &x, &y)));
    let stats = saxpy(&mut dev, n, 0.0, dx, dy, 256).expect("the device runs again");
    assert_eq!(stats.blocks, 4);
}

#[test]
fn a_store_past_the_end_and_a_missing_buffer_are_caught() {
    struct Writes {
        buf: Buf,
        at: usize,
    }
    impl Kernel for Writes {
        fn thread(&self, t: Thread) -> ThreadFuture<'_> {
            Box::pin(async move {
                if t.global().x == 0 {
                    t.store(self.buf, self.at, 1.0)?;
                }
                Ok(())
            })
        }
    }
    let mut dev = Device::new();
    let buf = dev.alloc(10);
    let launch = Launch::linear(64, 32).expect("a launch");
    assert!(dev.launch(&Writes { buf, at: 9 }, launch).is_ok());
    assert_eq!(dev.download(buf)[9], 1.0);
    assert_eq!(
        dev.launch(&Writes { buf, at: 10 }, launch),
        Err(KernelError::OutOfBounds {
            buf,
            index: 10,
            len: 10,
            block: d(0, 0),
            thread: d(0, 0),
        })
    );
    let missing = Buf(7);
    assert_eq!(
        dev.launch(
            &Writes {
                buf: missing,
                at: 0
            },
            launch
        ),
        Err(KernelError::NoSuchBuffer {
            buf: missing,
            block: d(0, 0),
            thread: d(0, 0),
        })
    );
}

#[test]
fn buffers_lie_on_256_byte_boundaries() {
    let mut dev = Device::new();
    let b0 = dev.alloc(10);
    let b1 = dev.alloc(64);
    let b2 = dev.alloc(0);
    let b3 = dev.upload(&[1.0]);
    let b4 = dev.upload_u32(&[7; 5]);
    assert_eq!(
        (b0, b1, b2, b3, b4),
        (Buf(0), Buf(1), Buf(2), Buf(3), Buf(4))
    );
    let at: Vec<u64> = [b0, b1, b2, b3, b4]
        .iter()
        .map(|&b| dev.address(b))
        .collect();
    // 40 bytes from 256 end at 296: the next starts at 512; 256 bytes from
    // 512 end at 768; nothing from 768 ends at 768; 4 bytes end at 772.
    assert_eq!(at, [256, 512, 768, 768, 1024]);
    assert_eq!(dev.download(b0), vec![0.0; 10], "alloc gives zeros");
    assert_eq!(dev.download_u32(b4), vec![7; 5]);
}

#[test]
fn whole_words_and_atomics_reach_global_memory() {
    /// Copies words, bit for bit, and counts every thread into word 0 of
    /// `count` with an atomic, keeping the old values.
    struct Copy {
        from: Buf,
        to: Buf,
        count: Buf,
        old: Buf,
        n: usize,
    }
    impl Kernel for Copy {
        fn thread(&self, t: Thread) -> ThreadFuture<'_> {
            Box::pin(async move {
                let i = t.global().x;
                if i < self.n {
                    let w = t.load_u32(self.from, i)?;
                    t.store_u32(self.to, i, w)?;
                    let old = t.atomic_add(self.count, 0, 1)?;
                    t.store_u32(self.old, i, old)?;
                }
                Ok(())
            })
        }
    }
    let n = 300;
    // Any bit pattern survives as a word, NaNs with payloads among them.
    let words: Vec<u32> = (0..n as u32)
        .map(|i| i.wrapping_mul(0x9e37_79b9) | (0x7f80_0001 * (i % 2)))
        .collect();
    let mut dev = Device::new();
    let from = dev.upload_u32(&words);
    let to = dev.alloc(n);
    let count = dev.upload_u32(&[u32::MAX - 100]);
    let old = dev.alloc(n);
    let kernel = Copy {
        from,
        to,
        count,
        old,
        n,
    };
    let stats = dev
        .launch(&kernel, Launch::linear(n, 64).expect("a launch"))
        .expect("the copy runs");
    assert_eq!(dev.download_u32(to), words);
    // The adds wrap, and each returned a different old value.
    assert_eq!(
        dev.download_u32(count),
        [(u32::MAX - 100).wrapping_add(300)]
    );
    let mut olds = dev.download_u32(old);
    olds.sort_unstable();
    let mut want: Vec<u32> = (0..300).map(|k| (u32::MAX - 100).wrapping_add(k)).collect();
    want.sort_unstable();
    assert_eq!(olds, want);
    assert_eq!(stats.counts(count).atomics, 300);
    assert_eq!(stats.counts(count).loads + stats.counts(count).stores, 0);
    assert_eq!(stats.counts(from).loads, 300);
    assert_eq!(stats.counts(to).stores, 300);
}

#[test]
fn the_naive_product_equals_the_plain_one_to_the_bit() {
    for n in [1, 2, 16, 37, 64] {
        let (a, b) = (values(10, n * n), values(11, n * n));
        let mut dev = Device::new();
        let (da, db, dc) = (dev.upload(&a), dev.upload(&b), dev.alloc(n * n));
        let stats = matmul_naive(&mut dev, n, da, db, dc).expect("the product runs");
        assert_eq!(
            bits(&dev.download(dc)),
            bits(&plain_matmul(n, &a, &b)),
            "n = {n}"
        );
        let blocks = n.div_ceil(16) * n.div_ceil(16);
        assert_eq!(stats.blocks, blocks);
        let cube = (n * n * n) as u64;
        assert_eq!(
            stats.counts(da).loads,
            cube,
            "each element of C reads a row of A"
        );
        assert_eq!(stats.counts(db).loads, cube, "and a column of B");
        assert_eq!(stats.counts(dc).stores, (n * n) as u64);
    }
}

#[test]
fn the_naive_product_runs_on_any_grid_that_covers_it() {
    let n = 40;
    let (a, b) = (values(12, n * n), values(13, n * n));
    let want = bits(&plain_matmul(n, &a, &b));
    for block in [d(32, 8), d(8, 32), d(1, 1), d(64, 1), d(7, 5)] {
        let mut dev = Device::new();
        let (da, db, dc) = (dev.upload(&a), dev.upload(&b), dev.alloc(n * n));
        let launch = Launch::over(n, n, block).expect("a launch");
        dev.launch(
            &MatmulNaive {
                n,
                a: da,
                b: db,
                c: dc,
            },
            launch,
        )
        .expect("the product runs");
        assert_eq!(bits(&dev.download(dc)), want, "blocks of {block:?}");
    }
}

#[test]
fn a_trace_holds_each_warps_accesses_with_their_lanes() {
    let n = 1000;
    let mut dev = Device::new();
    dev.set_trace(true);
    let (x, y) = (dev.upload(&values(5, n)), dev.upload(&values(6, n)));
    let stats = saxpy(&mut dev, n, 3.0, x, y, 256).expect("saxpy runs");
    // 4 blocks of 8 warps, each reading x, reading y and storing y.
    assert_eq!(stats.trace.len(), 96);
    let (ax, ay) = (dev.address(x), dev.address(y));
    let first = &stats.trace[0];
    assert_eq!(
        (first.block, first.warp, first.buf, first.access),
        (d(0, 0), 0, x, Access::Load)
    );
    let lanes: Vec<(usize, u64)> = (0..32).map(|l| (l, ax + 4 * l as u64)).collect();
    assert_eq!(first.lanes, lanes);
    // In each block: warp 0's three accesses in the order it made them,
    // then warp 1's, and so on.
    let order: Vec<(usize, Buf, Access)> = stats.trace[..6]
        .iter()
        .map(|w| (w.warp, w.buf, w.access))
        .collect();
    assert_eq!(
        order,
        [
            (0, x, Access::Load),
            (0, y, Access::Load),
            (0, y, Access::Store),
            (1, x, Access::Load),
            (1, y, Access::Load),
            (1, y, Access::Store),
        ]
    );
    // Warp 7 of block 3 holds elements 992 to 999: 8 lanes; the guard sent
    // the other 24 home, and they are not in the trace.
    let last = stats.trace.last().expect("a trace");
    assert_eq!(
        (last.block, last.warp, last.buf, last.access),
        (d(3, 0), 7, y, Access::Store)
    );
    let lanes: Vec<(usize, u64)> = (0..8).map(|l| (l, ay + 4 * (992 + l) as u64)).collect();
    assert_eq!(last.lanes, lanes);
    let blocks: Vec<Dim> = stats.trace.iter().map(|w| w.block).collect();
    // Row by row; `Dim`'s own order compares x first, which is the same
    // only for a grid one block tall like this one.
    assert!(
        blocks.is_sorted_by_key(|b| (b.y, b.x)),
        "block by block, in the order they ran"
    );
    let lanes_in_trace: usize = stats.trace.iter().map(|w| w.lanes.len()).sum();
    assert_eq!(lanes_in_trace, 3 * n);
}

#[test]
fn a_warp_of_a_two_dimensional_block_is_two_rows() {
    let n = 32;
    let mut dev = Device::new();
    dev.set_trace(true);
    let (a, b) = (dev.upload(&values(7, n * n)), dev.upload(&values(8, n * n)));
    let c = dev.alloc(n * n);
    let stats = matmul_naive(&mut dev, n, a, b, c).expect("the product runs");
    // 4 blocks × 8 warps × (32 loads of A, 32 of B, 1 store).
    assert_eq!(stats.trace.len(), 4 * 8 * 65);
    let (aa, ab, ac) = (dev.address(a), dev.address(b), dev.address(c));
    // Warp 1 of block (1, 0): rows 2 and 3, columns 16 to 31. Its first
    // access is A[row][0], two different words; then B[0][col]; its last
    // is the store of its 32 elements of C.
    let warp: Vec<_> = stats
        .trace
        .iter()
        .filter(|w| w.block == d(1, 0) && w.warp == 1)
        .collect();
    assert_eq!(warp.len(), 65);
    let a_rows: Vec<(usize, u64)> = (0..32)
        .map(|l| (l, aa + 4 * ((2 + l / 16) * n) as u64))
        .collect();
    assert_eq!((warp[0].buf, warp[0].access), (a, Access::Load));
    assert_eq!(warp[0].lanes, a_rows);
    let b_cols: Vec<(usize, u64)> = (0..32)
        .map(|l| (l, ab + 4 * (16 + l % 16) as u64))
        .collect();
    assert_eq!((warp[1].buf, warp[1].access), (b, Access::Load));
    assert_eq!(warp[1].lanes, b_cols);
    let c_cells: Vec<(usize, u64)> = (0..32)
        .map(|l| (l, ac + 4 * ((2 + l / 16) * n + 16 + l % 16) as u64))
        .collect();
    assert_eq!((warp[64].buf, warp[64].access), (c, Access::Store));
    assert_eq!(warp[64].lanes, c_cells);
}

#[test]
fn the_blocks_of_a_two_dimensional_grid_run_row_by_row() {
    /// Thread 0 of each block takes a ticket, an atomic count, and stores
    /// it at its block's place, x + y × gridDim.x.
    struct Ticket {
        count: Buf,
        order: Buf,
    }
    impl Kernel for Ticket {
        fn thread(&self, t: Thread) -> ThreadFuture<'_> {
            Box::pin(async move {
                if t.thread_idx() == d(0, 0) {
                    let ticket = t.atomic_add(self.count, 0, 1)?;
                    let (b, g) = (t.block_idx(), t.grid_dim());
                    t.store_u32(self.order, b.x + b.y * g.x, ticket)?;
                }
                Ok(())
            })
        }
    }
    let mut dev = Device::new();
    dev.set_trace(true);
    let (count, order) = (dev.alloc(1), dev.alloc(6));
    let launch = Launch::new(d(3, 2), d(4, 2)).expect("a launch");
    let stats = dev
        .launch(&Ticket { count, order }, launch)
        .expect("the tickets run");
    assert_eq!(
        dev.download_u32(order),
        [0, 1, 2, 3, 4, 5],
        "y in the outer loop, x in the inner: (0, 0), (1, 0), (2, 0), (0, 1), ..."
    );
    let ran: Vec<Dim> = stats
        .trace
        .iter()
        .filter(|w| w.buf == count)
        .map(|w| w.block)
        .collect();
    assert_eq!(
        ran,
        [d(0, 0), d(1, 0), d(2, 0), d(0, 1), d(1, 1), d(2, 1)],
        "the trace holds the blocks in the order they ran"
    );
}

#[test]
fn a_trace_splits_one_position_by_buffer_and_kind() {
    /// Lane t's only access: a load of a[t], a store of a[t] or a load of
    /// b[t], by t mod 3.
    struct Mixed {
        a: Buf,
        b: Buf,
    }
    impl Kernel for Mixed {
        fn thread(&self, t: Thread) -> ThreadFuture<'_> {
            Box::pin(async move {
                let i = t.global().x;
                match i % 3 {
                    0 => {
                        t.load(self.a, i)?;
                    }
                    1 => t.store(self.a, i, 1.0)?,
                    _ => {
                        t.load(self.b, i)?;
                    }
                }
                Ok(())
            })
        }
    }
    let mut dev = Device::new();
    dev.set_trace(true);
    let (a, b) = (dev.alloc(32), dev.alloc(32));
    let stats = dev
        .launch(&Mixed { a, b }, Launch::linear(32, 32).expect("a launch"))
        .expect("the kernel runs");
    // One position j = 0, three warp-wide accesses: by buffer, then load,
    // store, atomic.
    let (aa, ab) = (dev.address(a), dev.address(b));
    let lanes = |r: usize, base: u64| -> Vec<(usize, u64)> {
        (0..32)
            .filter(|l| l % 3 == r)
            .map(|l| (l, base + 4 * l as u64))
            .collect()
    };
    let got: Vec<_> = stats
        .trace
        .iter()
        .map(|w| (w.buf, w.access, w.lanes.clone()))
        .collect();
    assert_eq!(
        got,
        [
            (a, Access::Load, lanes(0, aa)),
            (a, Access::Store, lanes(1, aa)),
            (b, Access::Load, lanes(2, ab)),
        ]
    );
}
