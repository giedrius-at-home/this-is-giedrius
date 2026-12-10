//! GIVEN: a digest of a file, to compare the two ends of a transfer. You do
//! not write this module.
//!
//! FNV-1a in 64 bits: start from the offset basis, and for each byte XOR
//! it in, then multiply by the FNV prime. It catches any changed, missing
//! or extra byte a transport bug produces, and it is short enough to read.
//! It is not a cryptographic hash: to compare files against a person who
//! might tamper with them, use `sha256sum` on both ends.

/// FNV-1a's 64-bit offset basis and prime.
const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

/// The FNV-1a 64 digest of `bytes`.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(BASIS, |h, &b| (h ^ u64::from(b)).wrapping_mul(PRIME))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_byte_counts_and_its_place_too() {
        assert_eq!(fnv1a64(b""), BASIS);
        let a = fnv1a64(b"reliable");
        assert_ne!(a, fnv1a64(b"reliablf"));
        assert_ne!(a, fnv1a64(b"reliabl"));
        assert_ne!(a, fnv1a64(b"reliable\0"));
        assert_ne!(fnv1a64(b"ab"), fnv1a64(b"ba"));
        assert_eq!(a, fnv1a64(b"reliable"));
    }
}
