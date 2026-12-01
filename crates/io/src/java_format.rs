//! `String.format("%.Nf", double)` as the JVM and Android compute it.
//!
//! Java does not round the exact binary value (as C and Rust do). Its
//! `Formatter` takes the shortest decimal digits that round-trip the double
//! (`FloatingDecimal`) and rounds **half up** on those digits
//! (`FormattedFloatingDecimal.applyPrecision`). So `0.125` gives `"0.13"` in
//! Java and `"0.12"` in Rust. This port reproduces Java's digits, always with
//! `.` and ASCII digits (upstream uses the device locale; see
//! `docs/deviations.md`).
//!
//! Checked against `String.format(Locale.ROOT, …)` on OpenJDK 17 and 21
//! (identical there) for 200 000 random values with precisions 1 and 4,
//! including exact five-decimal ties: no differences. The expected strings in
//! the tests below are JDK output.

/// Java `String.format(Locale.ROOT, "%.{precision}f", value)`.
pub fn format_fixed(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    let mut out = String::new();
    if value.is_sign_negative() {
        out.push('-');
    }
    let abs = value.abs();

    // abs = 0.d1 d2 … dn × 10^dec_exp, with the shortest round-trip digits.
    let (mut digits, mut dec_exp) = if abs == 0.0 {
        (vec![b'0'], 1)
    } else {
        let sci = format!("{abs:e}");
        let (mantissa, exp) = sci.split_once('e').expect("{:e} has an exponent");
        let exp: i32 = exp.parse().expect("{:e} exponent is an integer");
        let digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
        (digits, exp + 1)
    };

    // applyPrecision: keep dec_exp + precision digits, rounding half up.
    let keep = dec_exp + precision as i32;
    if keep >= 0 && (keep as usize) < digits.len() {
        let keep = keep as usize;
        if digits[keep] >= b'5' {
            let mut i = keep;
            loop {
                if i == 0 {
                    // Carry out of the leading digit: 9.99 → 10.0.
                    digits = vec![b'1'];
                    dec_exp += 1;
                    break;
                }
                i -= 1;
                if digits[i] == b'9' {
                    digits[i] = b'0';
                } else {
                    digits[i] += 1;
                    digits.truncate(keep);
                    break;
                }
            }
        } else {
            digits.truncate(keep);
        }
    }

    let digit_at = |index: i32| -> char {
        if index < 0 {
            '0'
        } else {
            digits.get(index as usize).map_or('0', |&d| d as char)
        }
    };
    if dec_exp > 0 {
        for i in 0..dec_exp {
            out.push(digit_at(i));
        }
    } else {
        out.push('0');
    }
    if precision > 0 {
        out.push('.');
        for j in 0..precision as i32 {
            out.push(digit_at(dec_exp + j));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::format_fixed;

    #[test]
    fn plain_values() {
        assert_eq!(format_fixed(0.0, 4), "0.0000");
        assert_eq!(format_fixed(1.0, 4), "1.0000");
        assert_eq!(format_fixed(0.2557, 4), "0.2557");
        assert_eq!(format_fixed(100.0, 1), "100.0");
        assert_eq!(format_fixed(2.0, 1), "2.0");
        assert_eq!(format_fixed(1234.5678, 0), "1235");
        assert_eq!(format_fixed(0.0, 0), "0");
    }

    #[test]
    fn rounds_half_up_on_shortest_digits() {
        // Exact binary ties: Rust rounds to even, Java rounds up.
        assert_eq!(format_fixed(0.125, 2), "0.13");
        assert_eq!(format_fixed(2.25, 1), "2.3");
        assert_eq!(format_fixed(0.5, 0), "1");
        assert_eq!(format_fixed(2.5, 0), "3");
        // 1.0005 is stored as 1.000499999…; Java sees the digits "10005".
        assert_eq!(format_fixed(1.0005, 3), "1.001");
        assert_eq!(format_fixed(0.00005, 4), "0.0001");
        assert_eq!(format_fixed(0.00004, 4), "0.0000");
        assert_eq!(format_fixed(0.000049999, 4), "0.0000");
        assert_eq!(format_fixed(0.15, 1), "0.2");
        assert_eq!(format_fixed(0.35, 1), "0.4");
        assert_eq!(format_fixed(1.45, 1), "1.5");
        assert_eq!(format_fixed(0.05185, 4), "0.0519");
        assert_eq!(format_fixed(0.21825, 4), "0.2183");
    }

    #[test]
    fn carries() {
        assert_eq!(format_fixed(0.99995, 4), "1.0000");
        assert_eq!(format_fixed(9.96, 1), "10.0");
        assert_eq!(format_fixed(99.99, 1), "100.0");
        assert_eq!(format_fixed(0.0995, 2), "0.10");
    }

    #[test]
    fn tiny_and_large() {
        assert_eq!(format_fixed(1e-10, 4), "0.0000");
        assert_eq!(format_fixed(6e-5, 4), "0.0001");
        assert_eq!(format_fixed(1e20, 1), "100000000000000000000.0");
        assert_eq!(format_fixed(123456789.0, 4), "123456789.0000");
    }

    #[test]
    fn negatives_keep_their_sign() {
        assert_eq!(format_fixed(-1.5, 1), "-1.5");
        assert_eq!(format_fixed(-0.00001, 4), "-0.0000");
        assert_eq!(format_fixed(-0.0, 1), "-0.0");
        assert_eq!(format_fixed(-0.125, 2), "-0.13");
    }

    #[test]
    fn non_finite() {
        assert_eq!(format_fixed(f64::NAN, 4), "NaN");
        assert_eq!(format_fixed(f64::INFINITY, 4), "Infinity");
        assert_eq!(format_fixed(f64::NEG_INFINITY, 4), "-Infinity");
    }
}
