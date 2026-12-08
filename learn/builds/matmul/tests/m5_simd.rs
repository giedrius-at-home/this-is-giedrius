//! Milestone 5: the micro-kernel written with the intrinsics of
//! `std::arch`, and chosen at run time.
//!
//! Run with `cargo test --test m5_simd`.
//!
//! A kernel can only be run where the processor has its instructions.
//! On AArch64 (an ARM server, an Apple silicon Mac) these tests run the
//! NEON kernel and can only compile the AVX2 one's signature; on x86-64
//! with AVX2 and FMA it is the other way round. A test that has no
//! kernel to run prints one line that says so, and passes. Run with
//! `-- --nocapture` to see those lines, and see the README for running
//! the other kernel.

mod common;

use std::panic::{self, AssertUnwindSafe};

use common::{Rng, SHAPES, assert_close, assert_same, integers, model_runs, random, within};
use matmul::study::Version;
use matmul::{Blocking, Kernel, MR, Matrix, NR, multiply_naive, multiply_packed};

const BLOCKINGS: [(usize, usize, usize); 7] = [
    (1, 1, 1),
    (2, 3, 5),
    (4, 4, 8),
    (3, 5, 7),
    (8, 16, 16),
    (64, 64, 64),
    (usize::MAX, usize::MAX, usize::MAX),
];

fn blocking((rows, depth, cols): (usize, usize, usize)) -> Blocking {
    Blocking { rows, depth, cols }
}

/// The two kernels written with intrinsics.
const SIMD: [Kernel; 2] = [Kernel::Neon, Kernel::Avx2Fma];

/// The kernels of `SIMD` that this processor can run. For each one it
/// cannot, a line says that `what` was not tried with it.
fn runnable(what: &str) -> Vec<Kernel> {
    SIMD.into_iter()
        .filter(|kernel| {
            let available = kernel.is_available();
            if !available {
                println!(
                    "skipped: {what} with the {} kernel, which this processor cannot run",
                    kernel.name()
                );
            }
            available
        })
        .collect()
}

/// The tile a kernel with a fused multiply-add must compute, one sum at
/// a time: each from 0.0, in the order of the steps, every step one
/// `mul_add`, which rounds once.
fn tile_fused(a: &[f64], b: &[f64]) -> [f64; MR * NR] {
    let depth = a.len() / MR;
    let mut tile = [0.0; MR * NR];
    for r in 0..MR {
        for c in 0..NR {
            let mut sum = 0.0_f64;
            for k in 0..depth {
                sum = a[k * MR + r].mul_add(b[k * NR + c], sum);
            }
            tile[r * NR + c] = sum;
        }
    }
    tile
}

/// Two micro-panels of `depth` steps, of values between −1 and 1.
fn panels(depth: usize, seed: u64) -> (Vec<f64>, Vec<f64>) {
    let mut rng = Rng::new(seed);
    let a = (0..MR * depth).map(|_| rng.unit()).collect();
    let b = (0..NR * depth).map(|_| rng.unit()).collect();
    (a, b)
}

// Which kernel.

#[test]
fn the_kernels_have_their_names() {
    assert_eq!(
        Kernel::ALL,
        [Kernel::Portable, Kernel::Neon, Kernel::Avx2Fma]
    );
    let names: Vec<&str> = Kernel::ALL.iter().map(|kernel| kernel.name()).collect();
    assert_eq!(names, ["portable", "neon", "avx2+fma"]);
}

#[test]
fn a_kernel_is_available_only_on_its_own_architecture() {
    assert!(Kernel::Portable.is_available());
    if cfg!(target_arch = "aarch64") {
        assert!(
            Kernel::Neon.is_available(),
            "every AArch64 processor that runs Rust's standard library has NEON"
        );
        assert!(!Kernel::Avx2Fma.is_available(), "AVX2 on an ARM processor");
    } else if cfg!(target_arch = "x86_64") {
        assert!(!Kernel::Neon.is_available(), "NEON on an x86 processor");
    } else {
        assert!(!Kernel::Neon.is_available() && !Kernel::Avx2Fma.is_available());
    }
}

#[cfg(target_arch = "x86_64")]
#[test]
fn the_avx2_kernel_is_available_when_the_processor_reports_avx2_and_fma() {
    let both =
        std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma");
    assert_eq!(Kernel::Avx2Fma.is_available(), both);
    if !both {
        println!("this x86-64 processor has no AVX2 with FMA: the portable kernel is its best");
    }
}

#[test]
fn the_kernel_detected_is_the_best_one_that_can_run() {
    let detected = Kernel::detect();
    assert!(
        detected.is_available(),
        "detect() chose the {} kernel, which cannot run here",
        detected.name()
    );
    let want = if Kernel::Neon.is_available() {
        Kernel::Neon
    } else if Kernel::Avx2Fma.is_available() {
        Kernel::Avx2Fma
    } else {
        Kernel::Portable
    };
    assert_eq!(detected, want);
    assert_eq!(Kernel::detect(), detected, "the same answer every time");
    println!("this processor runs the {} kernel", detected.name());
}

#[test]
fn a_kernel_that_is_not_available_refuses_to_run() {
    for kernel in SIMD {
        if kernel.is_available() {
            continue;
        }
        // The panic is caught here, so its message appears in this
        // test's output. That is expected.
        let refused = panic::catch_unwind(AssertUnwindSafe(|| {
            let mut tile = [0.0; MR * NR];
            kernel.run(&[1.0; 4], &[1.0; 8], &mut tile);
        }));
        let message = match refused {
            Ok(()) => panic!(
                "the {} kernel ran on a processor that does not have it",
                kernel.name()
            ),
            Err(payload) => payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default(),
        };
        assert!(
            message.contains("is not available"),
            "the {} kernel refused with {message:?}, which should say that it is not available",
            kernel.name()
        );

        // And so does a whole product, even an empty one.
        let refused = panic::catch_unwind(|| {
            let empty = Matrix::zeros(0, 0);
            let _ = multiply_packed(&empty, &empty, Blocking::default(), kernel);
        });
        assert!(
            refused.is_err(),
            "a product with the {} kernel must be refused here",
            kernel.name()
        );
    }
}

// The kernel itself.

#[test]
fn one_step_of_a_simd_kernel_is_a_column_times_a_row() {
    for kernel in runnable("one step") {
        let a = [1.0, 2.0, 3.0, 4.0];
        let b = [10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0];
        let mut tile = [f64::NAN; MR * NR];
        kernel.run(&a, &b, &mut tile);
        #[rustfmt::skip]
        let want = [
            10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0,
            20.0, 40.0, 60.0, 80.0, 100.0, 120.0, 140.0, 160.0,
            30.0, 60.0, 90.0, 120.0, 150.0, 180.0, 210.0, 240.0,
            40.0, 80.0, 120.0, 160.0, 200.0, 240.0, 280.0, 320.0,
        ];
        assert_eq!(
            tile,
            want,
            "the {} kernel: the tile is stored row by row",
            kernel.name()
        );
    }
}

#[test]
fn every_cell_of_the_tile_gets_its_own_row_and_column() {
    // Row r of A's panel holds 1 in step r and 0 elsewhere, so the tile
    // is rows 0 to 3 of B's panel: each cell has a value of its own,
    // and a row, a column or a lane in the wrong place shows.
    for kernel in runnable("the place of every cell") {
        let mut a = [0.0; MR * MR];
        for r in 0..MR {
            a[r * MR + r] = 1.0;
        }
        let b: Vec<f64> = (0..MR * NR).map(|at| (at + 1) as f64).collect();
        let mut tile = [0.0; MR * NR];
        kernel.run(&a, &b, &mut tile);
        assert_eq!(tile.as_slice(), b, "the {} kernel", kernel.name());
    }
}

#[test]
fn a_simd_kernel_overwrites_the_tile() {
    for kernel in runnable("overwriting the tile") {
        let (a, b) = panels(3, 1);
        let mut tile = [1e300; MR * NR];
        kernel.run(&a, &b, &mut tile);
        assert_eq!(tile, tile_fused(&a, &b), "the {} kernel", kernel.name());
        let mut tile = [5.0; MR * NR];
        kernel.run(&[], &[], &mut tile);
        assert_eq!(
            tile,
            [0.0; MR * NR],
            "the {} kernel with no steps",
            kernel.name()
        );
    }
}

#[test]
fn a_simd_kernel_is_one_fused_multiply_add_a_step_in_order() {
    for kernel in runnable("the fused sums") {
        for depth in [1, 2, 3, 4, 5, 8, 31, 64, 257] {
            let (a, b) = panels(depth, depth as u64);
            let mut tile = [0.0; MR * NR];
            kernel.run(&a, &b, &mut tile);
            let want = tile_fused(&a, &b);
            for at in 0..MR * NR {
                assert!(
                    tile[at] == want[at],
                    "the {} kernel, {depth} steps: row {}, column {} of the tile is {:?}, and \
                     the sum of fused multiply-adds taken in order is {:?}",
                    kernel.name(),
                    at / NR,
                    at % NR,
                    tile[at],
                    want[at]
                );
            }
        }
    }
}

#[test]
fn fusing_shows_in_the_last_bits() {
    // (1 + 2⁻³⁰)² is 1 + 2⁻²⁹ + 2⁻⁶⁰. Rounded to an f64 the last term
    // is lost, so multiplying, rounding and then subtracting 1 + 2⁻²⁹
    // leaves 0. A fused multiply-add rounds once, at the end, and
    // leaves 2⁻⁶⁰.
    let x = 1.0 + 2.0_f64.powi(-30);
    let y = -(1.0 + 2.0_f64.powi(-29));
    // Step 0 puts y into every sum (1 · y), and step 1 adds x · x.
    let a = [1.0, 1.0, 1.0, 1.0, x, x, x, x];
    let mut b = [y; 2 * NR];
    b[NR..].fill(x);

    let mut tile = [f64::NAN; MR * NR];
    Kernel::Portable.run(&a, &b, &mut tile);
    assert_eq!(
        tile,
        [0.0; MR * NR],
        "the portable kernel rounds the product before it adds"
    );
    for kernel in runnable("the last bits of a fused sum") {
        kernel.run(&a, &b, &mut tile);
        assert_eq!(
            tile,
            [2.0_f64.powi(-60); MR * NR],
            "the {} kernel must fuse the multiply and the add",
            kernel.name()
        );
    }
}

#[test]
fn a_simd_kernel_checks_its_panels_as_the_portable_one_does() {
    for kernel in runnable("the check of the panels") {
        for (a_len, b_len) in [(5, 8), (4, 9), (12, 16), (0, 8), (4, 0)] {
            let (a, b) = (vec![1.0; a_len], vec![1.0; b_len]);
            // The panic is caught here, so its message appears in this
            // test's output. That is expected.
            let refused = panic::catch_unwind(AssertUnwindSafe(|| {
                let mut tile = [0.0; MR * NR];
                kernel.run(&a, &b, &mut tile);
            }));
            assert!(
                refused.is_err(),
                "the {} kernel took {a_len} values of A and {b_len} of B, which do not fit: \
                 a safe function may not read past a slice",
                kernel.name()
            );
        }
    }
}

// The product on a SIMD kernel.

#[test]
fn every_blocking_gives_the_sum_of_its_fused_runs_exactly() {
    within(120, "the product on a SIMD kernel", || {
        for kernel in runnable("the product of every shape") {
            for (seed, &(m, p, n)) in SHAPES.iter().enumerate() {
                let seed = seed as u64 + 1;
                let (a, b) = (random(m, p, seed), random(p, n, seed + 100));
                for sizes in BLOCKINGS {
                    let got = multiply_packed(&a, &b, blocking(sizes), kernel).unwrap();
                    assert_same(
                        &got,
                        &model_runs(&a, &b, sizes.1, true),
                        &format!(
                            "{m} × {p} times {p} × {n}, blocks of {sizes:?}, the {} kernel",
                            kernel.name()
                        ),
                    );
                }
            }
        }
    });
}

#[test]
fn the_result_is_within_rounding_of_the_formula() {
    within(60, "the product on the detected kernel", || {
        let kernel = Kernel::detect();
        for &(m, p, n) in SHAPES {
            let (a, b) = (random(m, p, 5), random(p, n, 6));
            for sizes in BLOCKINGS {
                let got = multiply_packed(&a, &b, blocking(sizes), kernel).unwrap();
                assert_close(
                    &got,
                    &a,
                    &b,
                    &format!(
                        "{m} × {p} times {p} × {n}, blocks of {sizes:?}, the {} kernel",
                        kernel.name()
                    ),
                );
            }
        }
    });
}

#[test]
fn whole_numbers_come_out_exactly_on_every_kernel() {
    within(60, "the product of whole numbers on every kernel", || {
        for kernel in Kernel::ALL {
            if !kernel.is_available() {
                continue;
            }
            for &(m, p, n) in SHAPES {
                let (a, b) = (integers(m, p, 7), integers(p, n, 8));
                let want = multiply_naive(&a, &b).unwrap();
                for sizes in BLOCKINGS {
                    let got = multiply_packed(&a, &b, blocking(sizes), kernel).unwrap();
                    assert_same(
                        &got,
                        &want,
                        &format!(
                            "{m} × {p} times {p} × {n}, blocks of {sizes:?}, the {} kernel",
                            kernel.name()
                        ),
                    );
                }
            }
        }
    });
}

#[test]
fn the_simd_version_of_the_study_runs_the_detected_kernel() {
    within(60, "the study's simd version", || {
        let (a, b) = (random(6, 9, 3), random(9, 5, 4));
        assert_same(
            &Version::Simd.multiply(&a, &b, 1).unwrap(),
            &multiply_packed(&a, &b, Blocking::default(), Kernel::detect()).unwrap(),
            "Version::Simd",
        );
    });
}
