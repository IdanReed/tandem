//! Port of `ListHabitsSelectionMenuBehaviorTest`. The mocked adapter's
//! selection is made with long presses; `can*` are the selection view
//! model's flags.

use habits_domain::PaletteColor;
use habits_domain::testing::HabitFixtures;

use super::harness::Shell;
use crate::event::DialogEvent;
use crate::event::{AppEvent, Event, ListEvent};
use crate::prefs::keys;
use crate::view_model::{DialogVm, RouteVm};

/// `setUp`: habit1 (archived), habit2, habit3 — all `createShortHabit`.
fn set_up() -> (Shell, String, String, String) {
    let mut fixtures = HabitFixtures::default();
    let mut habit1 = fixtures.create_short_habit();
    habit1.habit.archived = true;
    let habit2 = fixtures.create_short_habit();
    let habit3 = fixtures.create_short_habit();
    let shell = Shell::new()
        .with_fixtures(&[&habit1, &habit2, &habit3])
        .not_first_run()
        // Archived habits must be visible to be selected.
        .with_pref(keys::SHOW_ARCHIVED, "true")
        .start();
    (
        shell,
        habit1.habit.uuid.clone(),
        habit2.habit.uuid.clone(),
        habit3.habit.uuid.clone(),
    )
}

fn select(shell: &mut Shell, habits: &[&str]) {
    shell.send(Event::List(ListEvent::ClearSelection));
    for h in habits {
        shell.send(Event::List(ListEvent::HabitLongPressed {
            uuid: (*h).to_owned(),
        }));
    }
}

#[test]
fn can_archive() {
    let (mut shell, habit1, habit2, habit3) = set_up();
    select(&mut shell, &[&habit1, &habit2]);
    assert!(!shell.view().list.selection.unwrap().can_archive);
    select(&mut shell, &[&habit2, &habit3]);
    assert!(shell.view().list.selection.unwrap().can_archive);
}

#[test]
fn can_edit() {
    let (mut shell, habit1, habit2, _) = set_up();
    select(&mut shell, &[&habit1]);
    assert!(shell.view().list.selection.unwrap().can_edit);
    select(&mut shell, &[&habit1, &habit2]);
    assert!(!shell.view().list.selection.unwrap().can_edit);
}

#[test]
fn can_unarchive() {
    let (mut shell, habit1, habit2, _) = set_up();
    select(&mut shell, &[&habit1, &habit2]);
    assert!(!shell.view().list.selection.unwrap().can_unarchive);
    select(&mut shell, &[&habit1]);
    assert!(shell.view().list.selection.unwrap().can_unarchive);
}

#[test]
fn on_archive_habits() {
    let (mut shell, _, habit2, _) = set_up();
    assert!(!shell.habit(&habit2).archived);
    select(&mut shell, &[&habit2]);
    shell.send(Event::List(ListEvent::ArchiveSelected));
    assert!(shell.habit(&habit2).archived);
    assert!(shell.view().list.selection.is_none());
    assert_eq!(shell.messages(), vec!["Habit archived".to_owned()]);
}

#[test]
fn on_change_color() {
    let (mut shell, habit1, habit2, _) = set_up();
    assert_eq!(shell.habit(&habit1).color, PaletteColor(8));
    assert_eq!(shell.habit(&habit2).color, PaletteColor(8));
    select(&mut shell, &[&habit1, &habit2]);
    shell.send(Event::List(ListEvent::ChangeColorOfSelected));
    match shell.view().dialog {
        Some(DialogVm::ColorPicker { selected, .. }) => assert_eq!(selected, 8),
        other => panic!("expected the colour picker, got {other:?}"),
    }
    // Upstream picks PaletteColor(30), outside the palette; replicated
    // changes are bounded to it (deviation core-2), so 3 here.
    shell.send(Event::Dialog(DialogEvent::ColorPicked { color: 3 }));
    assert_eq!(shell.habit(&habit1).color, PaletteColor(3));
    assert_eq!(shell.habit(&habit2).color, PaletteColor(3));
    assert!(shell.view().list.selection.is_none());
}

/// Categorise the selection via the dialog; returns the prefilled text.
fn change_category(shell: &mut Shell, habits: &[&str], answer: &str) -> String {
    select(shell, habits);
    shell.send(Event::List(ListEvent::CategorizeSelected));
    let current = match shell.view().dialog {
        Some(DialogVm::TextInput { text, .. }) => text,
        other => panic!("expected the category input, got {other:?}"),
    };
    shell.send(Event::Dialog(DialogEvent::TextConfirmed {
        text: answer.to_owned(),
    }));
    current
}

fn set_categories(shell: &mut Shell, pairs: &[(&str, &str)]) {
    for (uuid, category) in pairs {
        change_category(shell, &[uuid], category);
    }
}

#[test]
fn on_change_category_all_share_category_prefills_it() {
    let (mut shell, habit1, habit2, _) = set_up();
    set_categories(&mut shell, &[(&habit1, "Health"), (&habit2, "Health")]);
    let current = change_category(&mut shell, &[&habit1, &habit2], "Health");
    assert_eq!(current, "Health");
    assert_eq!(shell.habit(&habit1).category, "Health");
    assert_eq!(shell.habit(&habit2).category, "Health");
    assert!(shell.view().list.selection.is_none());
}

#[test]
fn on_change_category_mixed_categories_prefills_first_non_empty() {
    let (mut shell, habit1, habit2, _) = set_up();
    set_categories(&mut shell, &[(&habit1, "Health"), (&habit2, "Work")]);
    let current = change_category(&mut shell, &[&habit1, &habit2], "Gym");
    assert_eq!(current, "Health");
    assert_eq!(shell.habit(&habit1).category, "Gym");
    assert_eq!(shell.habit(&habit2).category, "Gym");
}

#[test]
fn on_change_category_first_selected_empty_prefills_later_non_empty() {
    let (mut shell, habit1, habit2, _) = set_up();
    set_categories(&mut shell, &[(&habit2, "Work")]);
    let current = change_category(&mut shell, &[&habit1, &habit2], "Work");
    assert_eq!(current, "Work");
    assert_eq!(shell.habit(&habit1).category, "Work");
    assert_eq!(shell.habit(&habit2).category, "Work");
}

#[test]
fn on_change_category_all_categories_empty_prefills_empty() {
    let (mut shell, habit1, habit2, _) = set_up();
    let current = change_category(&mut shell, &[&habit1, &habit2], "Gym");
    assert_eq!(current, "");
    assert_eq!(shell.habit(&habit1).category, "Gym");
    assert_eq!(shell.habit(&habit2).category, "Gym");
}

#[test]
fn on_change_category_clear_confirms_empty() {
    let (mut shell, habit1, habit2, _) = set_up();
    set_categories(&mut shell, &[(&habit1, "Health"), (&habit2, "Health")]);
    change_category(&mut shell, &[&habit1, &habit2], "");
    assert_eq!(shell.habit(&habit1).category, "");
    assert_eq!(shell.habit(&habit2).category, "");
    assert!(shell.view().list.selection.is_none());
}

#[test]
fn on_delete_habits() {
    let (mut shell, habit1, _, _) = set_up();
    select(&mut shell, &[&habit1]);
    shell.send(Event::List(ListEvent::DeleteSelected));
    match shell.view().dialog {
        Some(DialogVm::Confirm { title, .. }) => assert_eq!(title, "Delete habit?"),
        other => panic!("expected the delete confirmation, got {other:?}"),
    }
    shell.send(Event::Dialog(DialogEvent::Confirmed));
    assert!(shell.model.cache.habit(&habit1).is_none());
    assert!(shell.store.state.habit(&habit1).unwrap().deleted.value);
    assert!(shell.view().list.selection.is_none());
}

#[test]
fn delete_can_be_cancelled() {
    let (mut shell, habit1, _, _) = set_up();
    select(&mut shell, &[&habit1]);
    shell.send(Event::List(ListEvent::DeleteSelected));
    shell.send(Event::App(AppEvent::Back));
    assert!(shell.view().dialog.is_none());
    assert!(shell.model.cache.habit(&habit1).is_some());
}

#[test]
fn on_edit_habits() {
    let (mut shell, habit1, habit2, _) = set_up();
    select(&mut shell, &[&habit1, &habit2]);
    shell.send(Event::List(ListEvent::EditSelected));
    // screen.showEditHabitsScreen(selected): the first one is edited.
    let view = shell.view();
    assert_eq!(view.stack, vec![RouteVm::List, RouteVm::Edit]);
    assert_eq!(shell.model.edit.as_ref().unwrap().habit, Some(habit1));
    assert!(view.list.selection.is_none());
}

#[test]
fn on_unarchive_habits() {
    let (mut shell, habit1, _, _) = set_up();
    assert!(shell.habit(&habit1).archived);
    select(&mut shell, &[&habit1]);
    shell.send(Event::List(ListEvent::UnarchiveSelected));
    assert!(!shell.habit(&habit1).archived);
    assert_eq!(shell.messages(), vec!["Habit unarchived".to_owned()]);
}

#[test]
fn clicks_toggle_the_selection_while_selecting() {
    // HabitCardListController: in selection mode a click toggles; the last
    // deselect leaves selection mode; then clicks open the habit again.
    let (mut shell, _, habit2, habit3) = set_up();
    select(&mut shell, &[&habit2]);
    shell.send(Event::List(ListEvent::HabitClicked {
        uuid: habit3.clone(),
    }));
    assert_eq!(shell.view().list.selection.unwrap().title, "2");
    shell.send(Event::List(ListEvent::HabitClicked {
        uuid: habit2.clone(),
    }));
    shell.send(Event::List(ListEvent::HabitClicked {
        uuid: habit3.clone(),
    }));
    assert!(shell.view().list.selection.is_none());
    shell.send(Event::List(ListEvent::HabitClicked { uuid: habit3 }));
    assert_eq!(shell.view().stack, vec![RouteVm::List, RouteVm::Detail]);
}
