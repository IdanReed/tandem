//! Ports of upstream's `commands/*CommandTest`. A command's `run()` is a
//! local edit (`Mutation`) stamped and applied by the core; the list's
//! `getByPosition` is the display order (category, then position).

use habits_domain::list::{self, Order};
use habits_domain::testing::{FixtureHabit, HabitFixtures};
use habits_domain::{Entry, Frequency, PaletteColor, Reminder, WeekdayList};

use super::harness::Shell;
use crate::effects::TimeResult;
use crate::event::{Event, Internal};
use crate::model::{LocalEdit, Mutation, Pending};

fn shell(habits: &[&FixtureHabit]) -> Shell {
    Shell::new().with_fixtures(habits).not_first_run().start()
}

/// `command.run()`.
fn run(shell: &mut Shell, mutation: Mutation) {
    let now = TimeResult::Now {
        epoch_ms: shell.now_ms,
        utc_offset_ms: shell.utc_offset_ms,
    };
    shell.send(Event::Internal(Box::new(Internal::Now(
        now,
        Pending::Edit(Box::new(LocalEdit::new(mutation))),
    ))));
}

/// `habitList.getByPosition(i).name` for every `i`.
fn by_position(shell: &Shell) -> Vec<String> {
    let items = shell.model.cache.items();
    list::sorted(&items, Order::ByPosition, Order::ByNameAsc, shell.today())
        .into_iter()
        .map(|(h, _)| h.name.clone())
        .collect()
}

#[test]
fn archive_habits_command_test_execute() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();
    let mut shell = shell(&[&habit]);
    let uuid = habit.habit.uuid.clone();
    assert!(!shell.habit(&uuid).archived);
    run(
        &mut shell,
        Mutation::SetArchived {
            habits: vec![uuid.clone()],
            archived: true,
        },
    );
    assert!(shell.habit(&uuid).archived);
}

#[test]
fn change_habit_category_command_test_execute() {
    let mut fixtures = HabitFixtures::default();
    let a = fixtures.create_empty_habit_with("A", PaletteColor(1), 0, "");
    let b = fixtures.create_empty_habit_with("B", PaletteColor(2), 1, "Zebra");
    let c = fixtures.create_empty_habit_with("C", PaletteColor(3), 2, "Apple");
    let mut shell = shell(&[&a, &b, &c]);
    assert_eq!(by_position(&shell), ["A", "C", "B"]);

    run(
        &mut shell,
        Mutation::SetCategory {
            habits: vec![b.habit.uuid.clone()],
            category: "Apple".to_owned(),
        },
    );
    assert_eq!(shell.habit(&b.habit.uuid).category, "Apple");
    assert_eq!(by_position(&shell), ["A", "B", "C"]);

    run(
        &mut shell,
        Mutation::SetCategory {
            habits: vec![c.habit.uuid.clone()],
            category: String::new(),
        },
    );
    assert_eq!(shell.habit(&c.habit.uuid).category, "");
    assert_eq!(by_position(&shell), ["A", "C", "B"]);
}

#[test]
fn change_habit_color_command_test_execute() {
    let mut fixtures = HabitFixtures::default();
    let selected: Vec<FixtureHabit> = (0..3)
        .map(|i| {
            let mut h = fixtures.create_short_habit();
            h.habit.color = PaletteColor(i + 1);
            h
        })
        .collect();
    let mut shell = shell(&selected.iter().collect::<Vec<_>>());
    for (k, h) in selected.iter().enumerate() {
        assert_eq!(shell.habit(&h.habit.uuid).color, PaletteColor(k as i32 + 1));
    }
    run(
        &mut shell,
        Mutation::SetColor {
            habits: selected.iter().map(|h| h.habit.uuid.clone()).collect(),
            color: PaletteColor(0),
        },
    );
    for h in &selected {
        assert_eq!(shell.habit(&h.habit.uuid).color, PaletteColor(0));
    }
}

#[test]
fn create_habit_command_test_execute() {
    let mut fixtures = HabitFixtures::default();
    let mut model = fixtures.create_empty_habit();
    model.habit.name = "New habit".to_owned();
    model.habit.reminder = Some(Reminder {
        hour: 8,
        minute: 30,
        days: WeekdayList::EVERY_DAY,
    });
    let mut shell = shell(&[]);
    assert!(shell.model.cache.habits.is_empty());
    run(
        &mut shell,
        Mutation::CreateHabit {
            habit: Box::new(model.habit.clone()),
        },
    );
    assert_eq!(shell.model.cache.habits.len(), 1);
    let habit = &shell.model.cache.habits[0];
    assert_eq!(habit.name, model.habit.name);
    // copyFrom: every attribute except the identity.
    assert_eq!(habit.reminder, model.habit.reminder);
    assert_eq!(habit.question, model.habit.question);
    assert_ne!(habit.uuid, model.habit.uuid);
    assert_eq!(habit.uuid.len(), 32);
}

#[test]
fn create_habit_appends_after_existing_habits() {
    let mut fixtures = HabitFixtures::default();
    let a = fixtures.create_empty_habit_with("A", PaletteColor(1), 0, "");
    let mut shell = shell(&[&a]);
    let mut model = fixtures.create_empty_habit();
    model.habit.name = "B".to_owned();
    run(
        &mut shell,
        Mutation::CreateHabit {
            habit: Box::new(model.habit),
        },
    );
    assert_eq!(shell.names_by_position(), ["A", "B"]);
}

#[test]
fn create_repetition_command_test_execute() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();
    let mut shell = shell(&[&habit]);
    let uuid = habit.habit.uuid.clone();
    let today = shell.today();
    assert_eq!(shell.original(&uuid, today).value, Entry::YES_MANUAL);
    run(
        &mut shell,
        Mutation::SetEntry {
            habit: uuid.clone(),
            date: today,
            value: 100,
            notes: String::new(),
        },
    );
    assert_eq!(shell.original(&uuid, today).value, 100);
}

#[test]
fn create_repetition_writes_only_changed_registers() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();
    let mut shell = shell(&[&habit]);
    let uuid = habit.habit.uuid.clone();
    let yesterday = shell.today().minus(1);
    let outbox = shell.store.outbox.len();
    // Same value, new notes: one EntryNotes change.
    run(
        &mut shell,
        Mutation::SetEntry {
            habit: uuid.clone(),
            date: yesterday,
            value: Entry::NO,
            notes: "Better".to_owned(),
        },
    );
    assert_eq!(shell.store.outbox.len(), outbox + 1);
    // A day without an entry gets an explicit row, even for UNKNOWN.
    let far = shell.today().minus(100);
    run(
        &mut shell,
        Mutation::SetEntry {
            habit: uuid.clone(),
            date: far,
            value: Entry::UNKNOWN,
            notes: String::new(),
        },
    );
    assert_eq!(shell.store.outbox.len(), outbox + 2);
    assert_eq!(
        shell
            .model
            .cache
            .data(&uuid)
            .unwrap()
            .entries
            .oldest()
            .unwrap()
            .date,
        far
    );
}

#[test]
fn delete_habits_command_test_execute() {
    let mut fixtures = HabitFixtures::default();
    let selected: Vec<FixtureHabit> = (0..3).map(|_| fixtures.create_short_habit()).collect();
    let mut extra = fixtures.create_short_habit();
    extra.habit.name = "extra".to_owned();
    let mut all: Vec<&FixtureHabit> = selected.iter().collect();
    all.push(&extra);
    let mut shell = shell(&all);
    assert_eq!(shell.model.cache.habits.len(), 4);
    run(
        &mut shell,
        Mutation::Delete {
            habits: selected.iter().map(|h| h.habit.uuid.clone()).collect(),
        },
    );
    assert_eq!(shell.model.cache.habits.len(), 1);
    assert_eq!(by_position(&shell), ["extra"]);
}

#[test]
fn edit_habit_command_test_execute() {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_short_habit();
    habit.habit.name = "original".to_owned();
    habit.habit.frequency = Frequency::DAILY;
    habit.recompute();
    let mut modified = fixtures.create_empty_habit();
    modified.habit.copy_from(&habit.habit);
    modified.habit.name = "modified".to_owned();
    let mut shell = shell(&[&habit]);
    let uuid = habit.habit.uuid.clone();
    let today = shell.today();
    let original_score = shell
        .model
        .cache
        .data(&uuid)
        .unwrap()
        .computed
        .score_on(today);
    assert_eq!(shell.habit(&uuid).name, "original");
    run(
        &mut shell,
        Mutation::EditHabit {
            habit: Box::new(modified.habit),
            baseline: None,
        },
    );
    assert_eq!(shell.habit(&uuid).name, "modified");
    assert_eq!(
        shell
            .model
            .cache
            .data(&uuid)
            .unwrap()
            .computed
            .score_on(today),
        original_score
    );
}

#[test]
fn rename_category_command_test_execute() {
    let mut fixtures = HabitFixtures::default();
    let a = fixtures.create_empty_habit_with("A", PaletteColor(1), 0, "Work");
    let b = fixtures.create_empty_habit_with("B", PaletteColor(2), 1, "Work");
    let c = fixtures.create_empty_habit_with("C", PaletteColor(3), 2, "Play");
    let d = fixtures.create_empty_habit_with("D", PaletteColor(4), 3, "Home");
    let mut shell = shell(&[&a, &b, &c, &d]);
    run(
        &mut shell,
        Mutation::RenameCategory {
            old: "Work".to_owned(),
            new: "Play".to_owned(),
        },
    );
    run(
        &mut shell,
        Mutation::RenameCategory {
            old: "Home".to_owned(),
            new: String::new(),
        },
    );
    assert_eq!(shell.habit(&a.habit.uuid).category, "Play");
    assert_eq!(shell.habit(&b.habit.uuid).category, "Play");
    assert_eq!(shell.habit(&c.habit.uuid).category, "Play");
    assert_eq!(shell.habit(&d.habit.uuid).category, "");
    assert_eq!(by_position(&shell), ["D", "A", "B", "C"]);
}

#[test]
fn reorder_habit_command_test_execute() {
    let mut fixtures = HabitFixtures::default();
    let a = fixtures.create_empty_habit_with("A", PaletteColor(1), 0, "");
    let b = fixtures.create_empty_habit_with("B", PaletteColor(2), 1, "");
    let c = fixtures.create_empty_habit_with("C", PaletteColor(3), 2, "");
    let d = fixtures.create_empty_habit_with("D", PaletteColor(4), 3, "");
    let mut shell = shell(&[&a, &b, &c, &d]);
    let reorder = |shell: &mut Shell, habit: &FixtureHabit, reference: &FixtureHabit, before| {
        run(
            shell,
            Mutation::Reorder {
                habit: habit.habit.uuid.clone(),
                reference: Some(reference.habit.uuid.clone()),
                before,
                category: String::new(),
            },
        );
    };
    reorder(&mut shell, &d, &a, true);
    reorder(&mut shell, &b, &c, false);
    reorder(&mut shell, &c, &a, true);
    assert_eq!(by_position(&shell), ["D", "C", "A", "B"]);
    for (name, position) in [("D", 0), ("C", 1), ("A", 2), ("B", 3)] {
        let uuid = shell.uuid_of(name);
        assert_eq!(shell.habit(&uuid).position, position);
    }
}

#[test]
fn reorder_splits_tied_order_keys() {
    // Two devices each created a first habit offline: both have key "V".
    let mut fixtures = HabitFixtures::default();
    let a = fixtures.create_empty_habit_with("A", PaletteColor(1), 0, "");
    let b = fixtures.create_empty_habit_with("B", PaletteColor(2), 1, "");
    let c = fixtures.create_empty_habit_with("C", PaletteColor(3), 2, "");
    let mut shell = Shell::new().with_fixtures(&[&a, &b, &c]).not_first_run();
    for h in [&a, &b] {
        shell.store.state.apply(&habits_sync::Change::Habit {
            habit: h.habit.uuid.clone(),
            field: habits_sync::HabitField::OrderKey("V".to_owned()),
            hlc: habits_sync::Hlc {
                wall_ms: shell.now_ms - 1000,
                counter: 0,
                node: 5,
            },
        });
    }
    let mut shell = shell.start();
    // C between the tied A and B.
    run(
        &mut shell,
        Mutation::Reorder {
            habit: c.habit.uuid.clone(),
            reference: Some(b.habit.uuid.clone()),
            before: true,
            category: String::new(),
        },
    );
    assert_eq!(shell.names_by_position(), ["A", "C", "B"]);
}

#[test]
fn unarchive_habits_command_test_execute_undo_redo() {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_short_habit();
    habit.habit.archived = true;
    let mut shell = shell(&[&habit]);
    let uuid = habit.habit.uuid.clone();
    assert!(shell.habit(&uuid).archived);
    run(
        &mut shell,
        Mutation::SetArchived {
            habits: vec![uuid.clone()],
            archived: false,
        },
    );
    assert!(!shell.habit(&uuid).archived);
}

#[test]
fn one_hlc_tick_per_batch() {
    // ADR 0004: a batch shares one HLC and has one change per register.
    let mut fixtures = HabitFixtures::default();
    let habits: Vec<FixtureHabit> = (0..3).map(|_| fixtures.create_short_habit()).collect();
    let mut shell = shell(&habits.iter().collect::<Vec<_>>());
    let before = shell.store.outbox.len();
    run(
        &mut shell,
        Mutation::SetColor {
            habits: habits.iter().map(|h| h.habit.uuid.clone()).collect(),
            color: PaletteColor(4),
        },
    );
    let batch: Vec<_> = shell.store.outbox[before..]
        .iter()
        .map(|(_, c)| c.hlc())
        .collect();
    assert_eq!(batch.len(), 3);
    assert!(batch.iter().all(|h| *h == batch[0]));
    assert_eq!(batch[0].node, shell.store.node);
}
