//! Milestone 4: the convolution with its border, direct and tiled.
//! `cargo test --test m4_conv`

mod common;

use common::{bits, values, within};
use cuda_kernels::{
    Border, Buf, Conv2d, Conv2dTiled, Device, Dim, Kernel, KernelError, Launch, Stats, conv2d,
    conv2d_tiled,
};

/// The specification as a loop: output (x, y) sums, for fy then fx, the
/// weight times the pixel at (x + fx − r, y + fy − r), which outside the
/// image is 0.0 or the nearest pixel.
fn plain(w: usize, h: usize, r: usize, border: Border, input: &[f32], filter: &[f32]) -> Vec<f32> {
    let k = 2 * r + 1;
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0.0_f32;
            for fy in 0..k {
                for fx in 0..k {
                    let sx = x as isize + fx as isize - r as isize;
                    let sy = y as isize + fy as isize - r as isize;
                    let inside = (0..w as isize).contains(&sx) && (0..h as isize).contains(&sy);
                    let pixel = match border {
                        Border::Zero if !inside => 0.0,
                        _ => {
                            let cx = sx.clamp(0, w as isize - 1) as usize;
                            let cy = sy.clamp(0, h as isize - 1) as usize;
                            input[cy * w + cx]
                        }
                    };
                    sum += filter[fy * k + fx] * pixel;
                }
            }
            out.push(sum);
        }
    }
    out
}

/// The image's pixels within `r` of (x, y)'s window that lie inside it:
/// the pixel loads of one output pixel with the zero border.
fn inside(w: usize, h: usize, r: usize, x: usize, y: usize) -> u64 {
    let span = |c: usize, len: usize| (c + r + 1).min(len) - c.saturating_sub(r);
    (span(x, w) * span(y, h)) as u64
}

struct Run {
    result: Result<Stats, KernelError>,
    got: Vec<f32>,
    want: Vec<f32>,
}

/// Runs the direct (tile 0) or the tiled convolution on an image from the
/// generator; buffers 0, 1 and 2 are the input, the filter and the output.
fn run(w: usize, h: usize, r: usize, border: Border, tile: usize) -> Run {
    within("a convolution", move || {
        let k = 2 * r + 1;
        let (input, filter) = (values(30, w * h), values(31, k * k));
        let mut dev = Device::new();
        let (i, f, o) = (dev.upload(&input), dev.upload(&filter), dev.alloc(w * h));
        let result = if tile == 0 {
            conv2d(
                &mut dev,
                Conv2d {
                    width: w,
                    height: h,
                    radius: r,
                    border,
                    input: i,
                    filter: f,
                    output: o,
                },
            )
        } else {
            conv2d_tiled(
                &mut dev,
                Conv2dTiled {
                    width: w,
                    height: h,
                    radius: r,
                    border,
                    tile,
                    input: i,
                    filter: f,
                    output: o,
                },
            )
        };
        Run {
            result,
            got: dev.download(o),
            want: plain(w, h, r, border, &input, &filter),
        }
    })
}

const SIZES: [(usize, usize, usize); 6] = [
    (37, 23, 1),
    (37, 23, 2),
    (1, 1, 1),
    (16, 16, 0),
    (5, 40, 3),
    (2, 2, 3),
];

#[test]
fn the_direct_kernel_equals_the_specification_to_the_bit() {
    for (w, h, r) in SIZES {
        for border in [Border::Zero, Border::Clamp] {
            let run = run(w, h, r, border, 0);
            assert!(
                run.result.is_ok(),
                "{w} × {h}, r = {r}, {border:?}: {:?}",
                run.result
            );
            assert_eq!(
                bits(&run.got),
                bits(&run.want),
                "{w} × {h}, r = {r}, {border:?}"
            );
        }
    }
}

#[test]
fn the_tiled_kernel_equals_the_specification_to_the_bit() {
    for (w, h, r) in SIZES {
        for border in [Border::Zero, Border::Clamp] {
            for tile in [4, 8, 16] {
                let run = run(w, h, r, border, tile);
                assert!(
                    run.result.is_ok(),
                    "{w} × {h}, r = {r}, {border:?}, tile {tile}: {:?}",
                    run.result
                );
                assert_eq!(
                    bits(&run.got),
                    bits(&run.want),
                    "{w} × {h}, r = {r}, {border:?}, tile {tile}"
                );
            }
        }
    }
}

#[test]
fn the_border_decides_the_edges() {
    // A 4 × 3 image of ones and a 3 × 3 filter of ones: with zeros outside,
    // a corner sees 4 pixels and an edge 6; clamped, every pixel sees 9.
    let mut dev = Device::new();
    let input = dev.upload(&[1.0; 12]);
    let filter = dev.upload(&[1.0; 9]);
    let output = dev.alloc(12);
    let conv = |border| Conv2d {
        width: 4,
        height: 3,
        radius: 1,
        border,
        input,
        filter,
        output,
    };
    conv2d(&mut dev, conv(Border::Zero)).expect("zero border");
    assert_eq!(
        dev.download(output),
        [4.0, 6.0, 6.0, 4.0, 6.0, 9.0, 9.0, 6.0, 4.0, 6.0, 6.0, 4.0]
    );
    conv2d(&mut dev, conv(Border::Clamp)).expect("clamped border");
    assert_eq!(dev.download(output), [9.0; 12]);
    // The filter is not flipped: a filter that picks the pixel to the
    // right (fx = 2) moves the image one place left.
    let ramp = dev.upload(&(0..12).map(|v| v as f32).collect::<Vec<_>>());
    let right = dev.upload(&[0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    for (border, last) in [(Border::Zero, 0.0), (Border::Clamp, 3.0)] {
        let shift = Conv2d {
            width: 4,
            height: 3,
            radius: 1,
            border,
            input: ramp,
            filter: right,
            output,
        };
        conv2d(&mut dev, shift).expect("a shift");
        assert_eq!(
            dev.download(output)[..4],
            [1.0, 2.0, 3.0, last],
            "{border:?}"
        );
    }
}

#[test]
fn the_direct_kernel_reads_what_its_window_covers() {
    let (w, h, r) = (37, 23, 2);
    let k = (2 * r + 1) as u64;
    let pixels = (w * h) as u64;
    let zero = run(w, h, r, Border::Zero, 0).result.expect("runs");
    let window: u64 = (0..h)
        .flat_map(|y| (0..w).map(move |x| inside(w, h, r, x, y)))
        .sum();
    assert_eq!(
        zero.counts(Buf(0)).loads,
        window,
        "no load for a zero outside"
    );
    assert_eq!(
        zero.counts(Buf(1)).loads,
        pixels * k * k,
        "every weight, every pixel"
    );
    assert_eq!(zero.counts(Buf(2)).stores, pixels);
    let clamp = run(w, h, r, Border::Clamp, 0).result.expect("runs");
    assert_eq!(clamp.counts(Buf(0)).loads, pixels * k * k);
    assert_eq!(clamp.barriers, 0);
}

#[test]
fn the_tiled_kernel_reads_each_tile_and_its_halo_once() {
    let (w, h, r, tile) = (37, 23, 2, 16);
    let side = tile + 2 * r;
    let blocks = 3 * 2;
    let pixels = (w * h) as u64;
    let clamp = run(w, h, r, Border::Clamp, tile).result.expect("runs");
    assert_eq!(clamp.counts(Buf(0)).loads, (blocks * side * side) as u64);
    assert_eq!(clamp.shared.stores, (blocks * side * side) as u64);
    assert_eq!(clamp.shared.loads, pixels * 25);
    assert_eq!(clamp.counts(Buf(1)).loads, pixels * 25);
    assert_eq!(clamp.barriers, blocks, "one barrier a block");
    // With zeros outside, only the tile's pixels inside the image.
    let zero = run(w, h, r, Border::Zero, tile).result.expect("runs");
    let mut inside_tiles = 0;
    for by in 0..2 {
        for bx in 0..3 {
            for sy in 0..side {
                for sx in 0..side {
                    let x = (bx * tile + sx) as isize - r as isize;
                    let y = (by * tile + sy) as isize - r as isize;
                    if (0..w as isize).contains(&x) && (0..h as isize).contains(&y) {
                        inside_tiles += 1;
                    }
                }
            }
        }
    }
    assert_eq!(zero.counts(Buf(0)).loads, inside_tiles);
    assert_eq!(zero.shared.stores, (blocks * side * side) as u64);
    let tiled = Conv2dTiled {
        width: w,
        height: h,
        radius: r,
        border: Border::Zero,
        tile,
        input: Buf(0),
        filter: Buf(1),
        output: Buf(2),
    };
    assert_eq!(tiled.shared_words(), 400);
}

#[test]
fn a_tile_with_more_halo_than_threads_is_copied_whole() {
    // Tiles of 4 with a radius of 3: 100 words of halo for 16 threads to
    // copy, more than six words each.
    let run = run(19, 11, 3, Border::Clamp, 4);
    let stats = run.result.expect("runs");
    assert_eq!(bits(&run.got), bits(&run.want));
    assert_eq!(stats.shared.stores, (5 * 3 * 10 * 10) as u64);
}

#[test]
fn every_thread_reaches_the_tiles_barrier() {
    // Threads past the image's edge copy their share of the halo and wait
    // with the others; a launch that ends them early is caught, here with
    // a block of 16 × 16 over a 20 × 20 image.
    let run = run(20, 20, 1, Border::Zero, 16);
    assert!(run.result.is_ok(), "{:?}", run.result);
    assert_eq!(bits(&run.got), bits(&run.want));
    let launch = Launch::over(20, 20, Dim::new(16, 16)).expect("a launch");
    assert_eq!(launch.idle(20, 20), 4 * 256 - 400);
}
