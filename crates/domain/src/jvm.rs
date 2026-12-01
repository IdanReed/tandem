//! Java/Kotlin semantics that the upstream algorithms depend on, so the port
//! can keep upstream's exact results instead of Rust's defaults.
//!
//! - `Math.max`/`Math.min` propagate NaN and order `-0.0 < 0.0`; Rust's
//!   `f64::max`/`min` ignore NaN.
//! - `Double.compareTo` is a total order with NaN greatest.
//! - `String.compareTo` compares UTF-16 code units, not UTF-8 bytes.
//! - Kotlin `trim()` and `contains(ignoreCase = true)` use Java's character
//!   classes and simple case mapping.
//! - `String.format("%.Nf")` rounds HALF_UP on the shortest decimal digits.
//! - `Math.pow(0.5, y)` (HotSpot's intrinsic) is reproduced by a correctly
//!   rounded, platform-independent `2^-y`; see [`pow_half`].

use std::cmp::Ordering;

/// `java.lang.Math.max(double, double)`.
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if a == 0.0 && b == 0.0 && a.is_sign_negative() {
        return b;
    }
    if a >= b { a } else { b }
}

/// `java.lang.Math.min(double, double)`.
pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if a == 0.0 && b == 0.0 && b.is_sign_negative() {
        return b;
    }
    if a <= b { a } else { b }
}

/// Kotlin `Double.coerceIn(min, max)`: NaN passes through.
pub fn coerce_in(value: f64, minimum: f64, maximum: f64) -> f64 {
    if value < minimum {
        minimum
    } else if value > maximum {
        maximum
    } else {
        value
    }
}

/// `java.lang.Double.compare`: `-0.0 < 0.0`, and NaN equals itself and is
/// greater than everything else.
pub fn compare_f64(a: f64, b: f64) -> Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => a.total_cmp(&b),
    }
}

/// Kotlin/Java `String.compareTo`: lexicographic over UTF-16 code units.
pub fn compare_str(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// Kotlin `Char.isWhitespace()` on the JVM: `Character.isWhitespace(c) ||
/// Character.isSpaceChar(c)`.
pub fn is_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | '\u{001C}'..='\u{001F}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
    )
}

/// Kotlin `String.trim()`.
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_whitespace)
}

/// Java's simple (single-char) case mapping: full mappings that expand to
/// several chars leave the char unchanged, as `Character.toUpperCase` does.
fn simple_upper(c: char) -> char {
    let mut it = c.to_uppercase();
    match (it.next(), it.next()) {
        (Some(u), None) => u,
        _ => c,
    }
}

fn simple_lower(c: char) -> char {
    let mut it = c.to_lowercase();
    match (it.next(), it.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// `String.regionMatches(ignoreCase = true)` for one char pair.
fn chars_equal_ignore_case(a: char, b: char) -> bool {
    if a == b {
        return true;
    }
    let (ua, ub) = (simple_upper(a), simple_upper(b));
    ua == ub || simple_lower(ua) == simple_lower(ub)
}

/// Kotlin `CharSequence.contains(other, ignoreCase = true)`.
pub fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    let hay: Vec<char> = haystack.chars().collect();
    let pat: Vec<char> = needle.chars().collect();
    if pat.is_empty() {
        return true;
    }
    if pat.len() > hay.len() {
        return false;
    }
    hay.windows(pat.len()).any(|w| {
        w.iter()
            .zip(&pat)
            .all(|(&a, &b)| chars_equal_ignore_case(a, b))
    })
}

/// `String.format(Locale.US, "%.{precision}f", value)`.
///
/// Java rounds HALF_UP on the shortest round-trip decimal digits of the value
/// (so `0.15` becomes `"0.2"`), unlike C/Rust, which round the exact binary
/// value. Pre-JDK-19 `FloatingDecimal` occasionally emits one digit more than
/// the shortest representation; that only matters for values with 17
/// significant digits.
pub fn format_fixed(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    let mut out = String::new();
    if value.is_sign_negative() {
        out.push('-');
    }
    let v = value.abs();
    if v.is_infinite() {
        out.push_str("Infinity");
        return out;
    }

    let (mut digits, mut dec_exp) = if v == 0.0 {
        (vec![b'0'], 1)
    } else {
        let sci = format!("{v:e}");
        let (mantissa, exp) = sci.split_once('e').expect("{:e} always has an exponent");
        let digits: Vec<u8> = mantissa.bytes().filter(|&b| b != b'.').collect();
        (digits, exp.parse::<i32>().expect("integer exponent") + 1)
    };
    dec_exp = apply_precision(dec_exp, &mut digits, dec_exp + precision as i32);
    out.push_str(&fill_decimal(precision as i32, &digits, dec_exp));

    // Formatter.addZeros: exactly `precision` fraction digits.
    if precision > 0 {
        let frac = match out.find('.') {
            Some(i) => out.len() - i - 1,
            None => {
                out.push('.');
                0
            }
        };
        for _ in frac..precision {
            out.push('0');
        }
    }
    out
}

/// `FormattedFloatingDecimal.applyPrecision`.
fn apply_precision(dec_exp: i32, digits: &mut [u8], prec: i32) -> i32 {
    let n = digits.len() as i32;
    if prec >= n || prec < 0 {
        return dec_exp;
    }
    if prec == 0 {
        if digits[0] >= b'5' {
            digits[0] = b'1';
            digits[1..].fill(b'0');
            return dec_exp + 1;
        }
        digits.fill(b'0');
        return dec_exp;
    }
    let prec = prec as usize;
    if digits[prec] >= b'5' {
        let mut i = prec - 1;
        let mut q = digits[i];
        if q == b'9' {
            while q == b'9' && i > 0 {
                i -= 1;
                q = digits[i];
            }
            if q == b'9' {
                digits[0] = b'1';
                digits[1..].fill(b'0');
                return dec_exp + 1;
            }
        }
        digits[i] = q + 1;
        digits[i + 1..].fill(b'0');
    } else {
        digits[prec..].fill(b'0');
    }
    dec_exp
}

/// `FormattedFloatingDecimal.fillDecimal`, without the sign.
fn fill_decimal(precision: i32, digits: &[u8], exp: i32) -> String {
    let n = digits.len() as i32;
    let digit_str = |from: i32, len: i32| -> String {
        String::from_utf8(digits[from as usize..(from + len) as usize].to_vec())
            .expect("ASCII digits")
    };
    let mut s = String::new();
    if exp > 0 {
        if n < exp {
            s.push_str(&digit_str(0, n));
            for _ in n..exp {
                s.push('0');
            }
        } else {
            let t = (n - exp).min(precision);
            s.push_str(&digit_str(0, exp));
            if t > 0 {
                s.push('.');
                s.push_str(&digit_str(exp, t));
            }
        }
    } else {
        let zeros = (-exp).min(precision).max(0);
        let t = n.min(precision + exp).max(0);
        if zeros > 0 || t > 0 {
            s.push_str("0.");
            for _ in 0..zeros {
                s.push('0');
            }
            if t > 0 {
                s.push_str(&digit_str(0, t));
            }
        } else {
            s.push('0');
        }
    }
    s
}

mod pow_table;

/// `Math.pow(0.5, y)` as HotSpot (x86_64) computes it, for the score
/// multiplier `0.5^(sqrt(freq) / 13)`.
///
/// Platform `pow` implementations disagree in the last bit for a fraction of
/// inputs: over the 498 502 frequencies upstream's picker can produce, glibc
/// differs from HotSpot in 615 and StrictMath/fdlibm in far more. HotSpot's
/// result is the correctly rounded `2^-y` in all but 279 of them (190
/// distinct `y`), where it is one ulp off; those are listed in
/// `pow_table.rs`. Everything else is `2^-y` computed in double-double
/// arithmetic (IEEE `+ - * /` and fused multiply-add only, so identical on
/// every platform) and rounded once.
pub fn pow_half(y: f64) -> f64 {
    if y.is_nan() {
        return f64::NAN;
    }
    if y == 0.0 {
        return 1.0;
    }
    let bits = y.to_bits();
    if let Ok(i) = pow_table::HOTSPOT_POW_HALF_EXCEPTIONS.binary_search_by_key(&bits, |&(k, _)| k) {
        return f64::from_bits(pow_table::HOTSPOT_POW_HALF_EXCEPTIONS[i].1);
    }
    exp2(-y)
}

#[derive(Clone, Copy)]
struct Dd {
    hi: f64,
    lo: f64,
}

fn two_sum(a: f64, b: f64) -> Dd {
    let s = a + b;
    let bb = s - a;
    let e = (a - (s - bb)) + (b - bb);
    Dd { hi: s, lo: e }
}

fn fast_two_sum(a: f64, b: f64) -> Dd {
    let s = a + b;
    Dd {
        hi: s,
        lo: b - (s - a),
    }
}

fn two_prod(a: f64, b: f64) -> Dd {
    let p = a * b;
    Dd {
        hi: p,
        lo: a.mul_add(b, -p),
    }
}

fn dd_add(x: Dd, y: Dd) -> Dd {
    let s = two_sum(x.hi, y.hi);
    let t = two_sum(x.lo, y.lo);
    let s = fast_two_sum(s.hi, s.lo + t.hi);
    fast_two_sum(s.hi, s.lo + t.lo)
}

fn dd_mul(x: Dd, y: Dd) -> Dd {
    let p = two_prod(x.hi, y.hi);
    fast_two_sum(p.hi, p.lo + (x.hi * y.lo + x.lo * y.hi))
}

fn dd_div_f64(x: Dd, d: f64) -> Dd {
    let q = x.hi / d;
    let p = two_prod(q, d);
    let r = (((x.hi - p.hi) - p.lo) + x.lo) / d;
    fast_two_sum(q, r)
}

const LN2: Dd = Dd {
    hi: f64::from_bits(0x3FE6_2E42_FEFA_39EF),
    lo: f64::from_bits(0x3C7A_BC9E_3B39_803F),
};

/// `2^t`, correctly rounded except within ~2^-95 of a rounding boundary.
fn exp2(t: f64) -> f64 {
    if t.is_infinite() {
        return if t > 0.0 { f64::INFINITY } else { 0.0 };
    }
    if t > 1024.0 {
        return f64::INFINITY;
    }
    if t < -1075.0 {
        return 0.0;
    }
    let k = t.round();
    let r = t - k; // exact, |r| <= 0.5
    let x = dd_mul(Dd { hi: r, lo: 0.0 }, LN2); // |x| <= 0.35
    // Taylor series of exp(x), Horner form, 27 terms (error < 2^-120).
    let one = Dd { hi: 1.0, lo: 0.0 };
    let mut acc = one;
    for i in (1..=27).rev() {
        acc = dd_add(one, dd_div_f64(dd_mul(acc, x), i as f64));
    }
    let k = k as i32;
    if (-1022..=1023).contains(&k) {
        let s = pow2(k);
        acc.hi * s + acc.lo * s
    } else {
        // Subnormal or overflowing result: scale in two exact steps.
        let half = k / 2;
        (acc.hi + acc.lo) * pow2(half) * pow2(k - half)
    }
}

/// `2^k` for `k` in the normal exponent range.
fn pow2(k: i32) -> f64 {
    f64::from_bits(((k + 1023) as u64) << 52)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn math_max_min_follow_java() {
        assert!(max(f64::NAN, 1.0).is_nan());
        assert!(max(1.0, f64::NAN).is_nan());
        assert!(min(f64::NAN, 1.0).is_nan());
        assert!(min(1.0, f64::NAN).is_nan());
        assert!(max(-0.0, 0.0).is_sign_positive());
        assert!(max(0.0, -0.0).is_sign_positive());
        assert!(min(0.0, -0.0).is_sign_negative());
        assert!(min(-0.0, 0.0).is_sign_negative());
        assert_eq!(max(2.0, 3.0), 3.0);
        assert_eq!(min(2.0, 3.0), 2.0);
    }

    #[test]
    fn double_compare_follows_java() {
        assert_eq!(compare_f64(-0.0, 0.0), Ordering::Less);
        assert_eq!(compare_f64(f64::NAN, f64::INFINITY), Ordering::Greater);
        assert_eq!(compare_f64(f64::NAN, -f64::NAN), Ordering::Equal);
        assert_eq!(compare_f64(1.0, 2.0), Ordering::Less);
    }

    #[test]
    fn string_compare_is_utf16() {
        // U+FF5E (BMP, high) sorts after U+1F600 (surrogates D83D…) in UTF-16,
        // but before it in UTF-8 / code point order.
        assert_eq!(compare_str("\u{FF5E}", "\u{1F600}"), Ordering::Greater);
        assert_eq!("\u{FF5E}".cmp("\u{1F600}"), Ordering::Less);
        assert_eq!(compare_str("B", "a"), Ordering::Less);
    }

    #[test]
    fn trim_uses_java_whitespace() {
        assert_eq!(trim("\u{00A0} x \u{001F}"), "x");
        assert_eq!(trim("\u{0085}x"), "\u{0085}x");
    }

    #[test]
    fn contains_ignore_case_simple_mapping() {
        assert!(contains_ignore_case("Méditer", "MÉDITER"));
        assert!(!contains_ignore_case("Méditer", "mediter"));
        assert!(contains_ignore_case("abc", ""));
        assert!(!contains_ignore_case("ab", "abc"));
        assert!(contains_ignore_case("🧘 Stretching", "stretch"));
    }

    #[test]
    fn format_fixed_half_up_on_shortest_digits() {
        assert_eq!(format_fixed(0.15, 1), "0.2");
        assert_eq!(format_fixed(1.005, 2), "1.01");
        assert_eq!(format_fixed(2.0, 1), "2.0");
        assert_eq!(format_fixed(0.05, 1), "0.1");
        assert_eq!(format_fixed(0.04, 1), "0.0");
        assert_eq!(format_fixed(0.004, 1), "0.0");
        assert_eq!(format_fixed(9.96, 1), "10.0");
        assert_eq!(format_fixed(99.5, 0), "100");
        assert_eq!(format_fixed(13.419187263, 2), "13.42");
        assert_eq!(format_fixed(1234.0, 0), "1234");
        assert_eq!(format_fixed(1e21, 1), "1000000000000000000000.0");
        assert_eq!(format_fixed(-0.0, 1), "-0.0");
        assert_eq!(format_fixed(-0.04, 1), "-0.0");
        assert_eq!(format_fixed(0.0, 0), "0");
        assert_eq!(format_fixed(f64::NAN, 1), "NaN");
        assert_eq!(format_fixed(f64::NEG_INFINITY, 1), "-Infinity");
    }

    #[test]
    fn pow_half_matches_hotspot_on_known_values() {
        // Bits produced by HotSpot 21 `Math.pow(0.5, Math.sqrt(n / d) / 13.0)`.
        for (n, d, bits) in [
            (1, 1, 0x3fee_56a6_a7c5_1c5d_u64),
            (1, 2, 0x3fee_d0e4_a16d_5c69),
            (1, 3, 0x3fef_07a9_5b4c_c435),
            (1, 44, 0x3fef_be6a_5c1f_982d),
            (5, 82, 0x3fef_94d9_77d8_9b23),
        ] {
            let f = n as f64 / d as f64;
            assert_eq!(pow_half(f.sqrt() / 13.0).to_bits(), bits, "{n}/{d}");
        }
        // Entries of the HotSpot exception table (not correctly rounded).
        for (n, d, bits) in [
            (1, 603, 0x3fef_ee3b_5b20_abd2_u64),
            (848, 854, 0x3fee_581b_c146_b7a8),
        ] {
            let f = n as f64 / d as f64;
            assert_eq!(pow_half(f.sqrt() / 13.0).to_bits(), bits, "{n}/{d}");
        }
        let table = &pow_table::HOTSPOT_POW_HALF_EXCEPTIONS;
        assert!(table.windows(2).all(|w| w[0].0 < w[1].0), "sorted keys");
        // Every exception is one ulp away from the correctly rounded value.
        for &(y, r) in table {
            let cr = exp2(-f64::from_bits(y)).to_bits();
            assert_eq!(cr.abs_diff(r), 1, "{y:x}");
        }
        assert_eq!(pow_half(0.0), 1.0);
        assert_eq!(pow_half(1.0), 0.5);
        assert_eq!(pow_half(-3.0), 8.0);
        assert!(pow_half(f64::NAN).is_nan());
    }
}
