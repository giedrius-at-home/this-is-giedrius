//! Helpers the milestone tests share.

#![allow(dead_code)]

use hwdoc::faults::Fault;
use hwdoc::fleet::{Fleet, Server};

/// A valid 64-bit entry point of `length` bytes (at least 18h) for a
/// table of `table_len` bytes, its checksum over all `length` bytes. The
/// bytes past 18h are filled with 5Ah, so that a checksum over a fixed
/// 18h bytes does not come out zero.
pub fn entry_point(length: u8, table_len: u32) -> Vec<u8> {
    let mut e = vec![0u8; usize::from(length)];
    e[0..5].copy_from_slice(b"_SM3_");
    e[6] = length;
    e[7] = 3;
    e[8] = 10;
    e[0x0A] = 1;
    e[0x0C..0x10].copy_from_slice(&table_len.to_le_bytes());
    e[0x10..0x18].copy_from_slice(&0x7FBA_F000u64.to_le_bytes());
    for b in e.iter_mut().skip(0x18) {
        *b = 0x5A;
    }
    let sum = e.iter().fold(0u8, |s, b| s.wrapping_add(*b));
    e[5] = 0u8.wrapping_sub(sum);
    e
}

/// The end-of-table structure.
pub fn end_of_table(handle: u16) -> Vec<u8> {
    hwdoc::fleet::structure(127, handle, &[], &[])
}

/// A formatted area (after the 4-byte header) of `length` bytes in all,
/// header included, with `fields` set at their specification offsets.
pub fn formatted(length: usize, fields: &[(usize, &[u8])]) -> Vec<u8> {
    let mut f = vec![0u8; length - 4];
    for (offset, bytes) in fields {
        f[offset - 4..offset - 4 + bytes.len()].copy_from_slice(bytes);
    }
    f
}

/// The first server of the first fleet in `seeds` with a planted fault
/// `want` accepts, with the fault.
pub fn find_fault(
    seeds: std::ops::Range<u64>,
    want: impl Fn(&Fault) -> bool,
) -> Option<(Fleet, usize, Fault)> {
    for seed in seeds {
        let fleet = Fleet::generate(seed);
        let found = fleet
            .planted()
            .iter()
            .find(|p| want(&p.fault))
            .map(|p| (p.server, p.fault.clone()));
        if let Some((server, fault)) = found {
            return Some((fleet, server, fault));
        }
    }
    None
}

/// A healthy server: the first of a fleet with no fault planted.
pub fn healthy(seed: u64) -> Server {
    Fleet::healthy(seed).servers[0].clone()
}

/// A kernel log line at `at` seconds.
pub fn log_line(at: f64, text: &str) -> String {
    let micros = (at * 1e6).round() as u64;
    format!(
        "[{:>5}.{:06}] {text}\n",
        micros / 1_000_000,
        micros % 1_000_000
    )
}
