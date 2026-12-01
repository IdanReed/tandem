//! Port of `ListHabitsBehaviorTest` (uhabits-core commonTest). The mocked
//! `Screen` calls become view-model and effect assertions; habit ids are
//! uuids.

use habits_domain::testing::HabitFixtures;
use habits_domain::{Entry, PaletteColor};

use super::harness::Shell;
use crate::effects::{IoOperation, IoResult, PlatformOperation};
use crate::event::{DialogEvent, Event, ListEvent, SettingKey, SettingsEvent};
use crate::model::Route;
use crate::prefs::keys;
use crate::strings;
use crate::view_model::{DialogVm, RouteVm};

/// `setUp`: habit1 = createShortHabit, habit2 = createNumericalHabit.
fn set_up() -> (Shell, String, String) {
    let mut fixtures = HabitFixtures::default();
    let habit1 = fixtures.create_short_habit();
    let habit2 = fixtures.create_numerical_habit();
    let shell = Shell::new()
        .with_fixtures(&[&habit1, &habit2])
        .not_first_run()
        .start();
    let (h1, h2) = (habit1.habit.uuid.clone(), habit2.habit.uuid.clone());
    (shell, h1, h2)
}

#[test]
fn test_on_edit() {
    let (mut shell, _, habit2) = set_up();
    let today = shell.today();
    shell.send(Event::List(ListEvent::CellTapped {
        uuid: habit2.clone(),
        date: today.0,
        x: 0.0,
        y: 0.0,
    }));
    // screen.showNumberPopup(0.1, "", any())
    match shell.view().dialog {
        Some(DialogVm::Number { value, notes, .. }) => {
            assert_eq!(value, "0.1");
            assert_eq!(notes, "");
        }
        other => panic!("expected the number popup, got {other:?}"),
    }
    // capturedPicker.onNumberPicked(100.0, "")
    shell.send(Event::Dialog(DialogEvent::NumberSaved {
        text: "100".to_owned(),
        notes: String::new(),
    }));
    assert_eq!(shell.computed(&habit2, today).value, 100_000);
}

#[test]
fn test_on_export_csv() {
    let (mut shell, _, _) = set_up();
    shell.io_log.clear();
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::ExportCsv,
    }));
    // One archive, every habit selected, then screen.showSendFileScreen.
    let export = shell
        .io_log
        .iter()
        .find_map(|op| match op {
            IoOperation::ExportCsv {
                path,
                habits,
                selected,
                ..
            } => Some((path.clone(), habits.len(), selected.clone())),
            _ => None,
        })
        .expect("a CSV export");
    assert_eq!(export.0, "/data/files/CSV/Loop Habits CSV 2015-01-25.zip");
    assert_eq!(export.1, 2);
    assert_eq!(export.2, vec![0, 1]);
    assert!(shell.platform_log.contains(&PlatformOperation::ShareFile {
        path: export.0,
        mime_type: "application/zip".to_owned(),
    }));
}

#[test]
fn test_on_export_csv_fail() {
    let (mut shell, _, _) = set_up();
    shell.io_handler = Box::new(|op| match op {
        IoOperation::ExportCsv { .. } => Some(IoResult::Failed("not writable".to_owned())),
        other => super::harness::default_io(other),
    });
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::ExportCsv,
    }));
    assert_eq!(shell.messages(), vec![strings::COULD_NOT_EXPORT.to_owned()]);
}

#[test]
fn test_on_habit_click() {
    let (mut shell, habit1, _) = set_up();
    shell.send(Event::List(ListEvent::HabitClicked {
        uuid: habit1.clone(),
    }));
    assert_eq!(
        shell.model.top(),
        &Route::Detail {
            uuid: habit1.clone()
        }
    );
    let view = shell.view();
    assert_eq!(view.stack, vec![RouteVm::List, RouteVm::Detail]);
    assert_eq!(view.detail.unwrap().uuid, habit1);
}

#[test]
fn test_reorder_habit() {
    let (mut shell, habit1, habit2) = set_up();
    assert_eq!(shell.names_by_position(), ["Wake up early", "Run"]);
    // behavior.reorderHabit(habit2, habit1, placeBefore = true, "")
    shell.send(Event::List(ListEvent::Reorder { from: 1, to: 0 }));
    assert_eq!(shell.names_by_position(), ["Run", "Wake up early"]);
    assert_eq!(shell.habit(&habit2).position, 0);
    assert_eq!(shell.habit(&habit1).position, 1);
}

/// Sets both habits' categories (habit1 "A", habit2 "B").
fn categorise(shell: &mut Shell, habit1: &str, habit2: &str) {
    for (uuid, category) in [(habit1, "A"), (habit2, "B")] {
        shell.send(Event::List(ListEvent::HabitLongPressed {
            uuid: uuid.to_owned(),
        }));
        shell.send(Event::List(ListEvent::CategorizeSelected));
        shell.send(Event::Dialog(DialogEvent::TextConfirmed {
            text: category.to_owned(),
        }));
    }
}

#[test]
fn test_reorder_habit_cross_category() {
    let (mut shell, habit1, habit2) = set_up();
    categorise(&mut shell, &habit1, &habit2);
    // Rows: [A] habit1, [B] habit2. Drag habit2 (row 3) onto row 1: the
    // header above is "A" and habit1 is below → before habit1, category A.
    shell.send(Event::List(ListEvent::Reorder { from: 3, to: 1 }));
    assert_eq!(shell.habit(&habit2).category, "A");
    assert_eq!(shell.names_by_position(), ["Run", "Wake up early"]);
}

#[test]
fn test_reorder_habit_ref_id_null_category_only() {
    let (mut shell, habit1, habit2) = set_up();
    categorise(&mut shell, &habit1, &habit2);
    // behavior.reorderHabit(habit2, null, false, "A"): category only.
    shell.send(Event::Internal(Box::new(crate::event::Internal::Now(
        crate::effects::TimeResult::Now {
            epoch_ms: shell.now_ms,
            utc_offset_ms: 0,
        },
        crate::model::Pending::Edit(Box::new(crate::model::LocalEdit::new(
            crate::model::Mutation::Reorder {
                habit: habit2.clone(),
                reference: None,
                before: false,
                category: "A".to_owned(),
            },
        ))),
    ))));
    assert_eq!(shell.habit(&habit2).category, "A");
    assert_eq!(shell.names_by_position(), ["Wake up early", "Run"]);
}

#[test]
fn test_on_rename_category() {
    let (mut shell, habit1, habit2) = set_up();
    categorise(&mut shell, &habit1, &habit2);
    shell.send(Event::List(ListEvent::CategoryLongPressed {
        name: "A".to_owned(),
    }));
    // screen.showCategoryInput("Old", callback)
    match shell.view().dialog {
        Some(DialogVm::TextInput { text, .. }) => assert_eq!(text, "A"),
        other => panic!("expected the category input, got {other:?}"),
    }
    shell.send(Event::Dialog(DialogEvent::TextConfirmed {
        text: "New".to_owned(),
    }));
    assert_eq!(shell.habit(&habit1).category, "New");
    assert_eq!(shell.habit(&habit2).category, "B");
}

#[test]
fn test_on_startup_first_launch() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_short_habit();
    let shell = Shell::new().with_fixtures(&[&habit]).start();
    // prefs.isFirstRun = false; prefs.updateLastHint(-1, today); intro.
    assert!(!shell.model.prefs.is_first_run());
    assert_eq!(shell.model.prefs.last_hint_number(), -1);
    assert_eq!(shell.model.prefs.last_hint_date(), Some(shell.today()));
    assert_eq!(shell.view().stack, vec![RouteVm::List, RouteVm::Intro]);
    // …and it was persisted.
    assert_eq!(shell.store.prefs.get(keys::FIRST_RUN).unwrap(), "false");
}

#[test]
fn test_on_startup_not_first_launch() {
    let (shell, _, _) = set_up();
    assert_eq!(shell.model.prefs.launch_count(), 1);
    assert_eq!(shell.store.prefs.get(keys::LAUNCH_COUNT).unwrap(), "1");
    assert_eq!(shell.view().stack, vec![RouteVm::List]);
}

#[test]
fn test_on_toggle() {
    let (mut shell, habit1, _) = set_up();
    let today = shell.today();
    assert!(shell.computed(&habit1, today).completed);
    // behavior.onToggle(habit1, today, NO, "", 0, 0): a long press toggles
    // (short toggle off), and YES_MANUAL's next value is NO.
    shell.send(Event::List(ListEvent::CellLongPressed {
        uuid: habit1.clone(),
        date: today.0,
        x: 0.0,
        y: 0.0,
    }));
    assert_eq!(shell.original(&habit1, today).value, Entry::NO);
    assert!(!shell.computed(&habit1, today).completed);
}

#[test]
fn toggle_to_yes_shows_confetti_at_the_tap() {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_empty_habit();
    habit.habit.color = PaletteColor(5);
    let mut shell = Shell::new()
        .with_fixtures(&[&habit])
        .not_first_run()
        .start();
    let uuid = habit.habit.uuid.clone();
    let today = shell.today().0;
    shell.take_platform();
    shell.send(Event::List(ListEvent::CellLongPressed {
        uuid: uuid.clone(),
        date: today,
        x: 10.0,
        y: 20.0,
    }));
    assert!(
        shell
            .take_platform()
            .contains(&PlatformOperation::Confetti {
                color: 5,
                x: 10.0,
                y: 20.0
            })
    );
    // Not at (0, 0), and not with animations disabled.
    shell.send(Event::List(ListEvent::CellLongPressed {
        uuid: uuid.clone(),
        date: today - 1,
        x: 0.0,
        y: 0.0,
    }));
    assert!(
        !shell
            .take_platform()
            .iter()
            .any(|p| matches!(p, PlatformOperation::Confetti { .. }))
    );
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::DisableAnimations,
    }));
    shell.send(Event::List(ListEvent::CellLongPressed {
        uuid,
        date: today - 2,
        x: 10.0,
        y: 20.0,
    }));
    assert!(
        !shell
            .take_platform()
            .iter()
            .any(|p| matches!(p, PlatformOperation::Confetti { .. }))
    );
}

#[test]
fn short_toggle_swaps_tap_and_long_press() {
    let (mut shell, habit1, _) = set_up();
    let today = shell.today();
    // Default: a tap opens the checkmark popup.
    shell.send(Event::List(ListEvent::CellTapped {
        uuid: habit1.clone(),
        date: today.0,
        x: 0.0,
        y: 0.0,
    }));
    assert!(matches!(
        shell.view().dialog,
        Some(DialogVm::Checkmark { .. })
    ));
    shell.send(Event::Dialog(DialogEvent::Dismissed { notes: None }));
    assert_eq!(shell.view().dialog, None);
    assert_eq!(shell.original(&habit1, today).value, Entry::YES_MANUAL);

    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::ShortToggle,
    }));
    shell.send(Event::List(ListEvent::CellTapped {
        uuid: habit1.clone(),
        date: today.0,
        x: 0.0,
        y: 0.0,
    }));
    assert_eq!(shell.original(&habit1, today).value, Entry::NO);
    shell.send(Event::List(ListEvent::CellLongPressed {
        uuid: habit1,
        date: today.0,
        x: 0.0,
        y: 0.0,
    }));
    assert!(matches!(
        shell.view().dialog,
        Some(DialogVm::Checkmark { .. })
    ));
}

#[test]
fn checkmark_popup_saves_value_and_changed_notes() {
    let (mut shell, habit1, _) = set_up();
    let day = shell.today().minus(1);
    // Yesterday: NO with notes "Sick".
    assert_eq!(shell.original(&habit1, day).notes, "Sick");
    shell.send(Event::List(ListEvent::CellTapped {
        uuid: habit1.clone(),
        date: day.0,
        x: 0.0,
        y: 0.0,
    }));
    shell.send(Event::Dialog(DialogEvent::CheckmarkPicked {
        choice: crate::event::CheckmarkChoice::Yes,
        notes: "  Better  ".to_owned(),
    }));
    let e = shell.original(&habit1, day);
    assert_eq!((e.value, e.notes.as_str()), (Entry::YES_MANUAL, "Better"));

    // Dismissing with edited notes keeps the value, saves the notes.
    shell.send(Event::List(ListEvent::CellTapped {
        uuid: habit1.clone(),
        date: day.0,
        x: 0.0,
        y: 0.0,
    }));
    shell.send(Event::Dialog(DialogEvent::Dismissed {
        notes: Some("Much better".to_owned()),
    }));
    let e = shell.original(&habit1, day);
    assert_eq!(
        (e.value, e.notes.as_str()),
        (Entry::YES_MANUAL, "Much better")
    );
}

#[test]
fn number_popup_skip_unknown_and_unparseable() {
    let (mut shell, _, habit2) = set_up();
    let today = shell.today();
    let open = |shell: &mut Shell| {
        shell.send(Event::List(ListEvent::CellTapped {
            uuid: habit2.clone(),
            date: today.0,
            x: 0.0,
            y: 0.0,
        }));
    };
    open(&mut shell);
    shell.send(Event::Dialog(DialogEvent::NumberSkipped {
        notes: String::new(),
    }));
    assert_eq!(shell.original(&habit2, today).value, Entry::SKIP);
    open(&mut shell);
    shell.send(Event::Dialog(DialogEvent::NumberUnknown {
        notes: String::new(),
    }));
    assert_eq!(shell.original(&habit2, today).value, Entry::UNKNOWN);
    // An empty field is UNKNOWN; junk keeps the original value.
    open(&mut shell);
    shell.send(Event::Dialog(DialogEvent::NumberSaved {
        text: "2.5".to_owned(),
        notes: "ok".to_owned(),
    }));
    assert_eq!(shell.original(&habit2, today).value, 2_500);
    open(&mut shell);
    shell.send(Event::Dialog(DialogEvent::NumberSaved {
        text: "abc".to_owned(),
        notes: "ok".to_owned(),
    }));
    assert_eq!(shell.original(&habit2, today).value, 2_500);
    open(&mut shell);
    shell.send(Event::Dialog(DialogEvent::NumberSaved {
        text: String::new(),
        notes: "ok".to_owned(),
    }));
    assert_eq!(shell.original(&habit2, today).value, Entry::UNKNOWN);
}
