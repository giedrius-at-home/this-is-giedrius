//! `hist [--data spread|one] [--runs R]`
//!
//! A histogram of 2^20 elements into 64 bins, counted by two "blocks", each a
//! real thread with half the data, started together. Plain (a load, then a
//! store) R times, then the two repairs: atomic additions, and private counts
//! merged once a block.

use gpus_lab::{Args, BINS, Mode, bins, histogram};

fn main() {
    let args = Args::read();
    let one = args.get("data", String::from("spread")) == "one";
    let runs = args.get("runs", 3usize);
    let n = 1 << 20;
    let data = bins(n, one);
    let mut truth = vec![0u32; BINS];
    for &b in &data {
        truth[b] += 1;
    }
    println!(
        "{n} elements, {BINS} bins, {}, 2 threads",
        if one {
            "data all in bin 0"
        } else {
            "data spread over the bins"
        }
    );
    let modes = std::iter::repeat_n(Mode::Plain, runs).chain([Mode::Atomic, Mode::Private]);
    for mode in modes {
        let (h, adds) = histogram(&data, mode);
        let counted: u64 = h.iter().map(|&c| u64::from(c)).sum();
        let wrong = h.iter().zip(&truth).filter(|(a, b)| a != b).count();
        println!(
            "  {:8} counted {counted:>7} of {n}, {wrong:>2} of {BINS} bins wrong, atomic adds to the shared counts: {adds}",
            format!("{mode:?}").to_lowercase()
        );
    }
}
