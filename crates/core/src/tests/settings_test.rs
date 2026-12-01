//! The settings screen: every PLAN §5 preference toggles, persists with
//! `Store::SetPref` and survives a restart.

use habits_domain::DayOfWeek;
use habits_domain::testing::HabitFixtures;

use super::harness::Shell;
use crate::effects::PlatformOperation;
use crate::event::{
    AppEvent, DialogEvent, Event, ListEvent, PlatformKind, SettingKey, SettingsEvent,
};
use crate::prefs::keys;
use crate::view_model::{DialogVm, SettingKind};

fn tap(shell: &mut Shell, key: SettingKey) {
    shell.send(Event::Settings(SettingsEvent::Tapped { key }));
}

fn settings_shell() -> Shell {
    let mut shell = Shell::new().not_first_run().start();
    shell.send(Event::List(ListEvent::OpenSettings));
    shell
}

fn item_kind(shell: &Shell, key: SettingKey) -> SettingKind {
    shell
        .view()
        .settings
        .unwrap()
        .sections
        .into_iter()
        .flat_map(|s| s.items)
        .find(|i| i.key == key)
        .unwrap_or_else(|| panic!("no {key:?} item"))
        .kind
}

#[test]
fn switches_toggle_and_persist() {
    let switches = [
        (SettingKey::ShortToggle, keys::SHORT_TOGGLE),
        (SettingKey::MidnightDelay, keys::MIDNIGHT_DELAY),
        (SettingKey::SkipEnabled, keys::SKIP_ENABLED),
        (SettingKey::QuestionMarks, keys::UNKNOWN_ENABLED),
        (SettingKey::ReverseDays, keys::CHECKMARK_REVERSE_ORDER),
        (SettingKey::PureBlack, keys::PURE_BLACK),
        (SettingKey::DisableAnimations, keys::DISABLE_ANIMATION),
        (SettingKey::StickyNotifications, keys::STICKY_NOTIFICATIONS),
    ];
    let mut shell = settings_shell();
    for (key, pref) in switches {
        assert_eq!(
            item_kind(&shell, key),
            SettingKind::Switch { checked: false }
        );
        tap(&mut shell, key);
        assert_eq!(
            item_kind(&shell, key),
            SettingKind::Switch { checked: true }
        );
        assert_eq!(
            shell.store.prefs.get(pref).map(String::as_str),
            Some("true"),
            "{key:?}"
        );
    }
    // A restart reads them back.
    let store = shell.store.clone();
    let mut restarted = Shell::new();
    restarted.store = store;
    let mut restarted = restarted.start();
    restarted.send(Event::List(ListEvent::OpenSettings));
    for (key, _) in switches {
        assert_eq!(
            item_kind(&restarted, key),
            SettingKind::Switch { checked: true }
        );
    }
    assert!(restarted.view().list.reverse_days);
}

#[test]
fn theme_choice() {
    let mut shell = settings_shell();
    tap(&mut shell, SettingKey::Theme);
    match shell.view().dialog {
        Some(DialogVm::Options {
            options, selected, ..
        }) => {
            assert_eq!(options, ["Same as system", "Light", "Dark"]);
            assert_eq!(selected, Some(0));
        }
        other => panic!("expected options, got {other:?}"),
    }
    shell.send(Event::Dialog(DialogEvent::OptionPicked { index: 2 }));
    assert!(shell.view().theme.dark);
    tap(&mut shell, SettingKey::PureBlack);
    assert!(shell.view().theme.pure_black);
    assert_eq!(
        item_kind(&shell, SettingKey::Theme),
        SettingKind::Choice {
            value: "Dark".to_owned()
        }
    );
}

#[test]
fn widget_opacity_choice_updates_widgets() {
    let mut shell = settings_shell();
    let pushed = shell.widgets_log.len();
    tap(&mut shell, SettingKey::WidgetOpacity);
    shell.send(Event::Dialog(DialogEvent::OptionPicked { index: 3 }));
    assert_eq!(shell.store.prefs.get(keys::WIDGET_OPACITY).unwrap(), "102");
    assert_eq!(
        item_kind(&shell, SettingKey::WidgetOpacity),
        SettingKind::Choice {
            value: "40%".to_owned()
        }
    );
    assert_eq!(shell.widgets_log.len(), pushed + 1);
}

#[test]
fn first_weekday_choice_recomputes() {
    let mut fixtures = HabitFixtures::default();
    let habit = fixtures.create_long_habit();
    let mut shell = Shell::new()
        .with_fixtures(&[&habit])
        .not_first_run()
        .start();
    shell.send(Event::List(ListEvent::OpenSettings));
    // Locale default: Sunday (summary "Sunday", index 1 in the Saturday-first list).
    assert_eq!(
        item_kind(&shell, SettingKey::FirstWeekday),
        SettingKind::Choice {
            value: "Sunday".to_owned()
        }
    );
    tap(&mut shell, SettingKey::FirstWeekday);
    match shell.view().dialog {
        Some(DialogVm::Options {
            options, selected, ..
        }) => {
            assert_eq!(options[0], "Saturday");
            assert_eq!(selected, Some(1));
        }
        other => panic!("expected options, got {other:?}"),
    }
    shell.send(Event::Dialog(DialogEvent::OptionPicked { index: 2 }));
    assert_eq!(shell.store.prefs.get(keys::FIRST_WEEKDAY).unwrap(), "2");
    assert_eq!(shell.model.first_weekday(), DayOfWeek::Monday);
    assert_eq!(
        shell.model.cache.clock.unwrap().first_weekday,
        DayOfWeek::Monday
    );
}

#[test]
fn android_only_items() {
    let shell = settings_shell();
    let titles: Vec<String> = shell
        .view()
        .settings
        .unwrap()
        .sections
        .into_iter()
        .map(|s| s.title)
        .collect();
    assert_eq!(
        titles,
        ["Interface", "Reminder", "Database", "Account", "Links"]
    );
    let mut shell = Shell::new().not_first_run();
    shell.platform.kind = PlatformKind::Ios;
    let mut shell = shell.start();
    shell.send(Event::List(ListEvent::OpenSettings));
    let titles: Vec<String> = shell
        .view()
        .settings
        .unwrap()
        .sections
        .into_iter()
        .map(|s| s.title)
        .collect();
    assert_eq!(titles, ["Interface", "Database", "Account", "Links"]);
}

#[test]
fn actions() {
    let mut shell = settings_shell();
    shell.take_platform();
    tap(&mut shell, SettingKey::CustomizeNotifications);
    tap(&mut shell, SettingKey::Help);
    tap(&mut shell, SettingKey::ImportData);
    assert_eq!(
        shell.take_platform(),
        vec![
            PlatformOperation::OpenNotificationSettings,
            PlatformOperation::OpenUrl {
                url: "http://loophabits.org/faq.html".to_owned()
            },
            PlatformOperation::PickFile {
                mime_types: vec!["*/*".to_owned()]
            },
        ]
    );
}

#[test]
fn server_url() {
    let mut shell = settings_shell();
    tap(&mut shell, SettingKey::ServerUrl);
    match shell.view().dialog {
        Some(DialogVm::TextInput { text, .. }) => {
            assert_eq!(text, "https://habits.svc.idanreed.com");
        }
        other => panic!("expected text input, got {other:?}"),
    }
    shell.send(Event::Dialog(DialogEvent::TextConfirmed {
        text: " http://localhost:8080/ ".to_owned(),
    }));
    assert_eq!(
        shell.store.prefs.get(keys::SYNC_SERVER_URL).unwrap(),
        "http://localhost:8080"
    );
}

#[test]
fn back_leaves_settings() {
    let mut shell = settings_shell();
    shell.send(Event::App(AppEvent::Back));
    assert!(shell.view().settings.is_none());
    assert!(shell.view().back_exits_app);
}
