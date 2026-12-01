//! Port of `ListHabitsMenuBehaviorTest`. The seven cases M1 deferred
//! (filters persisted in preferences, navigation, theme) plus the sort and
//! search cases at the core level (the domain tests cover the pure order
//! toggles). The mocked adapter's filter is observed through the rows.

use habits_domain::list::Order;
use habits_domain::testing::HabitFixtures;

use super::harness::Shell;
use crate::effects::PlatformOperation;
use crate::event::{AppEvent, Event, ListEvent};
use crate::prefs::{self, keys};
use crate::screens::list::HELP_URL;
use crate::view_model::{ListRowVm, RouteVm, SortArrow, SortKind};

/// Three habits: completed today, archived, and neither.
fn shell_with(prefs: &[(&str, &str)]) -> Shell {
    let mut fixtures = HabitFixtures::default();
    let completed = fixtures.create_short_habit(); // "Wake up early", done today
    let mut archived =
        fixtures.create_empty_habit_with("Archived", habits_domain::PaletteColor(2), 1, "");
    archived.habit.archived = true;
    let open = fixtures.create_empty_habit_with("Open", habits_domain::PaletteColor(3), 2, "");
    let mut shell = Shell::new()
        .with_fixtures(&[&completed, &archived, &open])
        .not_first_run();
    for (k, v) in prefs {
        shell = shell.with_pref(k, v);
    }
    shell.start()
}

fn visible(shell: &Shell) -> Vec<String> {
    shell
        .view()
        .list
        .rows
        .into_iter()
        .filter_map(|r| match r {
            ListRowVm::Habit(h) => Some(h.name),
            ListRowVm::Category { .. } => None,
        })
        .collect()
}

#[test]
fn test_initial_filter() {
    let shell = shell_with(&[
        (keys::SHOW_ARCHIVED, "true"),
        (keys::SHOW_COMPLETED, "true"),
    ]);
    assert_eq!(visible(&shell), ["Wake up early", "Archived", "Open"]);
    let shell = shell_with(&[
        (keys::SHOW_ARCHIVED, "false"),
        (keys::SHOW_COMPLETED, "false"),
    ]);
    assert_eq!(visible(&shell), ["Open"]);
}

#[test]
fn test_on_sort_by_color() {
    let mut shell = shell_with(&[]);
    shell.send(Event::List(ListEvent::SortByColor));
    assert_eq!(shell.model.list.sort.primary, Order::ByColorAsc);
    assert_eq!(
        shell.store.prefs.get(keys::DEFAULT_ORDER).unwrap(),
        "BY_COLOR_ASC"
    );
    let menu = shell.view().list.menu;
    let color = menu
        .sort
        .iter()
        .find(|s| s.kind == SortKind::ByColor)
        .unwrap();
    assert_eq!(color.arrow, Some(SortArrow::Down));
}

#[test]
fn test_on_sort_manually() {
    let mut shell = shell_with(&[(keys::DEFAULT_ORDER, "BY_NAME_ASC")]);
    shell.send(Event::List(ListEvent::SortManually));
    assert_eq!(shell.model.list.sort.primary, Order::ByPosition);
    assert!(shell.view().list.can_reorder);
}

#[test]
fn test_on_sort_score() {
    let mut shell = shell_with(&[]);
    shell.send(Event::List(ListEvent::SortByScore));
    assert_eq!(shell.model.list.sort.primary, Order::ByScoreDesc);
}

#[test]
fn test_on_sort_name() {
    let mut shell = shell_with(&[]);
    shell.send(Event::List(ListEvent::SortByName));
    assert_eq!(shell.model.list.sort.primary, Order::ByNameAsc);
    assert!(!shell.view().list.can_reorder);
}

#[test]
fn test_on_sort_status() {
    let mut shell = shell_with(&[(keys::DEFAULT_ORDER, "BY_NAME_ASC")]);
    shell.send(Event::List(ListEvent::SortByStatus));
    assert_eq!(shell.model.list.sort.primary, Order::ByStatusAsc);
    assert_eq!(shell.model.list.sort.secondary, Order::ByNameAsc);
    assert_eq!(
        shell
            .store
            .prefs
            .get(keys::DEFAULT_SECONDARY_ORDER)
            .unwrap(),
        "BY_NAME_ASC"
    );
}

#[test]
fn test_on_sort_status_toggle() {
    let mut shell = shell_with(&[
        (keys::DEFAULT_ORDER, "BY_STATUS_ASC"),
        (keys::DEFAULT_SECONDARY_ORDER, "BY_COLOR_ASC"),
    ]);
    shell.send(Event::List(ListEvent::SortByStatus));
    assert_eq!(shell.model.list.sort.primary, Order::ByStatusDesc);
    // verify(notCalled) { adapter.secondaryOrder = any() }
    assert_eq!(shell.model.list.sort.secondary, Order::ByColorAsc);
    assert_eq!(
        shell
            .store
            .prefs
            .get(keys::DEFAULT_SECONDARY_ORDER)
            .unwrap(),
        "BY_COLOR_ASC"
    );
}

#[test]
fn test_on_toggle_show_archived() {
    let mut shell = shell_with(&[]);
    assert_eq!(visible(&shell), ["Wake up early", "Open"]);
    shell.send(Event::List(ListEvent::ToggleShowArchived));
    assert!(shell.model.prefs.show_archived());
    assert_eq!(shell.store.prefs.get(keys::SHOW_ARCHIVED).unwrap(), "true");
    assert_eq!(visible(&shell), ["Wake up early", "Archived", "Open"]);
    assert!(!shell.view().list.menu.hide_archived.checked);
    shell.send(Event::List(ListEvent::ToggleShowArchived));
    assert_eq!(visible(&shell), ["Wake up early", "Open"]);
    assert!(shell.view().list.menu.hide_archived.checked);
}

#[test]
fn test_on_toggle_show_completed() {
    let mut shell = shell_with(&[]);
    shell.send(Event::List(ListEvent::ToggleShowCompleted));
    assert!(!shell.model.prefs.show_completed());
    assert_eq!(visible(&shell), ["Open"]);
    shell.send(Event::List(ListEvent::ToggleShowCompleted));
    assert_eq!(visible(&shell), ["Wake up early", "Open"]);
}

#[test]
fn hide_completed_hides_entered_habits_with_question_marks() {
    // With question marks, "hide completed" hides habits with any entry
    // today; the menu says "Hide entered" (also with skips enabled).
    let mut shell = shell_with(&[(keys::UNKNOWN_ENABLED, "true")]);
    assert_eq!(shell.view().list.menu.hide_completed.label, "Hide entered");
    shell.send(Event::List(ListEvent::ToggleShowCompleted));
    assert_eq!(visible(&shell), ["Open"]);
    let shell = shell_with(&[(keys::SKIP_ENABLED, "true")]);
    assert_eq!(shell.view().list.menu.hide_completed.label, "Hide entered");
    let shell = shell_with(&[]);
    assert_eq!(
        shell.view().list.menu.hide_completed.label,
        "Hide completed"
    );
}

#[test]
fn test_on_view_about() {
    let mut shell = shell_with(&[]);
    shell.send(Event::List(ListEvent::OpenAbout));
    let view = shell.view();
    assert_eq!(view.stack, vec![RouteVm::List, RouteVm::About]);
    assert_eq!(view.about.unwrap().version, "Version 0.1.0");
    shell.send(Event::App(AppEvent::Back));
    assert_eq!(shell.view().stack, vec![RouteVm::List]);
}

#[test]
fn test_on_view_faq() {
    let mut shell = shell_with(&[]);
    shell.take_platform();
    shell.send(Event::List(ListEvent::OpenHelp));
    assert_eq!(
        shell.take_platform(),
        vec![PlatformOperation::OpenUrl {
            url: HELP_URL.to_owned()
        }]
    );
}

#[test]
fn test_on_view_settings() {
    let mut shell = shell_with(&[]);
    shell.send(Event::List(ListEvent::OpenSettings));
    let view = shell.view();
    assert_eq!(view.stack, vec![RouteVm::List, RouteVm::Settings]);
    assert!(view.settings.is_some());
}

#[test]
fn test_on_toggle_night_mode() {
    let mut shell = shell_with(&[]);
    assert!(!shell.view().theme.dark);
    shell.send(Event::List(ListEvent::ToggleNightMode));
    assert_eq!(shell.model.prefs.theme(), prefs::THEME_DARK);
    assert!(shell.view().theme.dark);
    assert!(shell.view().list.menu.night_mode.checked);
    shell.send(Event::List(ListEvent::ToggleNightMode));
    assert_eq!(shell.model.prefs.theme(), prefs::THEME_AUTOMATIC);
    assert!(!shell.view().theme.dark);
}

#[test]
fn night_mode_toggle_follows_the_system_theme() {
    // ThemeSwitcher.toggleNightMode with a dark system theme.
    let mut shell = shell_with(&[]);
    shell.send(Event::App(AppEvent::SystemThemeChanged { dark: true }));
    assert!(shell.view().theme.dark);
    shell.send(Event::List(ListEvent::ToggleNightMode));
    assert_eq!(shell.model.prefs.theme(), prefs::THEME_LIGHT);
    assert!(!shell.view().theme.dark);
    shell.send(Event::List(ListEvent::ToggleNightMode));
    assert_eq!(shell.model.prefs.theme(), prefs::THEME_AUTOMATIC);
    assert!(shell.view().theme.dark);
}

#[test]
fn test_on_search_query_changed() {
    let mut shell = shell_with(&[]);
    shell.send(Event::List(ListEvent::OpenSearch));
    shell.send(Event::List(ListEvent::SearchChanged {
        query: "yoga".to_owned(),
    }));
    assert_eq!(
        crate::screens::list::matcher(&shell.model).search_query,
        "yoga"
    );
    assert_eq!(shell.view().list.search.unwrap().query, "yoga");
    assert!(visible(&shell).is_empty());
    shell.send(Event::List(ListEvent::SearchChanged {
        query: "wake".to_owned(),
    }));
    assert_eq!(visible(&shell), ["Wake up early"]);
    shell.send(Event::App(AppEvent::Back));
    assert!(shell.view().list.search.is_none());
    assert_eq!(visible(&shell), ["Wake up early", "Open"]);
}
