//! PLAN.md §3: any interleaving of local edits and syncs across N replicas
//! (skewed clocks, lost requests, lost responses, restarts, re-logins)
//! converges, after a final full sync round, to one state on the server, on
//! every device in memory and on every device's disk. The same holds when
//! the server database is restored from a backup or replaced by an empty one
//! in between (ADR 0004 amendment): no write is lost.
//!
//! Case count: `PROPTEST_CASES` (default 256; the M2 gate runs 10 000).

mod common;

use common::{World, op, op_with_restores, skew};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig {
        // Shrinking a multi-device history is slow and rarely needed.
        max_shrink_iters: 2_000,
        ..ProptestConfig::default()
    })]

    #[test]
    fn replicas_converge_after_a_full_sync_round(
        skews in proptest::collection::vec(skew(), 2..=4),
        ops in proptest::collection::vec(op(), 1..80),
    ) {
        let mut world = World::new(&[skews]);
        for op in &ops {
            world.run(op);
        }
        world.final_round();
        world.assert_converged();
    }

    #[test]
    fn replicas_converge_across_server_restores(
        layout in proptest::collection::vec(proptest::collection::vec(skew(), 1..=2), 1..=2),
        ops in proptest::collection::vec(op_with_restores(), 1..80),
    ) {
        let mut world = World::new(&layout);
        for op in &ops {
            world.run(op);
        }
        world.final_round_after_restores();
        world.assert_converged();
    }
}

/// Two fresh devices create their first habits offline, so both pick the
/// same order keys. After syncing, moves between the tied habits must still
/// land exactly where they were dropped (`plan_move` re-spreads the keys),
/// and concurrent moves must converge.
#[test]
fn offline_first_habits_then_reorders_converge() {
    use common::{Fate, LocalOp, Op, Pick};
    use habits_domain::HabitType;

    let order = |w: &World, d: usize| -> Vec<String> {
        w.devices[d]
            .state
            .habits()
            .into_iter()
            .map(|h| h.uuid)
            .collect()
    };
    let mut world = World::new(&[vec![0, 5_000]]);
    for d in 0..2 {
        for name in ["first", "second"] {
            world.run(&Op::Local(
                Pick(d),
                LocalOp::Create(name.into(), HabitType::YesNo),
            ));
        }
    }
    let keys = |w: &World, d: usize| -> Vec<String> {
        let s = &w.devices[d].state;
        s.habits()
            .iter()
            .map(|h| s.habit(&h.uuid).unwrap().order_key.value.clone())
            .collect()
    };
    assert_eq!(
        keys(&world, 0),
        keys(&world, 1),
        "both devices chose the same keys"
    );
    world.final_round();
    world.assert_converged();
    let before = order(&world, 0);
    assert_eq!(before.len(), 4);

    // Device 0 moves its last habit into every slot in turn, one sync each.
    for slot in 0..4u32 {
        let moved = order(&world, 0)[3].clone();
        world.run(&Op::Local(Pick(0), LocalOp::Reorder(Pick(3), Pick(slot))));
        let mine = order(&world, 0);
        assert_eq!(mine[slot as usize], moved, "move landed at slot {slot}");
        world.sync(0, Fate::Delivered, usize::MAX);
        world.sync(1, Fate::Delivered, usize::MAX);
        assert_eq!(
            order(&world, 1),
            mine,
            "the other device sees the same order"
        );
    }

    // Concurrent moves of different habits on both devices, then sync.
    world.run(&Op::Local(Pick(0), LocalOp::Reorder(Pick(0), Pick(3))));
    world.run(&Op::Local(Pick(1), LocalOp::Reorder(Pick(1), Pick(0))));
    world.final_round();
    world.assert_converged();
    let mut after = order(&world, 0);
    after.sort();
    let mut all = before;
    all.sort();
    assert_eq!(after, all, "every habit is still listed exactly once");
}

/// A deterministic history touching every op kind, so a regression in the
/// simulation itself (not just in the store) shows up without proptest.
#[test]
fn scripted_history_converges() {
    use common::{Fate, LocalOp, Op, Pick};
    use habits_domain::HabitType;
    use habits_sync::HabitField;

    let idx = |n: u32| Pick(n);
    let mut world = World::new(&[vec![0, -30_000, 45_000, 1]]);
    let script = vec![
        Op::Local(idx(0), LocalOp::Create("a".into(), HabitType::YesNo)),
        Op::Local(idx(0), LocalOp::Create("b".into(), HabitType::Numerical)),
        Op::Sync(idx(0), Fate::LostResponse, Some(3)),
        Op::Sync(idx(0), Fate::Delivered, None),
        Op::Sync(idx(1), Fate::Delivered, None),
        Op::Local(idx(1), LocalOp::Delete(idx(0))),
        Op::Local(
            idx(0),
            LocalOp::Edit(idx(0), HabitField::Name("renamed".into())),
        ),
        Op::Local(idx(0), LocalOp::Toggle(idx(0), 3, 2)),
        Op::Local(idx(0), LocalOp::Note(idx(1), 3, "n".into())),
        Op::Local(idx(1), LocalOp::Reorder(idx(1), idx(0))),
        Op::Local(idx(0), LocalOp::Reorder(idx(0), idx(1))),
        Op::Local(idx(0), LocalOp::Archive(idx(1), true)),
        Op::Sync(idx(2), Fate::LostRequest, None),
        Op::Advance(1_000),
        Op::Skew(idx(3), -100_000),
        Op::Reopen(idx(0)),
        Op::Sync(idx(1), Fate::Delivered, Some(1)),
        Op::Reset(idx(2)),
        Op::Local(idx(3), LocalOp::Create("c".into(), HabitType::YesNo)),
    ];
    for op in &script {
        world.run(op);
    }
    world.final_round();
    world.assert_converged();
    assert!(common::total_writes(&world) > 20);
}

/// The restore the brief describes, at the store level: two devices sync, a
/// backup is taken, device 0 keeps editing and syncing (acknowledged), then
/// the backup is restored. Device 0's later edits exist only on device 0;
/// they must come back. Then the same with an empty replacement database.
#[test]
fn acknowledged_edits_survive_a_restore_and_a_replacement() {
    use common::{Fate, LocalOp, Op, Pick};
    use habits_domain::HabitType;
    use habits_sync::HabitField;

    let mut world = World::new(&[vec![0, 1_000]]);
    world.run(&Op::Local(
        Pick(0),
        LocalOp::Create("a".into(), HabitType::YesNo),
    ));
    world.run(&Op::Local(
        Pick(1),
        LocalOp::Create("b".into(), HabitType::Numerical),
    ));
    world.final_round();
    world.run(&Op::ServerSnapshot);
    for day in 0..4 {
        world.run(&Op::Advance(1_000));
        world.run(&Op::Local(Pick(0), LocalOp::Toggle(Pick(0), day, 2)));
        world.sync(0, Fate::Delivered, usize::MAX);
    }
    world.run(&Op::Local(
        Pick(0),
        LocalOp::Edit(Pick(1), HabitField::Name("renamed on 0".into())),
    ));
    world.sync(0, Fate::Delivered, usize::MAX);
    assert_eq!(
        world.devices[0].store.load().unwrap().outbox_len,
        0,
        "acked"
    );

    world.run(&Op::ServerRestore(Pick(0)));
    let user = world.accounts[0].user_id;
    assert!(
        world.server.load_state(user).unwrap() != world.devices[0].state,
        "the restored server lacks device 0's later edits"
    );
    // Device 1 syncs first: nothing of its own is missing, but it still
    // re-sends, and it gets everything once device 0 has re-sent too.
    world.final_round_after_restores();
    world.assert_converged();
    assert_eq!(world.resends, 2, "each device re-sent once");

    world.run(&Op::Local(Pick(1), LocalOp::Toggle(Pick(1), 6, 7)));
    world.sync(1, Fate::Delivered, usize::MAX);
    world.run(&Op::ServerReplace);
    assert_eq!(
        world.server.load_state(user).unwrap(),
        habits_sync::ReplicaState::new()
    );
    world.final_round_after_restores();
    world.assert_converged();
    assert_eq!(world.resends, 4);
}
