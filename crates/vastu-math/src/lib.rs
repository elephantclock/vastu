//! Transcendental math that gives the same bits on Linux, macOS and Windows.
//!
//! `f64::sin` and friends call the platform C library (glibc, Apple libm, the MSVC CRT), and those
//! differ in the last bit. Anything that can reach a build output or its hash must call these
//! functions instead, which run the pure-Rust `libm` crate. `clippy.toml` bans the std methods.
//! `sqrt`, `floor`, `abs`, `min`, `max`, `mul`, `div` are exactly rounded by IEEE 754 and stay std.

mod sealed {
    pub trait Sealed {}
    impl Sealed for f32 {}
    impl Sealed for f64 {}
}

/// `f32` or `f64`; the operations forward to the matching `libm` function.
pub trait Real: sealed::Sealed + Copy {
    #[doc(hidden)]
    fn sin(self) -> Self;
    #[doc(hidden)]
    fn cos(self) -> Self;
    #[doc(hidden)]
    fn sin_cos(self) -> (Self, Self);
    #[doc(hidden)]
    fn tan(self) -> Self;
    #[doc(hidden)]
    fn asin(self) -> Self;
    #[doc(hidden)]
    fn acos(self) -> Self;
    #[doc(hidden)]
    fn atan2(self, x: Self) -> Self;
    #[doc(hidden)]
    fn exp(self) -> Self;
    #[doc(hidden)]
    fn log10(self) -> Self;
    #[doc(hidden)]
    fn powf(self, y: Self) -> Self;
    #[doc(hidden)]
    fn cbrt(self) -> Self;
    #[doc(hidden)]
    fn hypot(self, y: Self) -> Self;
}

macro_rules! real {
    ($t:ty, $sin:ident, $cos:ident, $sincos:ident, $tan:ident, $asin:ident, $acos:ident,
     $atan2:ident, $exp:ident, $log10:ident, $pow:ident, $cbrt:ident, $hypot:ident) => {
        impl Real for $t {
            fn sin(self) -> Self {
                libm::$sin(self)
            }
            fn cos(self) -> Self {
                libm::$cos(self)
            }
            fn sin_cos(self) -> (Self, Self) {
                (libm::$sin(self), libm::$cos(self))
            }
            fn tan(self) -> Self {
                libm::$tan(self)
            }
            fn asin(self) -> Self {
                libm::$asin(self)
            }
            fn acos(self) -> Self {
                libm::$acos(self)
            }
            fn atan2(self, x: Self) -> Self {
                libm::$atan2(self, x)
            }
            fn exp(self) -> Self {
                libm::$exp(self)
            }
            fn log10(self) -> Self {
                libm::$log10(self)
            }
            fn powf(self, y: Self) -> Self {
                libm::$pow(self, y)
            }
            fn cbrt(self) -> Self {
                libm::$cbrt(self)
            }
            fn hypot(self, y: Self) -> Self {
                libm::$hypot(self, y)
            }
        }
    };
}
real!(
    f64, sin, cos, sincos, tan, asin, acos, atan2, exp, log10, pow, cbrt, hypot
);
real!(
    f32, sinf, cosf, sincosf, tanf, asinf, acosf, atan2f, expf, log10f, powf, cbrtf, hypotf
);

/// Sine of an angle in radians.
pub fn sin<T: Real>(x: T) -> T {
    x.sin()
}
/// Cosine of an angle in radians.
pub fn cos<T: Real>(x: T) -> T {
    x.cos()
}
/// `(sin x, cos x)`.
pub fn sin_cos<T: Real>(x: T) -> (T, T) {
    x.sin_cos()
}
/// Tangent of an angle in radians.
pub fn tan<T: Real>(x: T) -> T {
    x.tan()
}
/// Arc sine in radians.
pub fn asin<T: Real>(x: T) -> T {
    x.asin()
}
/// Arc cosine in radians.
pub fn acos<T: Real>(x: T) -> T {
    x.acos()
}
/// Four-quadrant arc tangent of `y / x`.
pub fn atan2<T: Real>(y: T, x: T) -> T {
    y.atan2(x)
}
/// `e` raised to `x`.
pub fn exp<T: Real>(x: T) -> T {
    x.exp()
}
/// Base-10 logarithm.
pub fn log10<T: Real>(x: T) -> T {
    x.log10()
}
/// `x` raised to a real power.
pub fn powf<T: Real>(x: T, y: T) -> T {
    x.powf(y)
}
/// Cube root.
pub fn cbrt<T: Real>(x: T) -> T {
    x.cbrt()
}
/// `sqrt(x*x + y*y)` without undue overflow.
pub fn hypot<T: Real>(x: T, y: T) -> T {
    x.hypot(y)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pinned bits: a libm change or a std fallback that moves a last bit fails here on every OS.
    #[test]
    fn known_bits() {
        assert_eq!(sin(1.0_f64).to_bits(), 0x3FEAED548F090CEE);
        assert_eq!(cos(1.0_f64).to_bits(), 0x3FE14A280FB5068C);
        assert_eq!(atan2(1.0_f64, 2.0).to_bits(), 0x3FDDAC670561BB4F);
        assert_eq!(powf(2.0_f64, 0.5).to_bits(), 2.0_f64.sqrt().to_bits());
        let (s, c) = sin_cos(0.5_f32);
        assert_eq!((s.to_bits(), c.to_bits()), (0x3EF57744, 0x3F60A940));
    }
}
