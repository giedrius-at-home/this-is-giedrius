//! A complex amplitude: two `f64`, 16 bytes.
//!
//! An amplitude is a length and an angle; written out it is a real part
//! and an imaginary part, `re + i·im`, and that is how it is stored. The
//! standard library has no complex type, so this is the first thing you
//! write.
//!
//! The arithmetic is fixed to the operation, because the tests of the
//! parallel milestone compare amplitudes bit for bit, and two orders of
//! the same sum can differ in their last bit. Each method's
//! documentation gives the exact expression; write it that way.

use std::ops::{Add, Mul, Neg, Sub};

/// A complex number `re + i·im`: two `f64`, 16 bytes, no padding.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct C {
    /// The real part.
    pub re: f64,
    /// The imaginary part.
    pub im: f64,
}

impl C {
    /// 0.
    pub const ZERO: C = C { re: 0.0, im: 0.0 };
    /// 1.
    pub const ONE: C = C { re: 1.0, im: 0.0 };
    /// i, the square root of −1.
    pub const I: C = C { re: 0.0, im: 1.0 };

    /// `re + i·im`.
    pub fn new(re: f64, im: f64) -> C {
        C { re, im }
    }

    /// e^(iφ), a turn by `phi` radians: `(cos φ, sin φ)`, length 1.
    pub fn cis(phi: f64) -> C {
        C {
            re: phi.cos(),
            im: phi.sin(),
        }
    }

    /// The conjugate, `re − i·im`: the same length, the angle turned to
    /// minus itself.
    pub fn conj(self) -> C {
        C {
            re: self.re,
            im: -self.im,
        }
    }

    /// The squared length, `re * re + im * im`, in that order: the
    /// probability of an amplitude.
    pub fn norm_sqr(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    /// The length, the square root of [`C::norm_sqr`].
    pub fn abs(self) -> f64 {
        self.norm_sqr().sqrt()
    }

    /// Both parts multiplied by the real number `k`.
    pub fn scale(self, k: f64) -> C {
        C {
            re: self.re * k,
            im: self.im * k,
        }
    }
}

/// `(a.re + b.re, a.im + b.im)`.
impl Add for C {
    type Output = C;

    fn add(self, other: C) -> C {
        C {
            re: self.re + other.re,
            im: self.im + other.im,
        }
    }
}

/// `(a.re − b.re, a.im − b.im)`.
impl Sub for C {
    type Output = C;

    fn sub(self, other: C) -> C {
        C {
            re: self.re - other.re,
            im: self.im - other.im,
        }
    }
}

/// `(a.re * b.re − a.im * b.im, a.re * b.im + a.im * b.re)`, each part in
/// exactly that order.
impl Mul for C {
    type Output = C;

    fn mul(self, other: C) -> C {
        C {
            re: self.re * other.re - self.im * other.im,
            im: self.re * other.im + self.im * other.re,
        }
    }
}

/// `(−re, −im)`.
impl Neg for C {
    type Output = C;

    fn neg(self) -> C {
        C {
            re: -self.re,
            im: -self.im,
        }
    }
}
