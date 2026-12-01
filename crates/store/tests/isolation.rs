//! Cross-user isolation: two accounts share one server, and their devices
//! generate the *same* habit uuids, but no sync response ever carries the
//! other account's writes and no write lands in the other account's state.
//!
//! The per-response check lives in `World::sync`; the per-state check in
//! `World::assert_converged` (each account's server state equals the union of
//! its own writes, nothing more). Case count: `PROPTEST_CASES` (default 256).

mod common;

use common::{World, op, skew};
use habits_store::ServerStore;
use habits_sync::{API_VERSION, Change, HabitField, Hlc, ReplicaState, SyncRequest};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig {
        max_shrink_iters: 2_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn accounts_never_see_or_touch_each_other(
        a in proptest::collection::vec(skew(), 1..=3),
        b in proptest::collection::vec(skew(), 1..=3),
        ops in proptest::collection::vec(op(), 1..80),
    ) {
        let mut world = World::new(&[a, b]);
        for op in &ops {
            world.run(op);
        }
        world.final_round();
        world.assert_converged();
    }
}

#[test]
fn same_habit_uuid_in_two_accounts_stays_separate() {
    let store = ServerStore::open_in_memory().unwrap();
    let alice = store.upsert_user("alice-sub", "alice", "").unwrap();
    let bob = store.upsert_user("bob-sub", "bob", "").unwrap();
    let name = |n: &str, wall_ms: i64| Change::Habit {
        habit: "shared".into(),
        field: HabitField::Name(n.into()),
        hlc: Hlc {
            wall_ms,
            counter: 0,
            node: 1,
        },
    };
    let req = |changes| SyncRequest {
        api_version: API_VERSION,
        node: 1,
        cursor: 0,
        changes,
        server_id: String::new(),
    };
    let ra = store
        .sync(alice.id, &req(vec![name("alice's", 1)]))
        .unwrap();
    // Bob's write is newer and to the same register id; it must not win in
    // Alice's state, and Alice's must not lose in hers.
    let rb = store.sync(bob.id, &req(vec![name("bob's", 2)])).unwrap();
    assert_eq!(ra.changes, vec![name("alice's", 1)]);
    assert_eq!(rb.changes, vec![name("bob's", 2)]);
    assert_eq!(ra.cursor, 1);
    assert_eq!(rb.cursor, 1, "each account has its own log sequence");

    let ra = store.sync(alice.id, &req(vec![])).unwrap();
    assert_eq!(ra.changes, vec![name("alice's", 1)]);
    let mut expected = ReplicaState::new();
    expected.apply(&name("alice's", 1));
    assert_eq!(store.load_state(alice.id).unwrap(), expected);
    assert_eq!(store.log_len(alice.id).unwrap(), 1);
    assert_eq!(store.log_len(bob.id).unwrap(), 1);
}
