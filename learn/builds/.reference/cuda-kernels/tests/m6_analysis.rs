//! Milestone 6: sectors from your kernels' traces, occupancy from stated
//! limits, and the reads tiling saves. `cargo test --test m6_analysis`

mod common;

use common::values;
use cuda_kernels::{
    Access, Buf, Device, Dim, Kernel, Launch, Limit, Requests, SECTOR, Sm, Thread, ThreadFuture,
    WarpAccess, bound_ms, matmul_naive, matmul_tiled, naive_reads, occupancy, requests, saxpy,
    sectors, tiled_reads,
};

/// The byte addresses of 32 lanes reading 4-byte words at a stride of
/// `stride` words, from word `offset` of an array that starts on a sector.
fn strided(stride: u64, offset: u64) -> Vec<u64> {
    (0..32).map(|l| 4 * (offset + l * stride)).collect()
}

#[test]
fn a_warps_load_costs_one_sector_for_each_32_bytes_it_touches() {
    assert_eq!(SECTOR, 32);
    // The lesson's cases: consecutive and aligned, one word late, strides.
    assert_eq!(sectors(&strided(1, 0)), 4);
    assert_eq!(sectors(&strided(1, 1)), 5);
    assert_eq!(
        sectors(&strided(1, 8)),
        4,
        "a whole sector late is aligned again"
    );
    assert_eq!(sectors(&strided(2, 0)), 8);
    assert_eq!(sectors(&strided(3, 0)), 12);
    assert_eq!(sectors(&strided(8, 0)), 32);
    assert_eq!(sectors(&strided(32, 0)), 32);
    assert_eq!(sectors(&strided(0, 5)), 1, "one word for all: one sector");
    // Sectors that are touched, not the span between them.
    assert_eq!(sectors(&[0, 1000, 4, 1020]), 2);
    assert_eq!(sectors(&[31, 32]), 2);
    assert_eq!(sectors(&[]), 0);
}

#[test]
fn requests_add_up_the_sectors_of_one_buffer_and_kind() {
    let w = |buf: usize, access, lanes: Vec<u64>| WarpAccess {
        block: Dim::new(0, 0),
        warp: 0,
        buf: Buf(buf),
        access,
        lanes: lanes.into_iter().enumerate().collect(),
    };
    let trace = vec![
        w(0, Access::Load, strided(1, 0)),
        w(0, Access::Load, strided(2, 0)),
        w(0, Access::Store, strided(1, 0)),
        w(1, Access::Load, strided(32, 0)),
    ];
    let r = requests(&trace, Buf(0), Access::Load);
    assert_eq!(
        r,
        Requests {
            requests: 2,
            sectors: 12
        }
    );
    assert_eq!(r.per_request(), 6.0);
    assert_eq!(requests(&trace, Buf(0), Access::Store).sectors, 4);
    assert_eq!(requests(&trace, Buf(1), Access::Load).per_request(), 32.0);
    assert_eq!(requests(&trace, Buf(2), Access::Load).per_request(), 0.0);
}

#[test]
fn saxpys_full_warps_cost_four_sectors_and_its_last_warp_fewer() {
    let n = 1000;
    let mut dev = Device::new();
    dev.set_trace(true);
    let (x, y) = (dev.upload(&values(50, n)), dev.upload(&values(51, n)));
    let stats = saxpy(&mut dev, n, 2.0, x, y, 256).expect("saxpy runs");
    // 31 full warps of 4 sectors, and the last warp's 8 lanes in one.
    for (buf, access) in [(x, Access::Load), (y, Access::Load), (y, Access::Store)] {
        assert_eq!(
            requests(&stats.trace, buf, access),
            Requests {
                requests: 32,
                sectors: 31 * 4 + 1
            },
            "{buf:?} {access:?}"
        );
    }
}

/// SAXPY's load of x one word late: x[i + 1].
struct Late {
    n: usize,
    x: Buf,
}

impl Kernel for Late {
    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            let i = t.global().x;
            if i < self.n {
                t.load(self.x, i + 1)?;
            }
            Ok(())
        })
    }
}

#[test]
fn a_load_one_word_late_costs_a_fifth_sector() {
    let n = 1024;
    let mut dev = Device::new();
    dev.set_trace(true);
    let x = dev.upload(&values(52, n + 1));
    let stats = dev
        .launch(&Late { n, x }, Launch::linear(n, 256).expect("a launch"))
        .expect("runs");
    assert_eq!(
        requests(&stats.trace, x, Access::Load),
        Requests {
            requests: 32,
            sectors: 160
        }
    );
}

/// The naive product with x along the row: neighbouring lanes a row apart.
struct Swapped {
    n: usize,
    a: Buf,
    b: Buf,
    c: Buf,
}

impl Kernel for Swapped {
    fn thread(&self, t: Thread) -> ThreadFuture<'_> {
        Box::pin(async move {
            let g = t.global();
            let (row, col, n) = (g.x, g.y, self.n);
            if row < n && col < n {
                let mut sum = 0.0;
                for k in 0..n {
                    sum += t.load(self.a, row * n + k)? * t.load(self.b, k * n + col)?;
                }
                t.store(self.c, row * n + col, sum)?;
            }
            Ok(())
        })
    }
}

#[test]
fn the_products_sectors_are_the_lessons() {
    let n = 64;
    let mut dev = Device::new();
    dev.set_trace(true);
    let (a, b) = (
        dev.upload(&values(53, n * n)),
        dev.upload(&values(54, n * n)),
    );
    let c = dev.alloc(n * n);
    // Naive, x along the column: a warp is two rows of 16; per k it reads
    // two words of A and 16 consecutive words of B twice: 2 + 2 sectors.
    let naive = matmul_naive(&mut dev, n, a, b, c).expect("naive");
    let requests_per_load = 16 * 8 * 64;
    assert_eq!(
        requests(&naive.trace, a, Access::Load),
        Requests {
            requests: requests_per_load,
            sectors: 2 * requests_per_load
        }
    );
    assert_eq!(
        requests(&naive.trace, b, Access::Load),
        Requests {
            requests: requests_per_load,
            sectors: 2 * requests_per_load
        }
    );
    assert_eq!(requests(&naive.trace, c, Access::Store).per_request(), 4.0);
    // x along the row: 16 rows of A and one sector of B.
    let launch = Launch::over(n, n, Dim::new(16, 16)).expect("a launch");
    let swapped = dev
        .launch(&Swapped { n, a, b, c }, launch)
        .expect("swapped");
    assert_eq!(
        requests(&swapped.trace, a, Access::Load).per_request(),
        16.0
    );
    assert_eq!(requests(&swapped.trace, b, Access::Load).per_request(), 1.0);
    assert_eq!(
        requests(&swapped.trace, c, Access::Store).per_request(),
        16.0
    );
    // Tiled: per phase a warp loads two rows of 16 words of each matrix,
    // 4 sectors, and 64 ÷ 16 = 4 phases instead of 64 steps of k.
    let tiled = matmul_tiled(&mut dev, n, 16, a, b, c).expect("tiled");
    let per_phase = 16 * 8 * 4;
    assert_eq!(
        requests(&tiled.trace, a, Access::Load),
        Requests {
            requests: per_phase,
            sectors: 4 * per_phase
        }
    );
    assert_eq!(
        requests(&tiled.trace, b, Access::Load),
        Requests {
            requests: per_phase,
            sectors: 4 * per_phase
        }
    );
    // The sectors of A fall from 16 384 to 2 048: by T ÷ 2, not by T,
    // because each tiled request moves twice the sectors.
    assert_eq!(2 * requests_per_load / (4 * per_phase), 8);
}

#[test]
fn occupancy_follows_the_formula_on_compute_capability_8_6() {
    let sm = Sm::CC_8_6;
    // (threads, registers, shared bytes) → (blocks, warps, bound): the
    // lesson's table, by hand and from the occupancy API on laptopone.
    for (t, r, s, blocks, warps, bound) in [
        (32, 10, 0, 16, 16, Limit::Blocks),
        (64, 10, 0, 16, 32, Limit::Blocks),
        (128, 10, 0, 12, 48, Limit::Warps),
        (256, 10, 0, 6, 48, Limit::Warps),
        (512, 10, 0, 3, 48, Limit::Warps),
        (1024, 10, 0, 1, 32, Limit::Warps),
        (256, 12, 24 * 1024, 4, 32, Limit::Shared),
        (256, 12, 32 * 1024, 3, 24, Limit::Shared),
        (256, 12, 48 * 1024, 2, 16, Limit::Shared),
        (256, 12, 96 * 1024, 1, 8, Limit::Shared),
        (256, 40, 0, 6, 48, Limit::Warps),
        (256, 36, 2048, 6, 48, Limit::Warps),
        (1024, 14, 4096, 1, 32, Limit::Warps),
        (256, 48, 0, 5, 40, Limit::Registers),
        (256, 64, 0, 4, 32, Limit::Registers),
        (128, 56, 0, 9, 36, Limit::Registers),
        (320, 56, 0, 3, 30, Limit::Registers),
        (128, 40, 0, 12, 48, Limit::Warps),
    ] {
        assert_eq!(
            occupancy(&sm, t, r, s),
            cuda_kernels::Occupancy {
                blocks,
                warps,
                bound
            },
            "{t} threads, {r} registers, {s} bytes"
        );
    }
}

#[test]
fn occupancy_rounds_as_the_hardware_does() {
    let sm = Sm::CC_8_6;
    // Registers rounded to the warps a multiple of 4 allows: where the API
    // on laptopone said 13 and 6, the formula without it says 14 and 7.
    for (t, r, blocks) in [
        (96, 48, 13),
        (192, 48, 6),
        (224, 48, 5),
        (352, 48, 3),
        (160, 56, 7),
        (224, 64, 4),
    ] {
        assert_eq!(
            occupancy(&sm, t, r, 0).blocks,
            blocks,
            "{t} threads, {r} registers"
        );
    }
    // A warp's registers in multiples of 256: 41 a thread is 1 312 a warp,
    // taken as 1 536, so 5 blocks of 256 and not 6.
    assert_eq!(occupancy(&sm, 256, 41, 0).blocks, 5);
    assert_eq!(occupancy(&sm, 256, 41, 0).bound, Limit::Registers);
    // The kilobyte CUDA keeps for each block: 12 KB a block is 13 KB, so 7
    // blocks of 128 and not 8 (*GPU memory: global, shared, registers*).
    let twelve = occupancy(&sm, 128, 32, 12 * 1024);
    assert_eq!((twelve.blocks, twelve.bound), (7, Limit::Shared));
    // Blocks that cannot fit at all.
    let heavy = occupancy(&sm, 1024, 65, 0);
    assert_eq!(
        (heavy.blocks, heavy.warps, heavy.bound),
        (0, 0, Limit::Registers)
    );
    assert_eq!(occupancy(&sm, 1024, 64, 0).blocks, 1);
    let big = occupancy(&sm, 32, 10, 100 * 1024);
    assert_eq!((big.blocks, big.bound), (0, Limit::Shared));
    assert_eq!(occupancy(&sm, 32, 10, 99 * 1024).blocks, 1);
    assert_eq!(
        occupancy(&sm, 1, 0, 0).blocks,
        16,
        "no registers is no limit"
    );
    // The ratio.
    assert_eq!(occupancy(&sm, 256, 48, 0).ratio(&sm), 40.0 / 48.0);
}

#[test]
fn the_guides_example_on_compute_capability_7_0() {
    // 64 warps and 32 blocks an SM; the example uses no shared memory.
    let sm = Sm {
        max_blocks: 32,
        max_warps: 64,
        ..Sm::CC_8_6
    };
    let a = occupancy(&sm, 128, 37, 0);
    assert_eq!((a.blocks, a.warps, a.ratio(&sm)), (12, 48, 0.75));
    let b = occupancy(&sm, 320, 37, 0);
    assert_eq!(
        (b.blocks, b.warps),
        (4, 40),
        "\"only four 320-thread blocks\""
    );
    // 62.5%, which the guide gives as 63%.
    assert_eq!(b.ratio(&sm), 0.625);
}

#[test]
fn tiling_divides_the_reads_by_the_tile() {
    assert_eq!(naive_reads(1024), 2_147_483_648);
    assert_eq!(tiled_reads(1024, 16), 134_217_728);
    assert_eq!(naive_reads(1024) / tiled_reads(1024, 16), 16);
    assert_eq!(tiled_reads(1024, 32), 67_108_864);
    // Padding: 37 in tiles of 16 is three phases.
    assert_eq!(tiled_reads(37, 16), 2 * 37 * 37 * 3);
    assert_eq!(tiled_reads(5, 16), 50);
    // What the executor counted for your kernels is the formula.
    for (n, t) in [(37, 16), (32, 8), (20, 4)] {
        let mut dev = Device::new();
        let (a, b) = (
            dev.upload(&values(55, n * n)),
            dev.upload(&values(56, n * n)),
        );
        let c = dev.alloc(n * n);
        let naive = matmul_naive(&mut dev, n, a, b, c).expect("naive");
        let tiled = matmul_tiled(&mut dev, n, t, a, b, c).expect("tiled");
        let loads = |s: &cuda_kernels::Stats| s.counts(a).loads + s.counts(b).loads;
        assert_eq!(loads(&naive), naive_reads(n as u64));
        assert_eq!(
            loads(&tiled),
            tiled_reads(n as u64, t as u64),
            "n = {n}, tile {t}"
        );
    }
}

#[test]
fn the_bandwidth_bound_is_bytes_over_bandwidth() {
    // SAXPY over 2²⁴ floats, 12 bytes an element, at laptopone's 192 GB/s
    // by the guide's formula: 1.048576 ms, the lesson's bound.
    let bound = bound_ms(12.0 * 16_777_216.0, 192.0);
    assert!((bound - 1.048_576).abs() < 1e-12, "{bound}");
    assert_eq!(bound_ms(1e9, 1.0), 1000.0);
}
