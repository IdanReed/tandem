//! insta JSON snapshots of the app's ViewModels, exported to
//! `fixtures/viewmodels/` for the shells' screenshot tests (PLAN §6 fixture
//! contract). B4's detail, widget and notification fixtures live next to
//! them (`views/tests/snapshots_test.rs`).
//!
//! The file prefix names the type: `app__` → `ViewModel`, `list__` →
//! `ListVm`, `edit__` → `EditVm`, `settings__` → `SettingsVm`, `dialog__` →
//! `DialogVm`, `intro__` → `IntroVm`, `about__` → `AboutVm`, `sync__` →
//! `SyncVm`.
//!
//! After an intended ViewModel change:
//!
//! ```sh
//! cargo insta review -p habits-core                                     # snapshots
//! UPDATE_VIEWMODEL_FIXTURES=1 cargo nextest run -p habits-core exported  # fixtures
//! ```

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use habits_domain::testing::{FixtureHabit, HabitFixtures};
use habits_domain::{Entry, PaletteColor, Reminder, TargetType, WeekdayList};
use serde::Serialize;

use super::harness::Shell;
use crate::effects::{AuthResult, AuthSession};
use crate::event::{
    DialogEvent, EditEvent, Event, ListEvent, NotificationEvent, SettingKey, SettingsEvent,
};
use crate::prefs::keys;

/// File-name prefixes this module owns in `fixtures/viewmodels/`.
const PREFIXES: [&str; 8] = [
    "app__",
    "list__",
    "edit__",
    "settings__",
    "dialog__",
    "intro__",
    "about__",
    "sync__",
];

struct Cases(Vec<(String, String)>);

impl Cases {
    fn add(&mut self, name: &str, vm: &impl Serialize) {
        let json = serde_json::to_string_pretty(vm).expect("ViewModels serialize to JSON");
        self.0.push((name.to_owned(), json));
    }
}

/// A realistic list: categories, yes/no and measurable habits, an archived
/// one (hidden by default), done and not done today.
fn habits() -> Vec<FixtureHabit> {
    let mut f = HabitFixtures::default();
    let mut wake = f.create_short_habit();
    wake.habit.color = PaletteColor(0);
    let mut run = f.create_numerical_habit();
    run.habit.category = "Health".to_owned();
    let mut long = f.create_long_habit();
    long.habit.name = "Meditate".to_owned();
    long.habit.category = "Health".to_owned();
    long.habit.reminder = Some(Reminder {
        hour: 7,
        minute: 30,
        days: WeekdayList::EVERY_DAY,
    });
    long.original_entries.add(Entry::with_notes(
        f.clock.today.minus(2),
        Entry::YES_MANUAL,
        "Felt good",
    ));
    long.recompute();
    let mut coffee = f.create_empty_numerical_habit(TargetType::AtMost);
    coffee.habit.name = "Coffee".to_owned();
    coffee.habit.unit = "cups".to_owned();
    coffee.habit.category = "Work".to_owned();
    coffee.habit.color = PaletteColor(16);
    coffee
        .original_entries
        .add(Entry::new(f.clock.today, 1_000));
    coffee.recompute();
    let mut old = f.create_empty_habit_with("Learn Latin", PaletteColor(13), 4, "Work");
    old.habit.archived = true;
    vec![wake, run, long, coffee, old]
}

fn shell_with(prefs: &[(&str, &str)]) -> Shell {
    let habits = habits();
    let mut shell = Shell::new()
        .with_fixtures(&habits.iter().collect::<Vec<_>>())
        .not_first_run();
    for (k, v) in prefs {
        shell = shell.with_pref(k, v);
    }
    shell.start()
}

fn session() -> AuthSession {
    AuthSession {
        access_token: "access".to_owned(),
        refresh_token: "refresh".to_owned(),
        expires_at_ms: i64::MAX / 2,
        token_endpoint: "https://auth.example/token".to_owned(),
        username: "idan".to_owned(),
        email: "idan@example.com".to_owned(),
    }
}

/// Every snapshot, by fixture name.
fn cases() -> Vec<(String, String)> {
    let mut c = Cases(Vec::new());

    // ── list ──
    let shell = Shell::new().not_first_run().start();
    c.add("list__empty", &shell.view().list);
    c.add("app__empty", &shell.view());

    let mut shell = shell_with(&[]);
    c.add("list__habits", &shell.view().list);
    shell.send(Event::List(ListEvent::ToggleShowArchived));
    shell.send(Event::List(ListEvent::SortByName));
    c.add("list__sorted_with_archived", &shell.view().list);

    let shell = shell_with(&[
        (keys::UNKNOWN_ENABLED, "true"),
        (keys::SKIP_ENABLED, "true"),
        (keys::CHECKMARK_REVERSE_ORDER, "true"),
    ]);
    c.add("list__question_marks_reversed", &shell.view().list);

    let mut shell = shell_with(&[(keys::SHOW_COMPLETED, "false")]);
    c.add("list__hide_completed", &shell.view().list);
    shell.send(Event::List(ListEvent::ToggleShowCompleted));
    let run = shell.uuid_of("Run");
    let wake = shell.uuid_of("Wake up early");
    shell.send(Event::List(ListEvent::HabitLongPressed {
        uuid: run.clone(),
    }));
    shell.send(Event::List(ListEvent::HabitLongPressed {
        uuid: wake.clone(),
    }));
    c.add("list__selection", &shell.view().list);
    shell.send(Event::List(ListEvent::ClearSelection));
    shell.send(Event::List(ListEvent::OpenSearch));
    shell.send(Event::List(ListEvent::SearchChanged {
        query: "wake".to_owned(),
    }));
    c.add("list__search", &shell.view().list);

    let yesterday = habits_domain::LocalDate::from_ymd(2015, 1, 24)
        .unix_time_ms()
        .to_string();
    let mut shell = shell_with(&[
        (keys::LAST_HINT_NUMBER, "-1"),
        (keys::LAST_HINT_TIMESTAMP, &yesterday),
    ]);
    c.add("list__hint", &shell.view().list);
    c.add("app__list", &shell.view());

    // ── dialogs ──
    let today = shell.today().0;
    shell.send(Event::List(ListEvent::CreateHabit));
    c.add("dialog__habit_type", &shell.view().dialog);
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::List(ListEvent::CellTapped {
        uuid: wake.clone(),
        date: today - 1,
        x: 0.0,
        y: 0.0,
    }));
    c.add("dialog__checkmark", &shell.view().dialog);
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::List(ListEvent::CellTapped {
        uuid: run.clone(),
        date: today,
        x: 0.0,
        y: 0.0,
    }));
    c.add("dialog__number", &shell.view().dialog);
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::List(ListEvent::HabitLongPressed {
        uuid: run.clone(),
    }));
    shell.send(Event::List(ListEvent::ChangeColorOfSelected));
    c.add("dialog__color_picker", &shell.view().dialog);
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::List(ListEvent::CategorizeSelected));
    c.add("dialog__category", &shell.view().dialog);
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::List(ListEvent::HabitLongPressed {
        uuid: wake.clone(),
    }));
    shell.send(Event::List(ListEvent::DeleteSelected));
    c.add("dialog__confirm_delete", &shell.view().dialog);
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::List(ListEvent::ClearSelection));
    shell.send(Event::Notification(NotificationEvent::Snooze {
        habit: wake.clone(),
    }));
    c.add("dialog__snooze_picker", &shell.view().dialog);
    shell.send(Event::App(crate::event::AppEvent::Back));

    // ── edit ──
    shell.send(Event::List(ListEvent::CreateHabit));
    shell.send(Event::Dialog(DialogEvent::HabitTypePicked {
        numerical: false,
    }));
    c.add("edit__new_yes_no", &shell.view().edit);
    shell.send(Event::Edit(EditEvent::PickFrequency));
    c.add("dialog__frequency", &shell.view().dialog);
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::Edit(EditEvent::PickReminderTime));
    c.add("dialog__time", &shell.view().dialog);
    shell.send(Event::Dialog(DialogEvent::TimeSet {
        hour: 21,
        minute: 0,
    }));
    shell.send(Event::Edit(EditEvent::PickReminderDays));
    c.add("dialog__weekdays", &shell.view().dialog);
    shell.send(Event::Dialog(DialogEvent::WeekdaysPicked {
        days: vec![false, false, true, true, true, true, true],
    }));
    shell.send(Event::Edit(EditEvent::Save {
        name: String::new(),
        question: String::new(),
        notes: String::new(),
        category: String::new(),
        unit: String::new(),
        target: String::new(),
    }));
    c.add("edit__validation_error", &shell.view().edit);
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::List(ListEvent::CreateHabit));
    shell.send(Event::Dialog(DialogEvent::HabitTypePicked {
        numerical: true,
    }));
    c.add("edit__new_measurable", &shell.view().edit);
    shell.send(Event::App(crate::event::AppEvent::Back));
    let meditate = shell.uuid_of("Meditate");
    shell.send(Event::List(ListEvent::HabitLongPressed { uuid: meditate }));
    shell.send(Event::List(ListEvent::EditSelected));
    c.add("edit__existing_with_reminder", &shell.view().edit);
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::List(ListEvent::HabitLongPressed { uuid: run }));
    shell.send(Event::List(ListEvent::EditSelected));
    c.add("edit__existing_measurable", &shell.view().edit);
    shell.send(Event::Edit(EditEvent::PickFrequency));
    c.add("dialog__numerical_frequency", &shell.view().dialog);
    shell.send(Event::App(crate::event::AppEvent::Back));
    shell.send(Event::App(crate::event::AppEvent::Back));

    // ── settings, sync, intro, about ──
    shell.send(Event::List(ListEvent::OpenSettings));
    c.add("settings__signed_out", &shell.view().settings);
    c.add("sync__signed_out", &shell.view().sync);
    shell.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::FirstWeekday,
    }));
    c.add("dialog__first_weekday", &shell.view().dialog);
    shell.send(Event::App(crate::event::AppEvent::Back));
    // Debug builds: the sign-in server.
    let mut debug = Shell::new().not_first_run();
    debug.platform.debug_build = true;
    let mut debug = debug.start();
    debug.send(Event::List(ListEvent::OpenSettings));
    debug.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::AuthServer,
    }));
    c.add("dialog__auth_server", &debug.view().dialog);

    // With a public backup folder picked (the signed-out one has none).
    let mut signed_in = Shell::new()
        .not_first_run()
        .with_pref(
            crate::prefs::keys::PUBLIC_BACKUP_FOLDER,
            "content://com.android.externalstorage.documents/tree/primary%3ADownload",
        )
        .with_pref(
            crate::prefs::keys::PUBLIC_BACKUP_FOLDER_LABEL,
            "/storage/emulated/0/Download",
        );
    signed_in.stored_session = Some(session());
    let mut signed_in = signed_in.start();
    signed_in.resolve_http(|_| {
        super::harness::json_response(
            200,
            &habits_sync::SyncResponse {
                cursor: 0,
                changes: Vec::new(),
                server_id: String::new(),
            },
        )
    });
    signed_in.send(Event::List(ListEvent::OpenSettings));
    c.add("settings__signed_in", &signed_in.view().settings);
    c.add("sync__idle", &signed_in.view().sync);
    signed_in.send(Event::Settings(SettingsEvent::Tapped {
        key: SettingKey::SignOut,
    }));
    c.add("dialog__confirm_sign_out", &signed_in.view().dialog);
    let mut offline = Shell::new().not_first_run();
    offline.stored_session = Some(session());
    offline.sign_in_result = AuthResult::Cancelled;
    let mut offline = offline.start();
    offline.resolve_http(|_| {
        crux_http::protocol::HttpResult::Err(crux_http::HttpError::Io("offline".to_owned()))
    });
    c.add("sync__offline", &offline.view().sync);
    // A cold start before the stored session is read.
    let mut loading = Shell::new().not_first_run();
    loading.park_auth_load = true;
    let loading = loading.start();
    c.add("sync__loading", &loading.view().sync);

    let intro = Shell::new().start();
    c.add("intro__first_run", &intro.view().intro);
    c.add("app__first_run", &intro.view());
    let mut about = Shell::new().not_first_run().start();
    about.send(Event::List(ListEvent::OpenAbout));
    c.add("about__default", &about.view().about);

    c.0
}

#[test]
fn viewmodel_snapshots() {
    for (name, json) in cases() {
        insta::assert_snapshot!(name.as_str(), json);
    }
}

#[test]
fn case_names_are_unique_and_prefixed() {
    let cases = cases();
    let names: BTreeSet<&str> = cases.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names.len(), cases.len());
    assert!(
        names
            .iter()
            .all(|n| PREFIXES.iter().any(|p| n.starts_with(p)))
    );
}

/// `fixtures/viewmodels/{app,list,edit,…}__*.json` must equal the current
/// ViewModels. `UPDATE_VIEWMODEL_FIXTURES=1` rewrites them.
#[test]
fn exported_app_fixtures_are_current() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/viewmodels");
    let update = std::env::var_os("UPDATE_VIEWMODEL_FIXTURES").is_some();
    if update {
        fs::create_dir_all(&dir).unwrap();
    }
    let cases = cases();
    let mut stale = Vec::new();
    for (name, json) in &cases {
        let path = dir.join(format!("{name}.json"));
        let expected = format!("{json}\n");
        if fs::read_to_string(&path).ok().as_deref() == Some(expected.as_str()) {
            continue;
        }
        if update {
            fs::write(&path, expected).unwrap();
        } else {
            stale.push(format!("{name}.json"));
        }
    }
    let names: BTreeSet<String> = cases.iter().map(|(n, _)| format!("{n}.json")).collect();
    for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        let ours = PREFIXES.iter().any(|p| file.starts_with(p)) && file.ends_with(".json");
        if ours && !names.contains(&file) {
            if update {
                fs::remove_file(entry.path()).unwrap();
            } else {
                stale.push(format!("{file} (no longer produced)"));
            }
        }
    }
    assert!(
        stale.is_empty(),
        "stale ViewModel fixtures in fixtures/viewmodels/: {stale:?}\n\
         regenerate with: UPDATE_VIEWMODEL_FIXTURES=1 cargo nextest run -p habits-core exported"
    );
}
