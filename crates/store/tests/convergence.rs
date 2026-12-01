//! PLAN.md §3: any interleaving of local edits and syncs across N replicas
//! (skewed clocks, lost requests, lost responses, restarts, re-logins)
//! converges, after a final full sync round, to one state on the server, on
//! every device in memory and on every device's disk.
//!
//! Case count: `PROPTEST_CASES` (default 256; the M2 gate runs 10 000).

mod common;

use common::{World, op, skew};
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
        Op::Local(idx(0), LocalOp::Edit(idx(0), HabitField::Name("renamed".into()))),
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
