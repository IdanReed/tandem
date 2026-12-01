//! Fractional order keys: strings over a base-62 alphabet whose byte order is
//! the display order. A key can always be generated between any two others,
//! so concurrent reorders on two devices never need renumbering. Equal keys
//! (two devices inserting at the same spot) are tie-broken by habit uuid.

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

fn digit_value(c: u8) -> usize {
    DIGITS
        .iter()
        .position(|&d| d == c)
        .expect("order key contains a non-base62 byte")
}

/// A key strictly between `before` and `after` (`None` = open end). Keys never
/// end in `'0'`, which keeps a midpoint available everywhere. Panics if
/// `before >= after`.
pub fn key_between(before: Option<&str>, after: Option<&str>) -> String {
    let a = before.unwrap_or("");
    if let Some(b) = after {
        assert!(a < b, "key_between: {a:?} must sort before {b:?}");
    }
    midpoint(a.as_bytes(), after.map(str::as_bytes))
}

fn midpoint(a: &[u8], b: Option<&[u8]>) -> String {
    if let Some(b) = b {
        // Shared prefix (with `a` padded by '0') is copied through.
        let n = b
            .iter()
            .enumerate()
            .take_while(|&(i, &c)| a.get(i).copied().unwrap_or(b'0') == c)
            .count();
        if n > 0 {
            let rest = midpoint(a.get(n..).unwrap_or(&[]), Some(&b[n..]));
            return String::from_utf8(b[..n].to_vec()).expect("ascii") + &rest;
        }
    }
    let da = a.first().map_or(0, |&c| digit_value(c));
    let db = b.map_or(DIGITS.len(), |b| digit_value(b[0]));
    if db - da > 1 {
        return (DIGITS[(da + db) / 2] as char).to_string();
    }
    match b {
        // Consecutive digits and `b` is longer: `b`'s first digit alone fits.
        Some(b) if b.len() > 1 => (b[0] as char).to_string(),
        _ => {
            let rest = midpoint(a.get(1..).unwrap_or(&[]), None);
            (DIGITS[da] as char).to_string() + &rest
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(a: Option<&str>, b: Option<&str>) -> String {
        let k = key_between(a, b);
        if let Some(a) = a {
            assert!(a < k.as_str(), "{a:?} < {k:?}");
        }
        if let Some(b) = b {
            assert!(k.as_str() < b, "{k:?} < {b:?}");
        }
        assert!(!k.ends_with('0'), "{k:?}");
        k
    }

    #[test]
    fn open_ends() {
        assert_eq!(check(None, None), "V");
        check(Some("V"), None);
        check(None, Some("V"));
    }

    #[test]
    fn append_and_prepend_many() {
        let mut last = check(None, None);
        for _ in 0..500 {
            last = check(Some(&last), None);
        }
        let mut first = check(None, None);
        for _ in 0..500 {
            first = check(None, Some(&first));
        }
    }

    #[test]
    fn repeated_bisection() {
        let lo = check(None, None);
        let mut hi = check(Some(&lo), None);
        for _ in 0..200 {
            hi = check(Some(&lo), Some(&hi));
        }
        let mut lo2 = lo.clone();
        let hi2 = check(Some(&lo), None);
        for _ in 0..200 {
            lo2 = check(Some(&lo2), Some(&hi2));
        }
    }

    #[test]
    fn adjacent_digits() {
        check(Some("1"), Some("2"));
        check(Some("1z"), Some("2"));
        check(Some("1"), Some("11"));
        check(Some("z"), None);
        check(None, Some("01"));
    }
}
