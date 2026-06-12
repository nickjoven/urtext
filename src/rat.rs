//! Exact rational arithmetic — the F3 floor for numbers (COURSE.md Unit 3).
//!
//! Refuse-to-round is law: no `f64` is ever constructed. A decimal `"0.6842"`
//! parses to the exact rational `6842/10000` reduced to `3421/5000`; scientific
//! `"2.06e-5"` to `206/10000000` reduced; a ratio `"13/19"` to `13/19`. The
//! mechanism is integer-only: digits accumulate into an `i128` mantissa while a
//! base-10 scale counts fractional places, and the value is `mantissa / 10^scale`
//! reduced by gcd.
//!
//! This module is self-contained: it does not depend on canon.d (an upward
//! layer) or any external crate. canon.d has its own `Rat`; this is a parallel
//! implementation, not a shared one.

use std::fmt;

/// A rational number in lowest terms with a positive denominator.
///
/// Backed by `i128`. Invariants, established at construction and preserved by
/// every operation: `den > 0`, `gcd(|num|, den) == 1`. Equality is therefore
/// structural — `2/6` and `1/3` are the same value and the same `Rat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rat {
    num: i128,
    den: i128,
}

/// Failure to construct or parse a `Rat`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RatError {
    /// Denominator was zero.
    ZeroDenominator,
    /// A value did not fit in `i128` (digit overflow, or exponent too large).
    Overflow,
    /// The text was not a recognized exact-rational form.
    Malformed,
}

impl fmt::Display for RatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RatError::ZeroDenominator => write!(f, "denominator is zero"),
            RatError::Overflow => write!(f, "value does not fit in i128"),
            RatError::Malformed => write!(f, "not an exact-rational form"),
        }
    }
}

impl std::error::Error for RatError {}

impl Rat {
    /// Construct from a numerator and denominator, reduced to lowest terms with
    /// a positive denominator. Errors on a zero denominator. Overflow is
    /// possible only at `i128::MIN`, which has no positive negation; that case
    /// returns `Overflow`.
    pub fn new(num: i128, den: i128) -> Result<Rat, RatError> {
        if den == 0 {
            return Err(RatError::ZeroDenominator);
        }
        // Normalize sign so den > 0. The only un-negatable values are the MINs.
        let (mut num, mut den) = (num, den);
        if den < 0 {
            num = num.checked_neg().ok_or(RatError::Overflow)?;
            den = den.checked_neg().ok_or(RatError::Overflow)?;
        }
        let g = gcd(num.unsigned_abs(), den.unsigned_abs());
        if g > 1 {
            // g divides both; the quotients fit (they are smaller in magnitude).
            num /= g as i128;
            den /= g as i128;
        }
        Ok(Rat { num, den })
    }

    /// An integer as a rational `n/1`.
    pub fn from_int(n: i128) -> Rat {
        Rat { num: n, den: 1 }
    }

    /// The reduced numerator (sign lives here).
    pub fn numerator(&self) -> i128 {
        self.num
    }

    /// The reduced denominator, always positive.
    pub fn denominator(&self) -> i128 {
        self.den
    }

    /// True when the denominator is 1.
    pub fn is_integer(&self) -> bool {
        self.den == 1
    }

    /// Canonical string. Always `num/den`, including `n/1` for integers, to
    /// match canon.d's `Rat` spelling for cross-layer consistency (there is no
    /// code dependency, only an agreed format).
    pub fn reduced_string(&self) -> String {
        format!("{}/{}", self.num, self.den)
    }

    /// Parse an exact-rational form. Accepts:
    /// - integer: `"42"`, `"-7"`
    /// - decimal: `"0.5"`, `"-0.6842"` (exact, via base-10 scale)
    /// - scientific: `"2.06e-5"`, `"1.5E3"` (exact; exponent shifts the scale)
    /// - ratio: `"13/19"`, where each side is any of the above
    ///
    /// Returns `Malformed` for unrecognized text, `Overflow` when the exact
    /// value exceeds `i128`, `ZeroDenominator` for a zero divisor.
    pub fn parse(s: &str) -> Result<Rat, RatError> {
        let s = s.trim();
        if let Some(slash) = s.find('/') {
            let n = Rat::parse_scalar(&s[..slash])?;
            let d = Rat::parse_scalar(&s[slash + 1..])?;
            // n/d where each is itself rational: (n.num/n.den) / (d.num/d.den)
            // = (n.num * d.den) / (n.den * d.num).
            let num = n.num.checked_mul(d.den).ok_or(RatError::Overflow)?;
            let den = n.den.checked_mul(d.num).ok_or(RatError::Overflow)?;
            return Rat::new(num, den);
        }
        Rat::parse_scalar(s)
    }

    /// Parse a single scalar (no `/`): integer, decimal, or scientific. The
    /// mechanism is integer-only — mantissa digits build an `i128`, a base-10
    /// scale counts fractional places, the exponent shifts that scale, and the
    /// result is `mantissa / 10^scale` reduced. No float is constructed.
    fn parse_scalar(s: &str) -> Result<Rat, RatError> {
        let s = s.trim();
        if s.is_empty() {
            return Err(RatError::Malformed);
        }

        // Split off an optional scientific exponent.
        let (mantissa, exp) = match s.find(['e', 'E']) {
            Some(i) => {
                let e: i32 = s[i + 1..].parse().map_err(|_| RatError::Malformed)?;
                (&s[..i], e)
            }
            None => (s, 0),
        };

        let mantissa = mantissa.as_bytes();
        let mut idx = 0;
        let negative = match mantissa.first() {
            Some(b'-') => {
                idx = 1;
                true
            }
            Some(b'+') => {
                idx = 1;
                false
            }
            _ => false,
        };

        // Accumulate digits into an i128, counting digits after a single dot.
        let mut value: i128 = 0;
        let mut scale: i32 = 0; // base-10 places already in the fraction
        let mut seen_dot = false;
        let mut seen_digit = false;
        for &b in &mantissa[idx..] {
            match b {
                b'0'..=b'9' => {
                    seen_digit = true;
                    value = value
                        .checked_mul(10)
                        .and_then(|v| v.checked_add((b - b'0') as i128))
                        .ok_or(RatError::Overflow)?;
                    if seen_dot {
                        scale += 1;
                    }
                }
                b'.' if !seen_dot => seen_dot = true,
                _ => return Err(RatError::Malformed),
            }
        }
        if !seen_digit {
            return Err(RatError::Malformed);
        }
        if negative {
            value = -value;
        }

        // Net base-10 scale: fractional places minus exponent. The value is
        // `value / 10^scale`; a negative net scale multiplies the numerator.
        let net = scale - exp;
        let pow = pow10(net.unsigned_abs())?;
        if net >= 0 {
            Rat::new(value, pow)
        } else {
            let num = value.checked_mul(pow).ok_or(RatError::Overflow)?;
            Rat::new(num, 1)
        }
    }
}

impl fmt::Display for Rat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

/// `10^e` as an `i128`, or `Overflow` if it does not fit.
fn pow10(e: u32) -> Result<i128, RatError> {
    let mut acc: i128 = 1;
    for _ in 0..e {
        acc = acc.checked_mul(10).ok_or(RatError::Overflow)?;
    }
    Ok(acc)
}

/// Binary gcd of two unsigned magnitudes. `gcd(0, n) == n`.
fn gcd(mut a: u128, mut b: u128) -> u128 {
    if a == 0 {
        return b;
    }
    if b == 0 {
        return a;
    }
    let shift = (a | b).trailing_zeros();
    a >>= a.trailing_zeros();
    loop {
        b >>= b.trailing_zeros();
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        b -= a;
        if b == 0 {
            break;
        }
    }
    a << shift
}

impl Rat {
    /// Exact sum. Errors on `i128` overflow of the cross-multiplied form.
    pub fn checked_add(&self, other: &Rat) -> Result<Rat, RatError> {
        let a = self.num.checked_mul(other.den).ok_or(RatError::Overflow)?;
        let b = other.num.checked_mul(self.den).ok_or(RatError::Overflow)?;
        let num = a.checked_add(b).ok_or(RatError::Overflow)?;
        let den = self.den.checked_mul(other.den).ok_or(RatError::Overflow)?;
        Rat::new(num, den)
    }

    /// Exact product. Errors on `i128` overflow.
    pub fn checked_mul(&self, other: &Rat) -> Result<Rat, RatError> {
        let num = self.num.checked_mul(other.num).ok_or(RatError::Overflow)?;
        let den = self.den.checked_mul(other.den).ok_or(RatError::Overflow)?;
        Rat::new(num, den)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduces_to_lowest_terms() {
        assert_eq!(Rat::new(2, 6).unwrap().reduced_string(), "1/3");
        assert_eq!(Rat::new(24, 40).unwrap().reduced_string(), "3/5");
        assert_eq!(Rat::new(13, 19).unwrap().reduced_string(), "13/19");
        assert_eq!(Rat::new(26, 38).unwrap().reduced_string(), "13/19");
    }

    #[test]
    fn normalizes_sign_to_positive_denominator() {
        assert_eq!(Rat::new(-1, -2).unwrap().reduced_string(), "1/2");
        assert_eq!(Rat::new(1, -2).unwrap().reduced_string(), "-1/2");
        assert_eq!(Rat::new(-1, 2).unwrap().reduced_string(), "-1/2");
        assert_eq!(Rat::new(-3, -6).unwrap(), Rat::new(1, 2).unwrap());
    }

    #[test]
    fn zero_denominator_is_an_error() {
        assert_eq!(Rat::new(1, 0), Err(RatError::ZeroDenominator));
        assert_eq!(Rat::parse("1/0"), Err(RatError::ZeroDenominator));
    }

    #[test]
    fn zero_numerator_reduces_to_zero_over_one() {
        assert_eq!(Rat::new(0, 5).unwrap().reduced_string(), "0/1");
        assert_eq!(Rat::new(0, -5).unwrap().reduced_string(), "0/1");
    }

    #[test]
    fn equality_is_structural_on_reduced_form() {
        assert_eq!(Rat::new(2, 6).unwrap(), Rat::new(1, 3).unwrap());
        assert_eq!(Rat::new(13, 19).unwrap(), Rat::new(26, 38).unwrap());
        assert_ne!(Rat::new(1, 3).unwrap(), Rat::new(1, 4).unwrap());
    }

    #[test]
    fn parses_integers() {
        assert_eq!(Rat::parse("42").unwrap().reduced_string(), "42/1");
        assert_eq!(Rat::parse("-7").unwrap().reduced_string(), "-7/1");
        assert_eq!(Rat::parse("0").unwrap().reduced_string(), "0/1");
    }

    #[test]
    fn parses_decimal_to_exact_rational() {
        assert_eq!(Rat::parse("0.5").unwrap().reduced_string(), "1/2");
        assert_eq!(Rat::parse("0.6842").unwrap().reduced_string(), "3421/5000");
        assert_eq!(Rat::parse("-0.25").unwrap().reduced_string(), "-1/4");
        assert_eq!(Rat::parse("2.5").unwrap().reduced_string(), "5/2");
    }

    #[test]
    fn parses_scientific_to_exact_rational() {
        // 2.06e-5 = 206/10000000 = 103/5000000.
        assert_eq!(Rat::parse("2.06e-5").unwrap().reduced_string(), "103/5000000");
        assert_eq!(Rat::parse("1.5e3").unwrap().reduced_string(), "1500/1");
        assert_eq!(Rat::parse("1E2").unwrap().reduced_string(), "100/1");
        assert_eq!(Rat::parse("5e-1").unwrap().reduced_string(), "1/2");
    }

    #[test]
    fn parses_ratio() {
        assert_eq!(Rat::parse("13/19").unwrap().reduced_string(), "13/19");
        assert_eq!(Rat::parse("26/38").unwrap().reduced_string(), "13/19");
        assert_eq!(Rat::parse("24/40").unwrap().reduced_string(), "3/5");
        // Ratio of non-integers reduces correctly: (1/2)/(1/4) = 2.
        assert_eq!(Rat::parse("0.5/0.25").unwrap().reduced_string(), "2/1");
    }

    #[test]
    fn malformed_text_is_rejected() {
        assert_eq!(Rat::parse(""), Err(RatError::Malformed));
        assert_eq!(Rat::parse("abc"), Err(RatError::Malformed));
        assert_eq!(Rat::parse("1.2.3"), Err(RatError::Malformed));
        assert_eq!(Rat::parse("."), Err(RatError::Malformed));
    }

    #[test]
    fn overflow_on_construction_is_reported_not_wrapped() {
        // 18 nines * 10 overflows i128 during mantissa accumulation when the
        // extra exponent digits push past ~1.7e38.
        assert_eq!(Rat::parse("1e40"), Err(RatError::Overflow));
        // A huge integer literal overflows during digit accumulation.
        let huge = "9".repeat(40);
        assert_eq!(Rat::parse(&huge), Err(RatError::Overflow));
    }

    #[test]
    fn no_float_decimal_addition_is_exact() {
        // 1/10 + 2/10 = 3/10 exactly — the case that breaks under f64.
        let a = Rat::parse("0.1").unwrap();
        let b = Rat::parse("0.2").unwrap();
        assert_eq!(a.checked_add(&b).unwrap().reduced_string(), "3/10");
    }

    #[test]
    fn exact_multiplication() {
        let a = Rat::parse("2/3").unwrap();
        let b = Rat::parse("3/4").unwrap();
        assert_eq!(a.checked_mul(&b).unwrap().reduced_string(), "1/2");
    }

    #[test]
    fn from_int_and_is_integer() {
        assert!(Rat::from_int(5).is_integer());
        assert!(!Rat::parse("1/2").unwrap().is_integer());
        assert_eq!(Rat::from_int(-3).reduced_string(), "-3/1");
    }
}
