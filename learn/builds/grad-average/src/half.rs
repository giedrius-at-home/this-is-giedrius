//! Given: half precision, emulated with integer operations on the bits.
//!
//! Rust has no stable 16-bit float, so an `f32` is rounded to IEEE 754
//! binary16 here as a GPU's conversion rounds it: to the nearest, ties to
//! even, with subnormals down to 2⁻²⁴ and infinity from 65 520 up. These
//! are the lab's functions; *Mixed precision and gradient accumulation*
//! works out every number they give.

/// The largest finite half, (2 − 2⁻¹⁰) × 2¹⁵.
pub const HALF_MAX: f32 = 65_504.0;

/// The smallest positive half, a subnormal: 2⁻²⁴, about 6.0 × 10⁻⁸.
pub const HALF_MIN_SUBNORMAL: f32 = 1.0 / 16_777_216.0;

/// The smallest positive normal half: 2⁻¹⁴, about 6.1 × 10⁻⁵.
pub const HALF_MIN_NORMAL: f32 = 1.0 / 16_384.0;

/// An `f32` to binary16 bits, rounded to the nearest, ties to even.
pub fn half_bits(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let man = b & 0x7f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if man != 0 { 0x200 } else { 0 };
    }
    let e = exp - 112;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = man | 0x80_0000;
        let shift = (14 - e) as u32;
        let mut q = m >> shift;
        let rem = m & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        if rem > half || (rem == half && q & 1 == 1) {
            q += 1;
        }
        return sign | q as u16;
    }
    let mut out = ((e as u32) << 10) | (man >> 13);
    let rem = man & 0x1fff;
    if rem > 0x1000 || (rem == 0x1000 && out & 1 == 1) {
        out += 1;
    }
    sign | out as u16
}

/// The value of binary16 bits, exactly, as an `f32`.
pub fn half_value(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let man = f32::from(h & 0x3ff);
    sign * match exp {
        0 => man * 2f32.powi(-24),
        0x1f if man == 0.0 => f32::INFINITY,
        0x1f => f32::NAN,
        _ => (1.0 + man / 1024.0) * 2f32.powi(exp - 15),
    }
}

/// An `f32` rounded to the nearest half: what storing it in fp16 keeps.
pub fn half(x: f32) -> f32 {
    half_value(half_bits(x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_halves_are_right() {
        assert_eq!(half_bits(1.0), 0x3c00);
        assert_eq!(half_bits(HALF_MAX), 0x7bff);
        assert_eq!(half_bits(65_520.0), 0x7c00);
        assert_eq!(half_bits(HALF_MIN_SUBNORMAL), 0x0001);
        assert_eq!(half_bits(HALF_MIN_NORMAL), 0x0400);
        assert_eq!(half_bits(2f32.powi(-25)), 0x0000);
        assert_eq!(half(2049.0), 2048.0);
        for h in 0..=0xffffu16 {
            let v = half_value(h);
            if !v.is_nan() {
                assert_eq!(half_bits(v), h, "{h:#x}");
            }
        }
    }
}
