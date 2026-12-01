//! Multi-device scenarios over real HTTP: `SimDevice`s sync through the
//! in-process server with dev-oidc tokens. Every scenario ends converged:
//! each device equals the server, in memory and on disk, with an empty outbox.

use habits_domain::{Entry, LocalDate};
use habits_sync::HabitField;
use habits_testkit::{SimDevice, SyncError, TestEnv};

fn day(d: i32) -> LocalDate {
    LocalDate::from_ymd(2026, 11, d)
}

async fn sync_all(devices: &mut [&mut SimDevice]) {
    // Twice round: everyone pushes, then everyone pulls everyone's pushes.
    for _ in 0..2 {
        for d in devices.iter_mut() {
            d.sync().await.unwrap();
        }
    }
}

#[tokio::test]
async fn two_users_two_devices_each() {
    let env = TestEnv::start().await;
    let mut alice_phone = env.device("alice", "phone");
    let mut alice_tablet = env.device("alice", "tablet");
    let mut bob_phone = env.device("bob", "phone");
    let mut bob_tablet = env.device("bob", "tablet");

    let run = alice_phone.create_habit("Run");
    alice_phone.toggle(&run, day(1), Entry::YES_MANUAL);
    let read = alice_tablet.create_habit("Read");
    alice_tablet.set_notes(&read, day(1), "chapter 3");
    let swim = bob_phone.create_habit("Swim");
    bob_phone.set(&swim, HabitField::TargetValue(1500.0));
    let piano = bob_tablet.create_habit("Piano");
    bob_tablet.toggle(&piano, day(2), Entry::SKIP);

    sync_all(&mut [
        &mut alice_phone,
        &mut alice_tablet,
        &mut bob_phone,
        &mut bob_tablet,
    ])
    .await;

    env.assert_converged("alice", &[&alice_phone, &alice_tablet]);
    env.assert_converged("bob", &[&bob_phone, &bob_tablet]);
    let names = |d: &SimDevice| -> Vec<String> {
        let mut n: Vec<String> = d.habits().into_iter().map(|h| h.name).collect();
        n.sort();
        n
    };
    assert_eq!(names(&alice_tablet), ["Read", "Run"]);
    assert_eq!(names(&bob_phone), ["Piano", "Swim"]);
    assert_eq!(
        alice_tablet.state().entries(&run).get_known()[0].value,
        Entry::YES_MANUAL
    );
    assert_eq!(bob_tablet.habit(&swim).unwrap().target_value, 1500.0);

    let users: Vec<String> = env
        .server
        .store
        .users()
        .unwrap()
        .into_iter()
        .map(|u| u.username)
        .collect();
    assert_eq!(users.len(), 2);
    assert!(users.contains(&"alice".to_owned()) && users.contains(&"bob".to_owned()));
}

#[tokio::test]
async fn offline_edits_then_sync() {
    let env = TestEnv::start().await;
    let mut phone = env.device("alice", "phone");
    let mut tablet = env.device("alice", "tablet");
    let walk = phone.create_habit("Walk");
    sync_all(&mut [&mut phone, &mut tablet]).await;

    phone.online = false;
    tablet.online = false;
    for d in 1..=20 {
        phone.toggle(&walk, day(d), Entry::YES_MANUAL);
        env.clock.advance_ms(60_000);
    }
    phone.rename(&walk, "Walk 10k");
    let stretch = phone.create_habit("Stretch");
    tablet.set_notes(&walk, day(5), "rainy");
    tablet.archive(&walk, true);
    let tea = tablet.create_habit("Tea");
    assert!(matches!(phone.sync().await, Err(SyncError::Offline)));
    assert!(phone.outbox_len() > 20, "edits wait in the outbox");

    // An app restart while offline loses nothing.
    phone.restart();
    tablet.restart();

    phone.online = true;
    tablet.online = true;
    phone.batch = 3; // push in several requests
    sync_all(&mut [&mut phone, &mut tablet]).await;
    env.assert_converged("alice", &[&phone, &tablet]);

    let w = tablet.habit(&walk).unwrap();
    assert_eq!(w.name, "Walk 10k");
    assert!(w.archived);
    let entries = tablet.state().entries(&walk).get_known();
    assert_eq!(entries.len(), 20);
    assert!(
        entries
            .iter()
            .any(|e| e.notes == "rainy" && e.value == Entry::YES_MANUAL)
    );
    assert!(phone.habit(&tea).is_some() && tablet.habit(&stretch).is_some());
}

#[tokio::test]
async fn concurrent_conflicting_edits_resolve_by_lww() {
    let env = TestEnv::start().await;
    let mut phone = env.device("alice", "phone");
    let mut tablet = env.device("alice", "tablet");
    let gym = phone.create_habit("Gym");
    sync_all(&mut [&mut phone, &mut tablet]).await;

    // The tablet's clock runs 5 minutes slow; its edit happens 1 minute later
    // in real time but carries an older HLC wall time, so the phone wins.
    // Both clocks first move 10 minutes past the synced HLC: otherwise both
    // edits would share that wall time and the random node ids would decide.
    tablet.skew_ms = -5 * 60_000;
    env.clock.advance_ms(10 * 60_000);
    phone.rename(&gym, "Gym (phone)");
    phone.toggle(&gym, day(3), Entry::YES_MANUAL);
    env.clock.advance_ms(60_000);
    tablet.rename(&gym, "Gym (tablet)");
    tablet.toggle(&gym, day(3), Entry::NO);
    // A field only the tablet touched survives alongside the phone's win.
    tablet.set(&gym, HabitField::Unit("sessions".into()));

    sync_all(&mut [&mut tablet, &mut phone]).await;
    env.assert_converged("alice", &[&phone, &tablet]);
    let h = tablet.habit(&gym).unwrap();
    assert_eq!(h.name, "Gym (phone)");
    assert_eq!(h.unit, "sessions");
    assert_eq!(
        tablet
            .state()
            .entry_record(&gym, day(3))
            .unwrap()
            .value
            .value,
        Entry::YES_MANUAL
    );

    // Once a device has seen a newer write, its next edit wins regardless of
    // its slow clock (the HLC moved past what it observed).
    tablet.rename(&gym, "Gym (tablet, later)");
    sync_all(&mut [&mut tablet, &mut phone]).await;
    env.assert_converged("alice", &[&phone, &tablet]);
    assert_eq!(phone.habit(&gym).unwrap().name, "Gym (tablet, later)");
}

#[tokio::test]
async fn delete_racing_an_edit_stays_deleted() {
    let env = TestEnv::start().await;
    let mut phone = env.device("alice", "phone");
    let mut tablet = env.device("alice", "tablet");
    let yoga = phone.create_habit("Yoga");
    let keep = phone.create_habit("Keep");
    sync_all(&mut [&mut phone, &mut tablet]).await;

    phone.delete(&yoga);
    env.clock.advance_ms(30_000);
    // The tablet has not heard of the delete and edits afterwards.
    tablet.rename(&yoga, "Yoga (renamed later)");
    tablet.toggle(&yoga, day(4), Entry::YES_MANUAL);
    tablet.move_habit(&yoga, 0);

    sync_all(&mut [&mut phone, &mut tablet]).await;
    env.assert_converged("alice", &[&phone, &tablet]);
    for d in [&phone, &tablet] {
        assert_eq!(
            d.order(),
            std::slice::from_ref(&keep),
            "{}: tombstone lost",
            d.name
        );
        let rec = d.state().habit(&yoga).unwrap();
        assert!(rec.deleted.value);
        assert_eq!(rec.name.value, "Yoga (renamed later)", "edits still merge");
    }
}

#[tokio::test]
async fn reorder_racing_a_reorder_converges() {
    let env = TestEnv::start().await;
    let mut phone = env.device("alice", "phone");
    let mut tablet = env.device("alice", "tablet");
    // Both devices create their first habits offline: identical order keys.
    let a = phone.create_habit("A");
    let b = phone.create_habit("B");
    let c = tablet.create_habit("C");
    let d = tablet.create_habit("D");
    sync_all(&mut [&mut phone, &mut tablet]).await;
    env.assert_converged("alice", &[&phone, &tablet]);
    assert_eq!(phone.order().len(), 4);

    // A move between tied keys lands where it was dropped.
    let before = phone.order();
    let last = before[3].clone();
    phone.move_habit(&last, 1);
    assert_eq!(phone.order()[1], last);
    sync_all(&mut [&mut phone, &mut tablet]).await;
    assert_eq!(tablet.order(), phone.order());

    // Concurrent moves of different habits.
    phone.move_habit(&a, 3);
    env.clock.advance_ms(1_000);
    tablet.move_habit(&d, 0);
    sync_all(&mut [&mut phone, &mut tablet]).await;
    env.assert_converged("alice", &[&phone, &tablet]);
    assert_eq!(tablet.order()[0], d, "the later move is honoured");

    // Concurrent moves of the same habit: the later one wins on both.
    phone.move_habit(&b, 0);
    env.clock.advance_ms(1_000);
    tablet.move_habit(&b, 3);
    sync_all(&mut [&mut phone, &mut tablet]).await;
    env.assert_converged("alice", &[&phone, &tablet]);
    assert_eq!(phone.order()[3], b);
    let mut all = phone.order();
    all.sort();
    let mut expected = vec![a, b, c, d];
    expected.sort();
    assert_eq!(all, expected, "every habit listed once");
}

#[tokio::test]
async fn lost_response_then_retry() {
    let env = TestEnv::start().await;
    let mut phone = env.device("alice", "phone");
    let mut tablet = env.device("alice", "tablet");
    let tea = phone.create_habit("Tea");
    phone.toggle(&tea, day(6), Entry::YES_MANUAL);

    // The server commits, the reply never arrives: the outbox stays.
    let pending = phone.outbox_len();
    phone.sync_losing_response().await.unwrap();
    assert_eq!(phone.outbox_len(), pending);
    assert_eq!(phone.cursor(), 0);
    let store = &env.server.store;
    let user = store.users().unwrap()[0].id;
    let log = store.log_len(user).unwrap();

    // Another device already sees the committed writes.
    tablet.sync().await.unwrap();
    assert!(tablet.habit(&tea).is_some());

    // The retry re-sends the same outbox: nothing new is logged.
    phone.restart();
    let report = phone.sync().await.unwrap();
    assert_eq!(report.pushed, pending);
    assert_eq!(store.log_len(user).unwrap(), log, "re-push is idempotent");
    assert_eq!(phone.outbox_len(), 0);
    env.assert_converged("alice", &[&phone, &tablet]);
}

#[tokio::test]
async fn a_device_added_later_gets_everything() {
    let env = TestEnv::start().await;
    let mut phone = env.device("alice", "phone");
    for name in ["A", "B", "C"] {
        let h = phone.create_habit(name);
        for d in 1..=10 {
            phone.toggle(&h, day(d), Entry::YES_MANUAL);
        }
        phone.rename(&h, &format!("{name}!"));
    }
    phone.sync().await.unwrap();
    let mut laptop = env.device("alice", "new-install");
    let report = laptop.sync().await.unwrap();
    assert_eq!(report.pushed, 0);
    env.assert_converged("alice", &[&phone, &laptop]);
    assert_eq!(laptop.order(), phone.order());
}

#[tokio::test]
async fn rejected_tokens_keep_the_outbox() {
    let env = TestEnv::start().await;
    let mut phone = env.device("alice", "phone");
    let h = phone.create_habit("Floss");
    let pending = phone.outbox_len();
    phone.set_token("not-a-token".into());
    match phone.sync().await {
        Err(SyncError::Http { status, .. }) => assert_eq!(status, 401),
        other => panic!("expected 401, got {other:?}"),
    }
    assert_eq!(phone.outbox_len(), pending, "nothing acknowledged");
    phone.set_token(env.token("alice"));
    phone.sync().await.unwrap();
    env.assert_converged("alice", &[&phone]);
    assert!(phone.habit(&h).is_some());
}

// ── the server database restored or replaced (ADR 0004 amendment) ──

/// Alice's phone and tablet and Bob's phone, all synced.
async fn three_synced_devices(env: &TestEnv) -> (SimDevice, SimDevice, SimDevice, String) {
    let mut phone = env.device("alice", "phone");
    let mut tablet = env.device("alice", "tablet");
    let mut bob = env.device("bob", "phone");
    let walk = phone.create_habit("Walk");
    phone.toggle(&walk, day(1), Entry::YES_MANUAL);
    tablet.create_habit("Read");
    let swim = bob.create_habit("Swim");
    bob.toggle(&swim, day(1), Entry::SKIP);
    sync_all(&mut [&mut phone, &mut tablet, &mut bob]).await;
    (phone, tablet, bob, walk)
}

/// The phone edits after the backup, and the server acknowledges it.
async fn edit_after_backup(env: &TestEnv, phone: &mut SimDevice, walk: &str) -> String {
    for d in 2..=6 {
        env.clock.advance_ms(60_000);
        phone.toggle(walk, day(d), Entry::YES_MANUAL);
    }
    phone.set_notes(walk, day(3), "in the rain");
    phone.rename(walk, "Walk 10k");
    let stretch = phone.create_habit("Stretch");
    phone.sync().await.unwrap();
    assert_eq!(phone.outbox_len(), 0, "acknowledged");
    stretch
}

#[tokio::test]
async fn a_restored_backup_gets_acknowledged_edits_back() {
    let mut env = TestEnv::start().await;
    let (mut phone, mut tablet, mut bob, walk) = three_synced_devices(&env).await;
    // The nightly backup runs while the server is up.
    let backup = env.snapshot_server();
    let stretch = edit_after_backup(&env, &mut phone, &walk).await;
    let alice_before = env.server_state("alice");
    let bob_before = env.server_state("bob");
    let old_id = phone.server_id().to_owned();

    env.swap_server(Some(&backup)).await;
    assert_ne!(
        env.server_state("alice"),
        alice_before,
        "the backup lacks the phone's later edits"
    );
    assert_ne!(
        env.server.store.server_id().unwrap(),
        old_id,
        "an online backup comes back under a new id"
    );

    // The tablet happens to sync first, so its pull cannot have the phone's
    // edits yet; the second pass brings them.
    sync_all(&mut [&mut tablet, &mut phone, &mut bob]).await;
    env.assert_converged("alice", &[&phone, &tablet]);
    env.assert_converged("bob", &[&bob]);
    assert_eq!(env.server_state("alice"), alice_before, "nothing was lost");
    assert_eq!(env.server_state("bob"), bob_before);
    assert_eq!(tablet.habit(&walk).unwrap().name, "Walk 10k");
    assert!(tablet.habit(&stretch).is_some());
    assert_eq!(tablet.state().entries(&walk).get_known().len(), 6);
    for d in [&phone, &tablet, &bob] {
        assert_eq!(d.resends(), 1, "{} re-sent its state once", d.name);
    }
}

#[tokio::test]
async fn an_empty_replacement_server_gets_everything_again() {
    let mut env = TestEnv::start().await;
    let (mut phone, mut tablet, mut bob, walk) = three_synced_devices(&env).await;
    let stretch = edit_after_backup(&env, &mut phone, &walk).await;
    let alice_before = env.server_state("alice");
    let bob_before = env.server_state("bob");

    env.swap_server(None).await;
    assert_eq!(env.server_state("alice"), habits_sync::ReplicaState::new());

    sync_all(&mut [&mut phone, &mut tablet, &mut bob]).await;
    env.assert_converged("alice", &[&phone, &tablet]);
    env.assert_converged("bob", &[&bob]);
    assert_eq!(env.server_state("alice"), alice_before);
    assert_eq!(env.server_state("bob"), bob_before);
    assert!(tablet.habit(&stretch).is_some());
}

/// A copy taken while the server was stopped carries the live id and a clean
/// mark, so the restored server starts under the devices' id. The phone's
/// next request shows the log went back (its cursor is past the end), and
/// the server rotates its id then.
#[tokio::test]
async fn a_restored_offline_copy_is_noticed_by_the_cursor() {
    let mut env = TestEnv::start().await;
    let (mut phone, mut tablet, mut bob, walk) = three_synced_devices(&env).await;
    let backup = env.snapshot_server();
    // As if copied with the server stopped.
    habits_store::ServerStore::open(&backup)
        .unwrap()
        .end_serving()
        .unwrap();
    let stretch = edit_after_backup(&env, &mut phone, &walk).await;
    let alice_before = env.server_state("alice");
    let old_id = phone.server_id().to_owned();

    env.swap_server(Some(&backup)).await;
    assert_eq!(env.server.store.server_id().unwrap(), old_id);
    phone.sync().await.unwrap();
    assert_ne!(phone.server_id(), old_id);
    assert_eq!(phone.resends(), 1);

    sync_all(&mut [&mut tablet, &mut phone, &mut bob]).await;
    env.assert_converged("alice", &[&phone, &tablet]);
    env.assert_converged("bob", &[&bob]);
    assert_eq!(env.server_state("alice"), alice_before);
    assert!(tablet.habit(&stretch).is_some());
}

/// The case the cursor cannot catch, and why the restore runbook rotates
/// the id by hand (`habits-server rotate-server-id`): after restoring an
/// offline copy, the tablet pushes enough to carry the log past the phone's
/// cursor before the phone syncs again.
#[tokio::test]
async fn rotating_the_id_after_a_restore_covers_what_the_cursor_cannot() {
    let mut env = TestEnv::start().await;
    let (mut phone, mut tablet, mut bob, walk) = three_synced_devices(&env).await;
    let backup = env.snapshot_server();
    habits_store::ServerStore::open(&backup)
        .unwrap()
        .end_serving()
        .unwrap();
    let stretch = edit_after_backup(&env, &mut phone, &walk).await;
    let mut alice_before = env.server_state("alice");

    env.swap_server(Some(&backup)).await;
    // The runbook's step.
    env.server.store.rotate_server_id().unwrap();
    let read = tablet
        .habits()
        .into_iter()
        .find(|h| h.name == "Read")
        .unwrap()
        .uuid;
    for d in 1..=20 {
        tablet.toggle(&read, day(d), Entry::YES_MANUAL);
    }
    tablet.sync().await.unwrap();
    assert!(
        tablet.cursor() >= phone.cursor(),
        "the log is past the phone's cursor again: only the id tells"
    );

    sync_all(&mut [&mut phone, &mut tablet, &mut bob]).await;
    env.assert_converged("alice", &[&phone, &tablet]);
    env.assert_converged("bob", &[&bob]);
    assert!(tablet.habit(&stretch).is_some());
    assert_eq!(tablet.habit(&walk).unwrap().name, "Walk 10k");
    // Everything from before, plus the tablet's new entries.
    for change in env.server_state("alice").to_changes() {
        alice_before.apply(&change);
    }
    assert_eq!(env.server_state("alice"), alice_before);
}
