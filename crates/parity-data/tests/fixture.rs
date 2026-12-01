//! The committed `fixtures/parity` files must match what the generator
//! writes today. Compared by content (rows), not bytes, so a SQLite upgrade
//! that only changes the file header doesn't count as drift.
//! Regenerate with `cargo run -p habits-parity-data`.

use std::fs;
use std::path::{Path, PathBuf};

use habits_domain::{Entry, Frequency, HabitType, TargetType};
use habits_parity_data::{DB_FILE, MANIFEST_FILE, Manifest, habits, manifest, today};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/parity")
}

const REGENERATE: &str = "fixtures/parity is stale: run `cargo run -p habits-parity-data`";

#[test]
fn fixture_is_current() {
    let tmp = tempfile::tempdir().unwrap();
    habits_parity_data::write_fixtures(tmp.path()).unwrap();

    let committed = fs::read_to_string(fixture_dir().join(MANIFEST_FILE)).expect(REGENERATE);
    let fresh = fs::read_to_string(tmp.path().join(MANIFEST_FILE)).unwrap();
    assert_eq!(committed, fresh, "{REGENERATE}");

    let committed = habits_io::read_loop_db(&fixture_dir().join(DB_FILE)).expect(REGENERATE);
    let fresh = habits_io::read_loop_db(&tmp.path().join(DB_FILE)).unwrap();
    assert_eq!(committed, fresh, "{REGENERATE}");
}

#[test]
fn generation_is_deterministic() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    habits_parity_data::write_fixtures(a.path()).unwrap();
    habits_parity_data::write_fixtures(b.path()).unwrap();
    for file in [DB_FILE, MANIFEST_FILE] {
        assert_eq!(
            fs::read(a.path().join(file)).unwrap(),
            fs::read(b.path().join(file)).unwrap(),
            "{file} differs between two runs"
        );
    }
}

/// The brief's coverage list, so a later edit can't silently drop a case.
#[test]
fn dataset_covers_the_required_cases() {
    let all = habits();
    let hs: Vec<_> = all.iter().map(|p| &p.fixture).collect();
    let yes_no = |f: Frequency| {
        hs.iter()
            .any(|h| h.habit.habit_type == HabitType::YesNo && h.habit.frequency == f)
    };
    assert!(yes_no(Frequency::DAILY), "yes/no daily");
    assert!(yes_no(Frequency::THREE_TIMES_PER_WEEK), "yes/no 3x/week");
    assert!(
        hs.iter().any(|h| h.habit.is_numerical()
            && h.habit.target_type == TargetType::AtLeast
            && h.habit.frequency == Frequency::WEEKLY),
        "numerical AT_LEAST weekly"
    );
    assert!(
        hs.iter()
            .any(|h| h.habit.is_numerical() && h.habit.target_type == TargetType::AtMost),
        "numerical AT_MOST"
    );
    assert!(hs.iter().any(|h| h.habit.archived), "archived");
    let categories: std::collections::BTreeSet<_> =
        hs.iter().map(|h| h.habit.category.as_str()).collect();
    assert!(categories.len() >= 3, "uncategorised plus categories");
    let entries = |h: &&habits_domain::testing::FixtureHabit| h.original_entries.get_known();
    assert!(
        hs.iter()
            .any(|h| entries(h).iter().any(|e| !e.notes.is_empty())),
        "notes"
    );
    assert!(
        hs.iter()
            .any(|h| entries(h).iter().any(|e| e.value == Entry::SKIP)),
        "skips"
    );
    assert!(hs.iter().any(|h| h.original_entries.is_empty()), "empty");
    assert!(
        hs.iter().any(|h| h
            .original_entries
            .oldest()
            .is_some_and(|e| e.date.days_until(today()) > 365)),
        "a history longer than a year"
    );

    // The hide-completed screens need both kinds among visible habits.
    let m: Manifest = manifest(&all);
    let visible = m.habits.iter().filter(|h| !h.archived);
    let (done, open): (Vec<_>, Vec<_>) = visible.partition(|h| h.completed_today);
    assert!(!done.is_empty() && !open.is_empty());
    // Ids are what the capture scripts navigate by.
    let ids: Vec<i64> = m.habits.iter().map(|h| h.id).collect();
    assert_eq!(ids, (1..=m.habits.len() as i64).collect::<Vec<_>>());
}
