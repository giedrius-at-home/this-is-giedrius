//! `half update WEIGHT STEP TIMES` and `half grad GRADIENT [--scale S]`
//!
//! Half precision (IEEE binary16) and bfloat16, emulated with integer
//! operations on the bits of an f32 (`src/lib.rs`): Rust has no stable
//! 16-bit float type. `update` takes STEP away from WEIGHT, TIMES times,
//! with the weight kept in half, in bfloat16 and in f32. `grad` stores a
//! gradient in half as it is, and multiplied by a loss scale S first and
//! divided by S again in f32, as GradScaler does.

use training_lab::{Args, bf16, half, half_bits, half_value};

/// What a half holds: zero, a subnormal (fewer bits), a normal, infinity.
fn kind(x: f32) -> &'static str {
    let h = half_bits(x) & 0x7fff;
    match h {
        0 => "zero",
        0x0001..=0x03ff => "subnormal",
        0x7c00 => "infinity",
        _ => "normal",
    }
}

fn off(got: f32, want: f32) -> String {
    format!("off {:.3}%", 100.0 * ((got - want) / want).abs())
}

fn main() {
    let args = Args::read();
    let num = |i: usize| -> f32 {
        args.words
            .get(i)
            .and_then(|w| w.parse().ok())
            .expect("half update WEIGHT STEP TIMES | half grad GRADIENT [--scale S]")
    };
    // The exact result, from the numbers as typed (an f32 holds 1e-4 only
    // approximately).
    let exact = |i: usize| -> f64 { args.words[i].parse().unwrap() };
    match args.words.first().map(String::as_str) {
        Some("update") => {
            let (w, u, n) = (num(1), num(2), num(3) as u32);
            let (mut h, mut b, mut f) = (half(w), bf16(w), w);
            for _ in 0..n {
                h = half(h - half(u));
                b = bf16(b - bf16(u));
                f -= u;
            }
            let below = half_value(half_bits(w) - 1);
            println!(
                "weight {w} minus {u}, {n} times (exact {})",
                exact(1) - exact(2) * f64::from(n)
            );
            println!("  kept in half: {h}");
            println!("  kept in bf16: {b}");
            println!(
                "  kept in f32:  {f}; its half copy for the forward pass: {}",
                half(f)
            );
            println!(
                "  the half below {w} is {below}: a gap of {:e}, so a step under {:e} rounds back to {w}",
                w - below,
                (w - below) / 2.0
            );
        }
        Some("grad") => {
            let g = num(1);
            let s: f32 = args.get("scale", 1.0);
            println!(
                "gradient {g:e} in half: {:e} ({}), {}",
                half(g),
                off(half(g), g),
                kind(g)
            );
            if s != 1.0 {
                let scaled = half(g * s);
                println!(
                    "  times {s}: {scaled:e} in half, {}; divided by {s} in f32: {:e} ({})",
                    kind(g * s),
                    scaled / s,
                    off(scaled / s, g)
                );
            }
        }
        _ => panic!("half update WEIGHT STEP TIMES | half grad GRADIENT [--scale S]"),
    }
}
