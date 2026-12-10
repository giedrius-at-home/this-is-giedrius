//! What the three programs share: the port, a fixed generator, the
//! latency histogram's bounds, and reading `--name value` arguments.

/// The port `serve` listens on and `load` sends to, unless `--port` says.
pub const PORT: u16 = 28471;

/// The upper bounds of the latency histogram, in seconds; `+Inf` follows.
/// 0.2 is one of them, so "answered within 200 ms" can be counted exactly.
pub const BOUNDS: [f64; 12] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.15, 0.2, 0.3, 0.5, 1.0, 2.5, 5.0,
];

/// SplitMix64: a fixed generator, so one seed gives the same numbers on
/// every machine.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// A number in [0, 1).
    pub fn uniform(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A draw from the exponential distribution with mean `mean`.
    pub fn exponential(&mut self, mean: f64) -> f64 {
        -mean * (1.0 - self.uniform()).ln()
    }

    /// A whole number below `n`.
    pub fn below(&mut self, n: u32) -> u32 {
        (self.uniform() * f64::from(n)) as u32
    }
}

/// The value after `--name` in `args`, or `default` when it is absent.
pub fn arg<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> T {
    let Some(at) = args.iter().position(|a| a == name) else {
        return default;
    };
    match args.get(at + 1).and_then(|v| v.parse().ok()) {
        Some(value) => value,
        None => {
            eprintln!("{name} needs a value");
            std::process::exit(2);
        }
    }
}

/// Whether `--name` is among `args`.
pub fn flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}
