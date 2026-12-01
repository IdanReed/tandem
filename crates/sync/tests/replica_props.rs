//! Property tests for `ReplicaState` (PLAN.md §3 invariants): merge is
//! commutative, associative and idempotent; tombstones survive concurrent
//! edits; snapshots round-trip. Case count: `PROPTEST_CASES` (default 256).

mod common;

use common::{changes, hlc, non_tombstone_field, normalize};
use habits_domain::{Habit, LocalDate};
use habits_sync::{
    Change, HabitField, Hlc, ReplicaState, SyncRequest, SyncResponse, habit_changes,
};
use proptest::prelude::*;

fn state_of<'a>(changes: impl IntoIterator<Item = &'a Change>) -> ReplicaState {
    let mut s = ReplicaState::new();
    s.apply_all(changes);
    s
}

/// State-based merge: everything `b` knows, applied to `a`.
fn merge(a: &ReplicaState, b: &ReplicaState) -> ReplicaState {
    let mut out = a.clone();
    out.apply_all(&b.to_changes());
    out
}

/// Splits `v` at two cut points (taken modulo its length).
fn split3(v: &[Change], i: usize, j: usize) -> (&[Change], &[Change], &[Change]) {
    let n = v.len();
    let (mut i, mut j) = (i % (n + 1), j % (n + 1));
    if i > j {
        std::mem::swap(&mut i, &mut j);
    }
    (&v[..i], &v[i..j], &v[j..])
}

proptest! {
    #[test]
    fn apply_order_does_not_matter(
        (cs, shuffled) in changes(40).prop_flat_map(|cs| (Just(cs.clone()), Just(cs).prop_shuffle()))
    ) {
        prop_assert_eq!(state_of(&cs), state_of(&shuffled));
    }

    #[test]
    fn duplicated_and_redelivered_changes_are_idempotent(
        cs in changes(40),
        dup_idx in proptest::collection::vec(any::<prop::sample::Index>(), 0..40),
        seed in any::<u64>(),
    ) {
        let once = state_of(&cs);
        let mut noisy = cs.clone();
        if !cs.is_empty() {
            noisy.extend(dup_idx.iter().map(|i| i.get(&cs).clone()));
        }
        // Deterministic shuffle of the noisy stream.
        let mut rng = seed;
        for k in (1..noisy.len()).rev() {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            noisy.swap(k, (rng >> 33) as usize % (k + 1));
        }
        let mut twice = state_of(&noisy);
        prop_assert_eq!(&once, &twice);
        // Applying everything again changes nothing and reports no winners.
        prop_assert!(twice.apply_all(&cs).is_empty());
        prop_assert_eq!(&once, &twice);
    }

    #[test]
    fn state_merge_is_commutative_associative_and_idempotent(
        cs in changes(60), i in any::<usize>(), j in any::<usize>()
    ) {
        let (a, b, c) = split3(&cs, i, j);
        let (a, b, c) = (state_of(a), state_of(b), state_of(c));
        let all = state_of(&cs);
        prop_assert_eq!(merge(&a, &b), merge(&b, &a));
        prop_assert_eq!(merge(&merge(&a, &b), &c), merge(&a, &merge(&b, &c)));
        prop_assert_eq!(&merge(&merge(&a, &b), &c), &all);
        prop_assert_eq!(merge(&a, &a), a.clone());
        prop_assert_eq!(merge(&all, &a), all.clone());
    }

    #[test]
    fn apply_reports_exactly_the_winning_changes(cs in changes(40)) {
        let mut s = ReplicaState::new();
        for c in &cs {
            let before = s.clone();
            let won = s.apply(c);
            prop_assert_eq!(won, s != before, "apply's result must match the state change: {:?}", c);
        }
        let mut t = ReplicaState::new();
        let winners = t.apply_all(&cs);
        // Re-applying only the winners rebuilds the same state.
        prop_assert_eq!(state_of(&winners), t);
    }

    #[test]
    fn snapshot_round_trips_and_max_hlc_is_the_newest_change(cs in changes(40)) {
        let s = state_of(&cs);
        prop_assert_eq!(state_of(&s.to_changes()), s.clone());
        let newest = cs.iter().map(Change::hlc).max().unwrap_or(Hlc::ZERO);
        prop_assert_eq!(s.max_hlc(), newest);
    }

    #[test]
    fn tombstone_stays_deleted_under_concurrent_edits(
        delete_at in hlc(),
        create_at in hlc(),
        edits in proptest::collection::vec((non_tombstone_field(), hlc()), 0..20),
        entry_edits in proptest::collection::vec((0i32..5, common::entry_value(), hlc()), 0..10),
        order in any::<u64>(),
    ) {
        let mut cs = habit_changes(None, &Habit::new("t"), create_at);
        cs.push(Change::Habit { habit: "t".into(), field: HabitField::Deleted(true), hlc: delete_at });
        cs.extend(edits.into_iter().map(|(field, hlc)| Change::Habit { habit: "t".into(), field, hlc }));
        cs.extend(entry_edits.into_iter().map(|(day, value, hlc)| Change::EntryValue {
            habit: "t".into(), day: LocalDate(day), value, hlc,
        }));
        let cs = normalize(cs);
        // Two delivery orders.
        let mut rotated = cs.clone();
        let n = rotated.len();
        rotated.rotate_left(order as usize % n);
        for stream in [&cs, &rotated] {
            let s = state_of(stream.iter());
            prop_assert!(s.habits().iter().all(|h| h.uuid != "t"), "deleted habit resurrected");
            let rec = s.habit("t").expect("the record is kept");
            prop_assert!(rec.deleted.value && !rec.is_live());
        }
    }

    #[test]
    fn habits_projection_is_live_and_in_manual_order(cs in changes(60)) {
        let s = state_of(&cs);
        let habits = s.habits();
        for (i, h) in habits.iter().enumerate() {
            prop_assert_eq!(h.position, i as i32);
            let rec = s.habit(&h.uuid).unwrap();
            prop_assert!(rec.is_live());
        }
        let live = s.habit_records().filter(|r| r.is_live()).count();
        prop_assert_eq!(habits.len(), live);
        for w in habits.windows(2) {
            let ka = (&s.habit(&w[0].uuid).unwrap().order_key.value, &w[0].uuid);
            let kb = (&s.habit(&w[1].uuid).unwrap().order_key.value, &w[1].uuid);
            prop_assert!(ka < kb);
        }
    }

    #[test]
    fn entries_projection_lists_every_written_day(cs in changes(60)) {
        let s = state_of(&cs);
        for habit in common::HABITS {
            let mut expected: Vec<LocalDate> = cs
                .iter()
                .filter(|c| c.habit() == *habit)
                .filter_map(|c| match c {
                    Change::EntryValue { day, .. } | Change::EntryNotes { day, .. } => Some(*day),
                    Change::Habit { .. } => None,
                })
                .collect();
            expected.sort();
            expected.dedup();
            let mut got: Vec<LocalDate> = s.entries(habit).get_known().iter().map(|e| e.date).collect();
            got.sort();
            prop_assert_eq!(got, expected);
        }
    }

    #[test]
    fn wire_format_round_trips(
        cs in changes(20),
        cursor in any::<u64>(),
        node in any::<u64>(),
        server_id in "[0-9a-f]{0,32}",
    ) {
        let req = SyncRequest {
            api_version: habits_sync::API_VERSION,
            node,
            cursor,
            changes: cs.clone(),
            server_id: server_id.clone(),
        };
        let json = serde_json::to_string(&req).unwrap();
        prop_assert_eq!(serde_json::from_str::<SyncRequest>(&json).unwrap(), req);
        let resp = SyncResponse { cursor, changes: cs, server_id };
        let json = serde_json::to_vec(&resp).unwrap();
        prop_assert_eq!(serde_json::from_slice::<SyncResponse>(&json).unwrap(), resp);
    }
}
