//! Property tests for `HlcClock`, `key_between` and `plan_move`. Case count:
//! `PROPTEST_CASES` (default 256).

use habits_sync::{Hlc, HlcClock, is_valid_key, key_between, plan_move};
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
            prop_assert!(k.is_some(), "no key between {:?} and {:?}", a, b);
            let k = k.unwrap();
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
        let first = key_between(None, None).unwrap();
        let second = key_between(Some(&first), None).unwrap();
        let mut keys = vec![first, second];
        for _ in 0..n {
            let (a, b) = if front { (0, 1) } else { (keys.len() - 2, keys.len() - 1) };
            let k = key_between(Some(&keys[a]), Some(&keys[b]));
            prop_assert!(k.is_some(), "ran out of keys after {} inserts", keys.len());
            let k = k.unwrap();
            assert_valid_between(&k, Some(&keys[a]), Some(&keys[b]))?;
            keys.insert(b, k);
        }
        prop_assert!(keys.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn between_any_two_valid_keys(a in valid_key(), b in valid_key()) {
        prop_assume!(a != b);
        let (lo, hi) = if a < b { (a, b) } else { (b, a) };
        for (k, before, after) in [
            (key_between(Some(&lo), Some(&hi)), Some(lo.as_str()), Some(hi.as_str())),
            (key_between(None, Some(&lo)), None, Some(lo.as_str())),
            (key_between(Some(&hi), None), Some(hi.as_str()), None),
        ] {
            prop_assert!(k.is_some(), "no key between {:?} and {:?}", before, after);
            assert_valid_between(&k.unwrap(), before, after)?;
        }
        prop_assert_eq!(key_between(Some(&hi), Some(&lo)), None);
        prop_assert_eq!(key_between(Some(&lo), Some(&lo)), None);
    }

    /// `plan_move` puts the habit exactly where it was dropped, whatever the
    /// neighbours' keys: ties from concurrent inserts, keys not received yet
    /// (empty), or keys from a buggy peer.
    #[test]
    fn plan_move_lands_at_the_requested_slot(
        habits in proptest::collection::vec(stored_key(), 0..12),
        moved in any::<prop::sample::Index>(),
        new in any::<bool>(),
        to in 0usize..14,
    ) {
        let mut ordered: Vec<(String, String)> = habits
            .into_iter()
            .enumerate()
            .map(|(i, k)| (format!("u{i:02}"), k))
            .collect();
        ordered.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
        let moved = if new || ordered.is_empty() {
            "new".to_owned()
        } else {
            moved.get(&ordered).0.clone()
        };

        let writes = plan_move(&ordered, &moved, to);
        prop_assert!(!writes.is_empty());
        for (uuid, key) in &writes {
            prop_assert!(is_valid_key(key), "wrote invalid key {:?} for {}", key, uuid);
        }
        let mut written: Vec<&str> = writes.iter().map(|(u, _)| u.as_str()).collect();
        written.sort_unstable();
        written.dedup();
        prop_assert_eq!(written.len(), writes.len(), "one write per habit (HLC invariant)");

        let mut expected: Vec<String> =
            ordered.iter().map(|(u, _)| u.clone()).filter(|u| *u != moved).collect();
        let slot = to.min(expected.len());
        expected.insert(slot, moved.clone());

        let mut after = ordered.clone();
        for (uuid, key) in &writes {
            match after.iter_mut().find(|(u, _)| u == uuid) {
                Some(e) => e.1 = key.clone(),
                None => after.push((uuid.clone(), key.clone())),
            }
        }
        after.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
        let got: Vec<String> = after.into_iter().map(|(u, _)| u).collect();
        prop_assert_eq!(got, expected);
    }
}

/// Keys as replicas may hold them: a small pool (so ties are common), the
/// empty key of a habit whose `OrderKey` has not arrived, any valid key.
fn stored_key() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => proptest::sample::select(vec!["1", "V", "V", "k", "z", "zz", "Vz"]).prop_map(str::to_owned),
        1 => Just(String::new()),
        2 => valid_key(),
    ]
}
