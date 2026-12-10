//! Milestone 1: indices and the launch configuration.
//! `cargo test --test m1_launch`

use cuda_kernels::launch::{MAX_GRID, MAX_THREADS};
use cuda_kernels::{Dim, Launch, LaunchError, blocks_for, warp_lane};

fn d(x: usize, y: usize) -> Dim {
    Dim::new(x, y)
}

#[test]
fn awkward_sizes_get_enough_blocks_and_the_last_one_idles() {
    // (n, blocks of 256, threads the guard sends home): the sizes of
    // *Writing and launching a kernel*, one short of a block, one over.
    for (n, blocks, idle) in [
        (1, 1, 255),
        (255, 1, 1),
        (256, 1, 0),
        (257, 2, 255),
        (1000, 4, 24),
        (1_000_003, 3907, 189),
    ] {
        assert_eq!(blocks_for(n, 256), blocks, "blocks for n = {n}");
        let launch = Launch::linear(n, 256).expect("a launch");
        assert_eq!(launch.grid, d(blocks, 1), "n = {n}");
        assert_eq!(launch.block, d(256, 1));
        assert_eq!(launch.threads(), blocks * 256);
        assert_eq!(launch.idle(n, 1), idle, "idle threads for n = {n}");
    }
    assert_eq!(blocks_for(0, 256), 0);
    assert_eq!(blocks_for(1000, 1), 1000);
    assert_eq!(blocks_for(1000, 1000), 1);
    assert_eq!(blocks_for(1000, 1024), 1);
}

#[test]
fn nothing_to_do_is_an_empty_grid_not_a_launch() {
    // n = 0 gives 0 blocks, which CUDA refuses (invalid argument).
    assert_eq!(Launch::linear(0, 256), Err(LaunchError::EmptyGrid));
    assert_eq!(Launch::linear(10, 0), Err(LaunchError::EmptyBlock));
    assert_eq!(Launch::over(0, 5, d(16, 16)), Err(LaunchError::EmptyGrid));
    assert_eq!(Launch::over(5, 5, d(16, 0)), Err(LaunchError::EmptyBlock));
    assert_eq!(Launch::new(d(1, 0), d(32, 1)), Err(LaunchError::EmptyGrid));
}

#[test]
fn the_limits_are_those_of_compute_capability_8_6() {
    assert!(Launch::new(d(1, 1), d(1024, 1)).is_ok());
    assert!(Launch::new(d(1, 1), d(1, 1024)).is_ok());
    assert!(Launch::new(d(1, 1), d(32, 32)).is_ok());
    assert_eq!(
        Launch::new(d(1, 1), d(2048, 1)),
        Err(LaunchError::BlockTooLarge { block: d(2048, 1) }),
        "the lesson's launch of 2 048 threads a block"
    );
    assert_eq!(
        Launch::new(d(1, 1), d(1, 1025)),
        Err(LaunchError::BlockTooLarge { block: d(1, 1025) })
    );
    // Each side within its limit, the product not.
    assert_eq!(
        Launch::new(d(1, 1), d(32, 64)),
        Err(LaunchError::TooManyThreads { threads: 2048 })
    );
    assert_eq!(
        Launch::new(d(1, 1), d(33, 32)),
        Err(LaunchError::TooManyThreads { threads: 1056 })
    );
    assert!(Launch::new(MAX_GRID, d(1, 1)).is_ok());
    assert_eq!(
        Launch::new(d(MAX_GRID.x + 1, 1), d(1, 1)),
        Err(LaunchError::GridTooLarge {
            grid: d(2_147_483_648, 1)
        })
    );
    assert_eq!(
        Launch::new(d(1, 65_536), d(1, 1)),
        Err(LaunchError::GridTooLarge { grid: d(1, 65_536) })
    );
    // 2³¹ blocks of 256 is one block too many in x; 65 536 rows of blocks
    // one too many in y.
    assert_eq!(
        Launch::linear(256 << 31, 256),
        Err(LaunchError::GridTooLarge {
            grid: d(1 << 31, 1)
        })
    );
    assert_eq!(
        Launch::over(16, 16 * 65_536, d(16, 16)),
        Err(LaunchError::GridTooLarge { grid: d(1, 65_536) })
    );
    assert_eq!(MAX_THREADS, 1024);
}

#[test]
fn the_limits_are_checked_in_the_stated_order() {
    // EmptyBlock, EmptyGrid, BlockTooLarge, TooManyThreads, GridTooLarge.
    assert_eq!(Launch::new(d(0, 0), d(0, 5)), Err(LaunchError::EmptyBlock));
    assert_eq!(
        Launch::new(d(0, 1), d(4096, 1)),
        Err(LaunchError::EmptyGrid)
    );
    assert_eq!(
        Launch::new(d(1, 70_000), d(4096, 1)),
        Err(LaunchError::BlockTooLarge { block: d(4096, 1) })
    );
    assert_eq!(
        Launch::new(d(1, 70_000), d(64, 64)),
        Err(LaunchError::TooManyThreads { threads: 4096 })
    );
}

#[test]
fn a_two_dimensional_grid_covers_the_image_x_along_the_width() {
    // The lesson's box sum: 37 × 23 pixels in 16 × 16 blocks.
    let launch = Launch::over(37, 23, d(16, 16)).expect("a launch");
    assert_eq!(launch.grid, d(3, 2));
    assert_eq!(launch.threads(), 1536);
    assert_eq!(launch.idle(37, 23), 685);
    // A tall thin one: idle threads in both directions are counted once.
    let tall = Launch::over(17, 33, d(16, 16)).expect("a launch");
    assert_eq!(tall.grid, d(2, 3));
    assert_eq!(tall.idle(17, 33), 32 * 48 - 17 * 33);
    let exact = Launch::over(64, 64, d(16, 16)).expect("a launch");
    assert_eq!((exact.grid, exact.idle(64, 64)), (d(4, 4), 0));
    assert_eq!(
        Launch::over(1, 1, d(16, 16)).expect("a launch").idle(1, 1),
        255
    );
    // A launch made by hand that covers only part of the array: none of
    // its threads is idle.
    let short = Launch::new(d(1, 1), d(16, 1)).expect("a launch");
    assert_eq!(short.idle(100, 1), 0);
}

#[test]
fn the_global_index_is_block_times_size_plus_thread() {
    // The lesson's question: 100 × 100, 16 × 16 blocks, thread (5, 7) of
    // block (3, 2) computes row 39, column 53.
    let launch = Launch::over(100, 100, d(16, 16)).expect("a launch");
    assert_eq!(launch.global(d(3, 2), d(5, 7)), d(53, 39));
    let wide = Launch::new(d(4, 2), d(32, 8)).expect("a launch");
    assert_eq!(wide.global(d(0, 0), d(0, 0)), d(0, 0));
    assert_eq!(wide.global(d(3, 1), d(31, 7)), d(127, 15));
    assert_eq!(wide.global(d(1, 1), d(2, 3)), d(34, 11));
}

#[test]
fn a_warp_is_32_consecutive_linear_indices() {
    // 16 × 16: a warp is two rows of 16.
    assert_eq!(warp_lane(d(16, 16), d(5, 1)), (0, 21));
    assert_eq!(warp_lane(d(16, 16), d(0, 2)), (1, 0));
    assert_eq!(warp_lane(d(16, 16), d(15, 15)), (7, 31));
    // A block 48 wide: a warp may start in the middle of a row.
    assert_eq!(warp_lane(d(48, 2), d(40, 0)), (1, 8));
    assert_eq!(warp_lane(d(48, 2), d(0, 1)), (1, 16));
    assert_eq!(warp_lane(d(48, 2), d(47, 1)), (2, 31));
    assert_eq!(warp_lane(d(256, 1), d(255, 0)), (7, 31));
    assert_eq!(warp_lane(d(8, 8), d(7, 3)), (0, 31));
    assert_eq!(warp_lane(d(8, 8), d(0, 4)), (1, 0));
}

#[test]
fn a_block_takes_whole_warps() {
    let warps = |block: Dim| {
        Launch::new(d(1, 1), block)
            .expect("a launch")
            .warps_per_block()
    };
    assert_eq!(warps(d(1, 1)), 1);
    assert_eq!(warps(d(32, 1)), 1);
    assert_eq!(warps(d(48, 1)), 2);
    assert_eq!(warps(d(16, 16)), 8);
    assert_eq!(warps(d(10, 10)), 4);
    assert_eq!(warps(d(1024, 1)), 32);
    let launch = Launch::linear(1000, 48).expect("a launch");
    assert_eq!(launch.threads_per_block(), 48);
    assert_eq!(launch.grid, d(21, 1));
    assert_eq!(d(7, 3).count(), 21);
}
