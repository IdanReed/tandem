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
            SettingKind::Toggle { checked: false }
        );
        tap(&mut shell, key);
        assert_eq!(
            item_kind(&shell, key),
            SettingKind::Toggle { checked: true }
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
            SettingKind::Toggle { checked: true }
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

/// preferences.xml's Links category: Help & FAQ, (Rate this app: core-6),
/// About, which opens the About screen over Settings.
#[test]
fn links_end_with_about() {
    let mut shell = settings_shell();
    let links = shell.view().settings.unwrap().sections.pop().unwrap();
    assert_eq!(links.title, "Links");
    let rows: Vec<_> = links
        .items
        .iter()
        .map(|i| (i.key, i.title.as_str(), i.summary.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            (SettingKey::Help, "Help & FAQ", ""),
            (SettingKey::About, "About", "")
        ]
    );
    tap(&mut shell, SettingKey::About);
    let view = shell.view();
    assert_eq!(
        view.stack,
        [
            crate::view_model::RouteVm::List,
            crate::view_model::RouteVm::Settings,
            crate::view_model::RouteVm::About
        ]
    );
    assert!(view.about.is_some());
    shell.send(Event::App(AppEvent::Back));
    assert_eq!(
        shell.view().stack.last(),
        Some(&crate::view_model::RouteVm::Settings)
    );
}

/// `about.xml`'s cards with upstream's credits. The links card keeps only
/// upstream's source code, after the attribution: the rest speak for
/// upstream's app (a Play listing, its developer's mailbox, its Crowdin,
/// its privacy policy; deviation core-13).
#[test]
fn about_has_upstreams_credits_and_attribution() {
    let mut shell = settings_shell();
    tap(&mut shell, SettingKey::About);
    let about = shell.view().about.unwrap();
    assert_eq!(about.app_name, "Loop Habit Tracker");
    assert_eq!(about.links_title, "Links");
    let links: Vec<_> = about
        .links
        .iter()
        .map(|l| (l.label.as_str(), l.url.as_str()))
        .collect();
    assert_eq!(
        links,
        [
            (
                "Based on Loop Habit Tracker by Álinson S. Xavier (GPLv3)",
                "https://www.gnu.org/licenses/gpl-3.0.html"
            ),
            (
                "View source code at GitHub",
                "https://github.com/iSoron/uhabits"
            ),
        ]
    );
    // Nothing that mails upstream's developer or needs a store listing.
    assert!(
        about
            .links
            .iter()
            .all(|l| l.url.starts_with("https://") && !l.url.contains("loophabits.org"))
    );
    assert_eq!(about.developers_title, "Developers");
    assert_eq!(about.developers.len(), 15);
    assert_eq!(about.developers[0], "Álinson S. Xavier (@iSoron)");
    assert_eq!(about.contributors.label, "View all contributors…");
    assert_eq!(
        about.contributors.url,
        "https://github.com/iSoron/uhabits/graphs/contributors"
    );
    assert_eq!(about.translators_title, "Translators");
    assert_eq!(about.translators.len(), 44);
    assert_eq!(about.translators[0].language, "Bahasa Indonesia");
    assert_eq!(
        about
            .translators
            .iter()
            .map(|t| t.names.len())
            .sum::<usize>(),
        172
    );
}

/// The server URL dialog's text and validation error.
fn server_url_dialog(shell: &Shell) -> (String, Option<String>) {
    match shell.view().dialog {
        Some(DialogVm::TextInput { text, error, .. }) => (text, error),
        other => panic!("expected the server URL dialog, got {other:?}"),
    }
}

fn confirm_text(shell: &mut Shell, text: &str) {
    shell.send(Event::Dialog(DialogEvent::TextConfirmed {
        text: text.to_owned(),
    }));
}

/// Release builds take only https: plain HTTP would carry the bearer token
/// and every habit in the clear. A refused URL keeps the dialog open, with
/// the text as typed and the reason under it (upstream's `EditText.error`).
#[test]
fn server_url_must_be_https_in_a_release_build() {
    let mut shell = settings_shell();
    tap(&mut shell, SettingKey::ServerUrl);
    assert_eq!(
        server_url_dialog(&shell),
        ("https://habits.svc.idanreed.com".to_owned(), None)
    );
    for refused in [
        " http://localhost:8080/ ",
        "http://habits.svc.idanreed.com",
        "habits.svc.idanreed.com",
        "ftp://habits.example",
        "https://",
    ] {
        confirm_text(&mut shell, refused);
        assert_eq!(
            server_url_dialog(&shell),
            (
                refused.to_owned(),
                Some("Must be an https:// URL".to_owned())
            ),
            "{refused}"
        );
        assert_eq!(shell.store.prefs.get(keys::SYNC_SERVER_URL), None);
    }
    // Cancel keeps the stored URL.
    shell.send(Event::Dialog(DialogEvent::Dismissed { notes: None }));
    assert!(shell.view().dialog.is_none());
    assert_eq!(shell.store.prefs.get(keys::SYNC_SERVER_URL), None);

    tap(&mut shell, SettingKey::ServerUrl);
    assert_eq!(server_url_dialog(&shell).1, None, "a fresh dialog");
    confirm_text(&mut shell, " https://habits.example:8443/ ");
    assert!(shell.view().dialog.is_none());
    assert_eq!(
        shell.store.prefs.get(keys::SYNC_SERVER_URL).unwrap(),
        "https://habits.example:8443"
    );
    // A blank field changes nothing.
    tap(&mut shell, SettingKey::ServerUrl);
    confirm_text(&mut shell, "  ");
    assert!(shell.view().dialog.is_none());
    assert_eq!(
        shell.store.prefs.get(keys::SYNC_SERVER_URL).unwrap(),
        "https://habits.example:8443"
    );
}

/// Debug builds also take http, for habits-server on the development
/// machine (docs/dev-oidc.md).
#[test]
fn a_debug_build_also_takes_an_http_server_url() {
    let mut shell = Shell::new().not_first_run();
    shell.platform.debug_build = true;
    let mut shell = shell.start();
    shell.send(Event::List(ListEvent::OpenSettings));
    tap(&mut shell, SettingKey::ServerUrl);
    confirm_text(&mut shell, " http://localhost:8080/ ");
    assert!(shell.view().dialog.is_none());
    assert_eq!(
        shell.store.prefs.get(keys::SYNC_SERVER_URL).unwrap(),
        "http://localhost:8080"
    );
    tap(&mut shell, SettingKey::ServerUrl);
    assert_eq!(
        server_url_dialog(&shell),
        ("http://localhost:8080".to_owned(), None)
    );
    confirm_text(&mut shell, "ftp://habits.example");
    assert_eq!(
        server_url_dialog(&shell),
        (
            "ftp://habits.example".to_owned(),
            Some("Must be an http:// or https:// URL".to_owned())
        )
    );
    assert_eq!(
        shell.store.prefs.get(keys::SYNC_SERVER_URL).unwrap(),
        "http://localhost:8080"
    );
}

fn item(shell: &Shell, key: SettingKey) -> Option<crate::view_model::SettingItemVm> {
    shell
        .view()
        .settings
        .unwrap()
        .sections
        .into_iter()
        .flat_map(|s| s.items)
        .find(|i| i.key == key)
}

#[test]
fn the_sign_in_server_is_a_debug_build_setting() {
    // Release builds: no row, and the key does nothing.
    let mut shell = settings_shell();
    assert!(item(&shell, SettingKey::AuthServer).is_none());
    tap(&mut shell, SettingKey::AuthServer);
    assert!(shell.view().dialog.is_none());

    let mut shell = Shell::new().not_first_run();
    shell.platform.debug_build = true;
    let mut shell = shell.start();
    shell.send(Event::List(ListEvent::OpenSettings));
    let row = item(&shell, SettingKey::AuthServer).expect("the sign-in server row");
    assert_eq!(row.title, "Sign-in server");
    assert_eq!(
        row.kind,
        SettingKind::Choice {
            value: crate::prefs::DEFAULT_AUTH_ISSUER.to_owned()
        }
    );
    assert!(row.enabled);
    tap(&mut shell, SettingKey::AuthServer);
    match shell.view().dialog {
        Some(DialogVm::AuthServer {
            issuer, client_id, ..
        }) => {
            assert_eq!(issuer.text, crate::prefs::DEFAULT_AUTH_ISSUER);
            assert_eq!(client_id.text, "habits");
        }
        other => panic!("expected the sign-in server dialog, got {other:?}"),
    }
    shell.send(Event::Dialog(DialogEvent::AuthServerSaved {
        issuer: " http://127.0.0.1:10411/application/o/habits/ ".to_owned(),
        client_id: "habits-dev".to_owned(),
    }));
    assert!(shell.view().dialog.is_none());
    assert_eq!(
        shell.store.prefs.get(keys::AUTH_ISSUER).unwrap(),
        "http://127.0.0.1:10411/application/o/habits/"
    );
    // Signing in uses it.
    tap(&mut shell, SettingKey::SignIn);
    assert!(shell.auth_log.iter().any(|op| matches!(
        op,
        crate::effects::AuthOperation::SignIn { issuer, client_id, .. }
            if issuer == "http://127.0.0.1:10411/application/o/habits/" && client_id == "habits-dev"
    )));
    // A blank field restores the default.
    tap(&mut shell, SettingKey::AuthServer);
    shell.send(Event::Dialog(DialogEvent::AuthServerSaved {
        issuer: String::new(),
        client_id: " ".to_owned(),
    }));
    assert_eq!(
        shell.store.prefs.get(keys::AUTH_ISSUER).unwrap(),
        crate::prefs::DEFAULT_AUTH_ISSUER
    );
    assert_eq!(
        shell.store.prefs.get(keys::AUTH_CLIENT_ID).unwrap(),
        "habits"
    );
}

#[test]
fn the_sign_in_server_is_fixed_while_signed_in() {
    let mut shell = Shell::new().not_first_run();
    shell.platform.debug_build = true;
    shell.stored_session = Some(crate::effects::AuthSession {
        access_token: "a".to_owned(),
        refresh_token: "r".to_owned(),
        expires_at_ms: i64::MAX / 2,
        token_endpoint: "https://auth.example/token".to_owned(),
        username: "idan".to_owned(),
        email: "idan@example.com".to_owned(),
    });
    let mut shell = shell.start();
    shell.send(Event::List(ListEvent::OpenSettings));
    assert!(!item(&shell, SettingKey::AuthServer).unwrap().enabled);
    tap(&mut shell, SettingKey::AuthServer);
    assert!(shell.view().dialog.is_none());
}

#[test]
fn back_leaves_settings() {
    let mut shell = settings_shell();
    shell.send(Event::App(AppEvent::Back));
    assert!(shell.view().settings.is_none());
    assert!(shell.view().back_exits_app);
}
