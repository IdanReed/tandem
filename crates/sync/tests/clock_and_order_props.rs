//! Property tests for `HlcClock` and `key_between`. Case count:
//! `PROPTEST_CASES` (default 256).

use habits_sync::{Hlc, HlcClock, key_between};
use proptest::prelude::*;

#[derive(Clone, Debug)]
enum ClockOp {
    Tick(i64),
    Observe(Hlc, i64),
}

fn clock_op() -> impl Strategy<Value = ClockOp> {
    prop_oneof![
        (-1_000i64..1_000_000).prop_map(ClockOp::Tick),
        (
            (-1_000i64..1_000_000, 0u32..1_000, any::<u64>()),
            -1_000i64..1_000_000
        )
            .prop_map(|((wall_ms, counter, node), now)| ClockOp::Observe(
                Hlc {
                    wall_ms,
                    counter,
                    node
                },
                now
            )),
    ]
}

fn is_base62(k: &str) -> bool {
    k.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn assert_valid_between(k: &str, a: Option<&str>, b: Option<&str>) -> Result<(), TestCaseError> {
    prop_assert!(!k.is_empty(), "empty key");
    prop_assert!(is_base62(k), "non-base62 key {:?}", k);
    prop_assert!(!k.ends_with('0'), "key {:?} ends in '0'", k);
    if let Some(a) = a {
        prop_assert!(a < k, "{:?} !< {:?}", a, k);
    }
    if let Some(b) = b {
        prop_assert!(k < b, "{:?} !< {:?}", k, b);
    }
    Ok(())
}

fn valid_key() -> impl Strategy<Value = String> {
    "[0-9A-Za-z]{0,6}[1-9A-Za-z]"
}

proptest! {
    #[test]
    fn clock_issues_strictly_increasing_stamps_beyond_everything_observed(
        node in any::<u64>(),
        ops in proptest::collection::vec(clock_op(), 1..60),
    ) {
        let mut clock = HlcClock::new(node);
        let mut issued: Option<Hlc> = None;
        let mut seen = Hlc::ZERO;
        for op in ops {
            match op {
                ClockOp::Tick(now) => {
                    let t = clock.tick(now);
                    prop_assert_eq!(t.node, node);
                    prop_assert!(t > seen, "{:?} not after observed {:?}", t, seen);
                    if let Some(prev) = issued {
                        prop_assert!(t > prev, "{:?} not after {:?}", t, prev);
                    }
                    prop_assert!(t.wall_ms >= now);
                    issued = Some(t);
                }
                ClockOp::Observe(remote, now) => {
                    clock.observe(remote, now);
                    seen = seen.max(remote);
                    prop_assert_eq!(clock.node(), node);
                }
            }
        }
        // A restored clock continues the sequence.
        let mut restored = HlcClock::restore(clock.last());
        let t = restored.tick(0);
        prop_assert!(t > clock.last());
        prop_assert!(t > seen);
    }

    #[test]
    fn random_insert_sequences_keep_keys_strictly_ordered(
        positions in proptest::collection::vec(any::<prop::sample::Index>(), 1..200)
    ) {
        let mut keys: Vec<String> = Vec::new();
        for (n, pos) in positions.iter().enumerate() {
            let i = pos.index(keys.len() + 1);
            let a = i.checked_sub(1).map(|j| keys[j].as_str());
            let b = keys.get(i).map(String::as_str);
            let k = key_between(a, b);
            assert_valid_between(&k, a, b)?;
            prop_assert!(k.len() <= n + 2, "key grew too fast: {:?} after {} inserts", k, n + 1);
            keys.insert(i, k);
        }
        prop_assert!(keys.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn repeated_inserts_at_one_spot(
        front in any::<bool>(), n in 1usize..300
    ) {
        // Always insert right after the first key (or right before the last):
        // the worst case for key growth.
        let mut keys = vec![key_between(None, None)];
        keys.push(key_between(Some(&keys[0]), None));
        for _ in 0..n {
            let (a, b) = if front { (0, 1) } else { (keys.len() - 2, keys.len() - 1) };
            let k = key_between(Some(&keys[a]), Some(&keys[b]));
            assert_valid_between(&k, Some(&keys[a]), Some(&keys[b]))?;
            keys.insert(b, k);
        }
        prop_assert!(keys.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn between_any_two_valid_keys(a in valid_key(), b in valid_key()) {
        prop_assume!(a != b);
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        let k = key_between(Some(&lo), Some(&hi));
        assert_valid_between(&k, Some(&lo), Some(&hi))?;
        let before = key_between(None, Some(&lo));
        assert_valid_between(&before, None, Some(&lo))?;
        let after = key_between(Some(&hi), None);
        assert_valid_between(&after, Some(&hi), None)?;
    }
}
