//! Port of `ShowHabitMenuPresenterTest`, plus the rest of the menu
//! (`canArchive`, archive/unarchive messages, delete then close) and the
//! history editor (`HistoryCardPresenter`).

use habits_domain::Entry;
use habits_domain::testing::HabitFixtures;

use super::harness::Shell;
use crate::effects::{IoOperation, PlatformOperation};
use crate::event::{DetailEvent, DialogEvent, Event, ListEvent, SettingKey, SettingsEvent};
use crate::view_model::{DialogVm, RouteVm};
use crate::views::show::ShowMenuAction;

fn set_up() -> (Shell, String) {
    let mut fixtures = HabitFixtures::default();
    let other = fixtures.create_empty_habit();
    let habit = fixtures.create_short_habit();
    let mut shell = Shell::new()
        .with_fixtures(&[&other, &habit])
        .not_first_run()
        .start();
    let uuid = habit.habit.uuid.clone();
    shell.send(Event::List(ListEvent::HabitClicked { uuid: uuid.clone() }));
    (shell, uuid)
}

#[test]
fn test_on_edit_habit() {
    let (mut shell, uuid) = set_up();
    shell.send(Event::Detail(DetailEvent::Menu {
        action: ShowMenuAction::Edit,
    }));
    let view = shell.view();
    assert_eq!(
        view.stack,
        vec![RouteVm::List, RouteVm::Detail, RouteVm::Edit]
    );
    assert_eq!(shell.model.edit.as_ref().unwrap().habit, Some(uuid));
    assert_eq!(view.edit.unwrap().name.text, "Wake up early");
}

#[test]
fn test_on_export() {
    let (mut shell, _) = set_up();
    shell.io_log.clear();
    shell.send(Event::Detail(DetailEvent::Menu {
        action: ShowMenuAction::Export,
    }));
    // ExportCSVTask(habitList, listOf(habit), outputDir): one archive with
    // the whole list and only this habit selected.
    let (habits, selected) = shell
        .io_log
        .iter()
        .find_map(|op| match op {
            IoOperation::ExportCsv {
                habits, selected, ..
            } => Some((habits.clone(), selected.clone())),
            _ => None,
        })
        .expect("a CSV export");
    assert_eq!(habits.len(), 2);
    assert_eq!(selected, vec![1]);
    assert_eq!(habits[1].0.name, "Wake up early");
    assert!(
        shell
            .platform_log
            .iter()
            .any(|p| matches!(p, PlatformOperation::ShareFile { .. }))
    );
}

#[test]
fn archive_and_unarchive_from_the_menu() {
    let (mut shell, uuid) = set_up();
    let actions = |shell: &Shell| -> Vec<ShowMenuAction> {
        shell
            .view()
            .detail
            .unwrap()
            .menu
            .iter()
            .map(|m| m.action)
            .collect()
    };
    // canArchive / canUnarchive.
    assert_eq!(
        actions(&shell),
        [
            ShowMenuAction::Export,
            ShowMenuAction::Archive,
            ShowMenuAction::Delete,
            ShowMenuAction::Edit
        ]
    );
    shell.send(Event::Detail(DetailEvent::Menu {
        action: ShowMenuAction::Archive,
    }));
    assert!(shell.habit(&uuid).archived);
    assert!(actions(&shell).contains(&ShowMenuAction::Unarchive));
    assert!(!actions(&shell).contains(&ShowMenuAction::Archive));
    shell.send(Event::Detail(DetailEvent::Menu {
        action: ShowMenuAction::Unarchive,
    }));
    assert!(!shell.habit(&uuid).archived);
    assert_eq!(shell.messages(), ["Habit archived", "Habit unarchived"]);
}

#[test]
fn delete_then_close() {
    let (mut shell, uuid) = set_up();
    shell.send(Event::Detail(DetailEvent::Menu {
        action: ShowMenuAction::Delete,
    }));
    assert!(matches!(
        shell.view().dialog,
        Some(DialogVm::Confirm { .. })
    ));
    shell.send(Event::Dialog(DialogEvent::Confirmed));
    assert!(shell.model.cache.habit(&uuid).is_none());
    assert_eq!(shell.view().stack, vec![RouteVm::List]);
}

#[test]
fn history_editor_presses() {
    // onDateShortPress: popup (short toggle off); onDateLongPress: toggle.
    let (mut shell, uuid) = set_up();
    let day = shell.today().minus(1);
    shell.take_platform();
    shell.send(Event::Detail(DetailEvent::HistoryTapped { date: day.0 }));
    assert!(matches!(
        shell.view().dialog,
        Some(DialogVm::Checkmark { .. })
    ));
    assert_eq!(shell.take_platform(), vec![PlatformOperation::Haptic]);
    shell.send(Event::Dialog(DialogEvent::Dismissed { notes: None }));
    shell.send(Event::Detail(DetailEvent::HistoryLongPressed {
        date: day.0,
    }));
    assert_eq!(shell.original(&uuid, day).value, Entry::YES_MANUAL);
    // With short toggle on, it's the other way round.
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::List(ListEvent::OpenSettings));
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::ShortToggle,
    }));
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::List(ListEvent::HabitClicked { uuid: uuid.clone() }));
    shell.send(Event::Detail(DetailEvent::HistoryTapped { date: day.0 }));
    assert_eq!(shell.original(&uuid, day).value, Entry::NO);
    shell.send(Event::Detail(DetailEvent::HistoryLongPressed {
        date: day.0,
    }));
    assert!(matches!(
        shell.view().dialog,
        Some(DialogVm::Checkmark { .. })
    ));
}

#[test]
fn spinner_positions_are_preferences() {
    let (mut shell, _) = set_up();
    shell.send(Event::Detail(DetailEvent::ScoreSpinnerChanged {
        position: 3,
    }));
    shell.send(Event::Detail(DetailEvent::BarSpinnerChanged {
        position: 2,
    }));
    assert_eq!(shell.model.prefs.score_card_spinner_position(), 3);
    assert_eq!(shell.model.prefs.bar_card_bool_spinner_position(), 2);
}
