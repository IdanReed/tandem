//! Settings: upstream `preferences.xml` / `SettingsFragment` (every PLAN §5
//! preference), plus the account and sync section (beyond upstream).

use crux_core::Command;
use habits_domain::DayOfWeek;

use crate::app;
use crate::cmd::{self, Cmd};
use crate::effects::PlatformOperation;
use crate::event::{SettingKey, SettingsEvent};
use crate::format;
use crate::io_flows;
use crate::model::{Dialog, Model, Route};
use crate::prefs;
use crate::screens::list::HELP_URL;
use crate::strings;
use crate::sync;
use crate::view_model::{
    DialogVm, SettingItemVm, SettingKind, SettingsSectionVm, SettingsVm, TextFieldVm,
};
use crate::{is_android, widgets};

/// `SettingsFragment.updateWeekdayPreference`: entry values, Saturday first.
const WEEKDAY_VALUES: [i32; 7] = [7, 1, 2, 3, 4, 5, 6];

pub fn update(event: SettingsEvent, model: &mut Model) -> Cmd {
    let SettingsEvent::Tapped { key } = event;
    let prefs = &mut model.prefs;
    match key {
        SettingKey::ShortToggle => {
            let v = !prefs.is_short_toggle_enabled();
            prefs.set_short_toggle_enabled(v);
        }
        SettingKey::MidnightDelay => {
            // "Requires app restart": the new day boundary applies from the
            // next clock reading.
            let v = !prefs.is_midnight_delay_enabled();
            prefs.set_midnight_delay_enabled(v);
        }
        SettingKey::SkipEnabled => {
            let v = !prefs.is_skip_enabled();
            prefs.set_skip_enabled(v);
        }
        SettingKey::QuestionMarks => {
            // onQuestionMarksChanged → the list filter is rebuilt (view).
            let v = !prefs.are_question_marks_enabled();
            prefs.set_question_marks_enabled(v);
        }
        SettingKey::ReverseDays => {
            let v = !prefs.is_checkmark_sequence_reversed();
            prefs.set_checkmark_sequence_reversed(v);
        }
        SettingKey::PureBlack => {
            let v = !prefs.is_pure_black_enabled();
            prefs.set_pure_black_enabled(v);
        }
        SettingKey::DisableAnimations => {
            let v = !prefs.is_confetti_animation_disabled();
            prefs.set_confetti_animation_disabled(v);
        }
        SettingKey::StickyNotifications => {
            let v = !prefs.should_make_notifications_sticky();
            prefs.set_notifications_sticky(v);
        }
        SettingKey::Theme | SettingKey::WidgetOpacity | SettingKey::FirstWeekday => {
            model.dialog = Some(Dialog::Choice { setting: key });
        }
        SettingKey::CustomizeNotifications => {
            return cmd::platform(PlatformOperation::OpenNotificationSettings);
        }
        SettingKey::ExportDb => return io_flows::request_export_db(),
        SettingKey::ExportCsv => return io_flows::request_export_csv_all(model),
        SettingKey::ImportData => return io_flows::request_import(),
        SettingKey::PublicBackupFolder => return io_flows::request_pick_backup_folder(),
        SettingKey::Help => {
            return cmd::platform(PlatformOperation::OpenUrl {
                url: HELP_URL.to_owned(),
            });
        }
        SettingKey::About => model.nav.push(Route::About),
        SettingKey::ServerUrl => model.dialog = Some(Dialog::ServerUrl { rejected: None }),
        SettingKey::AuthServer => {
            if auth_server_editable(model) {
                model.dialog = Some(Dialog::AuthServer);
            }
        }
        SettingKey::SignIn => return sync::sign_in(model),
        SettingKey::SignOut => {
            if model.account.session.is_some() {
                model.dialog = Some(Dialog::ConfirmSignOut);
            }
        }
        SettingKey::SyncNow => return sync::trigger(model),
    }
    Command::done()
}

/// A choice from a settings list dialog.
pub fn option_picked(setting: SettingKey, index: u32, model: &mut Model) -> Cmd {
    let i = index as usize;
    match setting {
        SettingKey::Theme => {
            if let Some(&theme) = THEMES.get(i) {
                model.prefs.set_theme(theme);
            }
            Command::done()
        }
        SettingKey::WidgetOpacity => {
            if let Some(&(_, v)) = strings::WIDGET_OPACITY_ENTRIES.get(i) {
                model.prefs.set_widget_opacity(v);
                // onSharedPreferenceChanged: widgetUpdater.updateWidgets().
                return widgets::push(model);
            }
            Command::done()
        }
        SettingKey::FirstWeekday => {
            if let Some(&v) = WEEKDAY_VALUES.get(i) {
                model.prefs.set_first_weekday(v);
                app::clock_changed(model);
                return widgets::push(model);
            }
            Command::done()
        }
        _ => Command::done(),
    }
}

/// The sign-in server can change only in a debug build, and only while
/// signed out: a session's token refresh uses the client id it signed in
/// with, and sign-in must not race a change.
fn auth_server_editable(model: &Model) -> bool {
    model.is_debug_build()
        && model.account.session.is_none()
        && !model.account.signing_in
        && !model.account.signing_out
}

/// `DialogEvent::AuthServerSaved`: trimmed; a blank field restores the
/// default.
pub fn auth_server_set(issuer: &str, client_id: &str, model: &mut Model) -> Cmd {
    if !auth_server_editable(model) {
        return Command::done();
    }
    let issuer = habits_domain::jvm::trim(issuer);
    let client_id = habits_domain::jvm::trim(client_id);
    model.prefs.set_auth_issuer(if issuer.is_empty() {
        prefs::DEFAULT_AUTH_ISSUER
    } else {
        issuer
    });
    model.prefs.set_auth_client_id(if client_id.is_empty() {
        prefs::DEFAULT_AUTH_CLIENT_ID
    } else {
        client_id
    });
    Command::done()
}

/// The sign-in server dialog, prefilled.
pub fn auth_server_dialog(model: &Model) -> DialogVm {
    let field = |label: &str, text: String, hint: &str| TextFieldVm {
        label: label.to_owned(),
        text,
        hint: hint.to_owned(),
        error: None,
    };
    DialogVm::AuthServer {
        title: strings::AUTH_SERVER.to_owned(),
        issuer: field(
            strings::AUTH_ISSUER,
            model.prefs.auth_issuer(),
            prefs::DEFAULT_AUTH_ISSUER,
        ),
        client_id: field(
            strings::AUTH_CLIENT_ID,
            model.prefs.auth_client_id(),
            prefs::DEFAULT_AUTH_CLIENT_ID,
        ),
        confirm_label: strings::SAVE.to_owned(),
        cancel_label: strings::CANCEL.to_owned(),
    }
}

/// `DialogEvent::TextConfirmed` for the server URL: trimmed, without a
/// trailing slash; a blank field keeps the current URL. A release build
/// takes only `https://` URLs, so the bearer token and the habits never go
/// over plain HTTP; a refused URL keeps the dialog open with the reason
/// under the field, as upstream's forms do (`EditText.error`).
pub fn server_url_set(text: &str, model: &mut Model) -> Cmd {
    let url = habits_domain::jvm::trim(text).trim_end_matches('/');
    if url.is_empty() {
        return Command::done();
    }
    if sync::server_url_error(url, model.is_debug_build()).is_some() {
        model.dialog = Some(Dialog::ServerUrl {
            rejected: Some(text.to_owned()),
        });
        return Command::done();
    }
    model.prefs.set_sync_server_url(url);
    Command::done()
}

/// The server URL dialog: the stored URL, or the refused text and why.
pub fn server_url_dialog(rejected: Option<&str>, model: &Model) -> DialogVm {
    DialogVm::TextInput {
        title: strings::SYNC_SERVER.to_owned(),
        text: rejected.map_or_else(|| model.prefs.sync_server_url(), str::to_owned),
        hint: prefs::DEFAULT_SERVER_URL.to_owned(),
        error: rejected.and_then(|text| {
            let url = habits_domain::jvm::trim(text).trim_end_matches('/');
            sync::server_url_error(url, model.is_debug_build()).map(str::to_owned)
        }),
        confirm_label: strings::SAVE.to_owned(),
        cancel_label: strings::CANCEL.to_owned(),
    }
}

/// Theme choices, in dialog order.
const THEMES: [i32; 3] = [
    prefs::THEME_AUTOMATIC,
    prefs::THEME_LIGHT,
    prefs::THEME_DARK,
];

fn theme_label(theme: i32) -> &'static str {
    match theme {
        prefs::THEME_LIGHT => strings::THEME_LIGHT,
        prefs::THEME_DARK => strings::THEME_DARK,
        _ => strings::THEME_AUTOMATIC,
    }
}

fn opacity_label(value: i32) -> String {
    strings::WIDGET_OPACITY_ENTRIES
        .iter()
        .find(|(_, v)| *v == value)
        .map_or_else(|| value.to_string(), |(label, _)| (*label).to_owned())
}

fn first_weekday_index(model: &Model) -> usize {
    // currentFirstWeekday % 7, as the summary indexes it.
    (model.prefs.first_weekday().to_calendar_int() % 7) as usize
}

pub fn choice_dialog(setting: SettingKey, model: &Model) -> DialogVm {
    match setting {
        SettingKey::Theme => DialogVm::Options {
            title: strings::THEME.to_owned(),
            options: THEMES.iter().map(|t| theme_label(*t).to_owned()).collect(),
            selected: THEMES
                .iter()
                .position(|t| *t == model.prefs.theme())
                .map(|i| i as u32),
        },
        SettingKey::WidgetOpacity => DialogVm::Options {
            title: strings::WIDGET_OPACITY_TITLE.to_owned(),
            options: strings::WIDGET_OPACITY_ENTRIES
                .iter()
                .map(|(l, _)| (*l).to_owned())
                .collect(),
            selected: strings::WIDGET_OPACITY_ENTRIES
                .iter()
                .position(|(_, v)| *v == model.prefs.widget_opacity())
                .map(|i| i as u32),
        },
        _ => DialogVm::Options {
            title: strings::FIRST_DAY_OF_THE_WEEK.to_owned(),
            options: format::long_weekday_names(DayOfWeek::Saturday),
            selected: Some(first_weekday_index(model) as u32),
        },
    }
}

pub fn view(model: &Model) -> SettingsVm {
    let prefs = &model.prefs;
    let switch = |key, title: &str, summary: &str, checked| SettingItemVm {
        key,
        title: title.to_owned(),
        summary: summary.to_owned(),
        kind: SettingKind::Toggle { checked },
        enabled: true,
    };
    let action = |key, title: &str, summary: &str| SettingItemVm {
        key,
        title: title.to_owned(),
        summary: summary.to_owned(),
        kind: SettingKind::Action,
        enabled: true,
    };
    let choice = |key, title: &str, summary: String, value: String| SettingItemVm {
        key,
        title: title.to_owned(),
        summary,
        kind: SettingKind::Choice { value },
        enabled: true,
    };
    let day_names = format::long_weekday_names(DayOfWeek::Saturday);

    let interface = SettingsSectionVm {
        title: strings::INTERFACE_PREFERENCES.to_owned(),
        items: vec![
            switch(
                SettingKey::ShortToggle,
                strings::PREF_TOGGLE_TITLE,
                strings::PREF_TOGGLE_DESCRIPTION_2,
                prefs.is_short_toggle_enabled(),
            ),
            switch(
                SettingKey::MidnightDelay,
                strings::PREF_MIDNIGHT_DELAY_TITLE,
                strings::PREF_MIDNIGHT_DELAY_DESCRIPTION,
                prefs.is_midnight_delay_enabled(),
            ),
            switch(
                SettingKey::SkipEnabled,
                strings::PREF_SKIP_TITLE,
                strings::PREF_SKIP_DESCRIPTION,
                prefs.is_skip_enabled(),
            ),
            switch(
                SettingKey::QuestionMarks,
                strings::PREF_UNKNOWN_TITLE,
                strings::PREF_UNKNOWN_DESCRIPTION,
                prefs.are_question_marks_enabled(),
            ),
            switch(
                SettingKey::ReverseDays,
                strings::REVERSE_DAYS,
                strings::REVERSE_DAYS_DESCRIPTION,
                prefs.is_checkmark_sequence_reversed(),
            ),
            choice(
                SettingKey::Theme,
                strings::THEME,
                theme_label(prefs.theme()).to_owned(),
                theme_label(prefs.theme()).to_owned(),
            ),
            switch(
                SettingKey::PureBlack,
                strings::USE_PURE_BLACK,
                strings::PURE_BLACK_DESCRIPTION,
                prefs.is_pure_black_enabled(),
            ),
            switch(
                SettingKey::DisableAnimations,
                strings::PREF_ANIMATIONS_TITLE,
                strings::PREF_ANIMATIONS_DESCRIPTION,
                prefs.is_confetti_animation_disabled(),
            ),
            choice(
                SettingKey::WidgetOpacity,
                strings::WIDGET_OPACITY_TITLE,
                strings::WIDGET_OPACITY_DESCRIPTION.to_owned(),
                opacity_label(prefs.widget_opacity()),
            ),
            choice(
                SettingKey::FirstWeekday,
                strings::FIRST_DAY_OF_THE_WEEK,
                day_names[first_weekday_index(model)].clone(),
                day_names[first_weekday_index(model)].clone(),
            ),
        ],
    };

    let mut sections = vec![interface];
    if is_android(model) {
        sections.push(SettingsSectionVm {
            title: strings::REMINDER.to_owned(),
            items: vec![
                switch(
                    SettingKey::StickyNotifications,
                    strings::STICKY_NOTIFICATIONS,
                    strings::STICKY_NOTIFICATIONS_DESCRIPTION,
                    prefs.should_make_notifications_sticky(),
                ),
                action(
                    SettingKey::CustomizeNotifications,
                    strings::CUSTOMIZE_NOTIFICATION,
                    strings::CUSTOMIZE_NOTIFICATION_SUMMARY,
                ),
            ],
        });
    }
    sections.push(SettingsSectionVm {
        title: strings::DATABASE.to_owned(),
        items: vec![
            action(
                SettingKey::ExportDb,
                strings::EXPORT_FULL_BACKUP,
                strings::EXPORT_FULL_BACKUP_SUMMARY,
            ),
            action(
                SettingKey::ExportCsv,
                strings::EXPORT_TO_CSV,
                strings::EXPORT_AS_CSV_SUMMARY,
            ),
            action(
                SettingKey::ImportData,
                strings::IMPORT_DATA,
                strings::IMPORT_DATA_SUMMARY,
            ),
            // `updatePublicBackupFolderSummary`.
            action(
                SettingKey::PublicBackupFolder,
                strings::SELECT_PUBLIC_BACKUP_FOLDER,
                &prefs
                    .public_backup_folder_label()
                    .unwrap_or_else(|| strings::NO_PUBLIC_BACKUP_FOLDER_SELECTED.to_owned()),
            ),
        ],
    });

    let sync_vm = sync::view(model);
    let mut account = vec![choice(
        SettingKey::ServerUrl,
        strings::SYNC_SERVER,
        prefs.sync_server_url(),
        prefs.sync_server_url(),
    )];
    if model.is_debug_build() {
        account.push(SettingItemVm {
            enabled: auth_server_editable(model),
            ..choice(
                SettingKey::AuthServer,
                strings::AUTH_SERVER,
                prefs.auth_issuer(),
                prefs.auth_issuer(),
            )
        });
    }
    match &model.account.session {
        Some(session) => {
            account.push(action(
                SettingKey::SignOut,
                strings::SIGN_OUT,
                &strings::SIGNED_IN_AS.replace("%s", &session.username),
            ));
            account.push(SettingItemVm {
                enabled: model.sync.round.is_none(),
                ..action(SettingKey::SyncNow, strings::SYNC_NOW, &sync_vm.label)
            });
        }
        None => account.push(SettingItemVm {
            enabled: !model.account.signing_in,
            ..action(
                SettingKey::SignIn,
                strings::SIGN_IN,
                strings::SIGN_IN_SUMMARY,
            )
        }),
    }
    sections.push(SettingsSectionVm {
        title: strings::ACCOUNT.to_owned(),
        items: account,
    });
    sections.push(SettingsSectionVm {
        title: strings::LINKS.to_owned(),
        // preferences.xml's Links: Help & FAQ, Rate this app (not offered,
        // deviation core-6), About.
        items: vec![
            action(SettingKey::Help, strings::HELP, ""),
            action(SettingKey::About, strings::ABOUT, ""),
        ],
    });

    SettingsVm {
        title: strings::SETTINGS.to_owned(),
        sections,
    }
}
