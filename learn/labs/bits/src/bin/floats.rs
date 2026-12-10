//! Floats are exact about some numbers and close about the rest.
//!
//! Lesson: floats.

use std::hint::black_box;

fn main() {
    // 0.1 and 0.2 have no exact binary form, so each is stored as the
    // nearest float, and the two small errors do not cancel.
    let (a, b) = (black_box(0.1f64), black_box(0.2f64));
    let sum = a + b;
    println!("0.1 + 0.2 in f64");
    println!("  0.1        = {a:.20}");
    println!("  0.2        = {b:.20}");
    println!("  0.1 + 0.2  = {sum:.20}");
    println!("  0.3        = {:.20}", 0.3f64);
    println!("  0.1 + 0.2 == 0.3 ?  {}", sum == 0.3);
    println!("  bits of the sum  {:#018x}", sum.to_bits());
    println!("  bits of 0.3      {:#018x}", 0.3f64.to_bits());
    println!(
        "  within 1e-9 of 0.3 ?  {}   (how floats are compared)",
        (sum - 0.3).abs() < 1e-9
    );

    // An f32 has 24 bits for its digits. Up to 2^24 = 16 777 216 every
    // whole number fits. Above it, floats are 2 apart.
    let big = black_box(16_777_216.0f32);
    println!();
    println!("The end of whole numbers in f32");
    println!("  16777215.0 + 1.0 = {:.1}", (big - 1.0) + 1.0);
    println!("  16777216.0 + 1.0 = {:.1}", big + 1.0);
    println!("  16777216.0 + 2.0 = {:.1}", big + 2.0);
    println!("  16777216.0 + 3.0 = {:.1}", big + 3.0);
    let mut count = big;
    for _ in 0..1000 {
        count += black_box(1.0);
    }
    println!("  16777216.0, then + 1.0 a thousand times = {count:.1}");

    // One large number, then a thousand ones. The order of the additions
    // decides whether the ones are lost.
    let mut list = vec![1.0f32; 1001];
    list[0] = 100_000_000.0;
    let list = black_box(list);
    let forwards: f32 = list.iter().sum();
    let backwards: f32 = list.iter().rev().sum();
    println!();
    println!("The same list of f32, summed in two orders");
    println!("  the list: 100000000.0, then 1.0 a thousand times");
    println!("  forwards  (large first)  {forwards:.1}");
    println!("  backwards (small first)  {backwards:.1}");
    println!("  the true sum             100001000.0");

    // NaN ("not a number") is what 0/0 gives. It is unequal to everything,
    // itself included, and every ordering comparison with it is false.
    let zero = black_box(0.0f64);
    let nan = zero / black_box(0.0f64);
    println!();
    println!("NaN");
    println!("  0.0 / 0.0     = {nan}");
    println!("  1.0 / 0.0     = {}", 1.0 / zero);
    println!("  nan == nan    {}", nan == black_box(nan));
    println!("  nan != nan    {}", nan != black_box(nan));
    println!("  nan <  1.0    {}", nan < 1.0);
    println!("  nan >  1.0    {}", nan > 1.0);
    // "Not at least 1" is true, although "below 1" was false: with a NaN
    // the two are no longer the same question.
    let at_least_one = nan >= 1.0;
    println!("  !(nan >= 1.0) {}", !at_least_one);
    println!("  nan.is_nan()  {}", nan.is_nan());
    println!("  nan + 1.0     = {}", nan + 1.0);
    println!("  -0.0 == 0.0   {}", black_box(-0.0f64) == 0.0);
}
