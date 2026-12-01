//! Screens: their events and view models.

pub mod detail;
pub mod edit;
pub mod intro;
pub mod list;
pub mod settings;

use habits_domain::DayOfWeek;
use habits_domain::models::PALETTE_SIZE;

use crate::credits;
use crate::event::FrequencyChoice;
use crate::format;
use crate::model::{Dialog, Model, Phase, Route, Target};
use crate::strings;
use crate::sync;
use crate::view_model::{
    AboutVm, ChoiceCardVm, DialogVm, FrequencyPickerVm, LinkVm, RouteVm, ThemeVm, TranslatorsVm,
    ViewModel, WidgetConfigVm,
};

pub fn view(model: &Model) -> ViewModel {
    let stack: Vec<RouteVm> = if model.nav.is_empty() {
        vec![RouteVm::List]
    } else {
        model
            .nav
            .iter()
            .map(|r| match r {
                Route::List => RouteVm::List,
                Route::Detail { .. } => RouteVm::Detail,
                Route::Edit => RouteVm::Edit,
                Route::Settings => RouteVm::Settings,
                Route::Intro => RouteVm::Intro,
                Route::About => RouteVm::About,
            })
            .collect()
    };
    let back_exits_app = stack.len() <= 1
        && model.dialog.is_none()
        && model.list.search.is_none()
        && model.list.selection.is_empty();
    ViewModel {
        loading: model.phase != Phase::Ready,
        theme: ThemeVm {
            dark: model.is_night_mode(),
            pure_black: model.is_night_mode() && model.prefs.is_pure_black_enabled(),
        },
        stack,
        back_exits_app,
        list: list::view(model),
        detail: model.nav.iter().rev().find_map(|r| match r {
            Route::Detail { uuid } => detail::view(uuid, model),
            _ => None,
        }),
        history_editor: detail::history_editor_view(model),
        edit: model.edit.as_ref().map(|form| edit::view(form, model)),
        settings: model
            .nav
            .contains(&Route::Settings)
            .then(|| settings::view(model)),
        intro: model.nav.contains(&Route::Intro).then(intro::view),
        about: model.nav.contains(&Route::About).then(|| about_view(model)),
        widget_config: model.widget_config.map(|c| WidgetConfigVm {
            widget_id: c.widget_id,
            kind: c.kind,
            picker: crate::widgets::picker(c.kind, model),
        }),
        dialog: model.dialog.as_ref().map(|d| dialog_view(d, model)),
        sync: sync::view(model),
    }
}

/// Upstream `constants.xml`: `playStoreURL`, `feedbackURL`, `translateURL`,
/// `sourceCodeURL`, `privacyPolicyURL`, `codeContributorsURL`.
pub const PLAY_STORE_URL: &str = "market://details?id=org.isoron.uhabits";
pub const FEEDBACK_URL: &str =
    "mailto:dev@loophabits.org?subject=Feedback%20about%20Loop%20Habit%20Tracker";
pub const TRANSLATE_URL: &str = "http://translate.loophabits.org/";
pub const SOURCE_CODE_URL: &str = "https://github.com/iSoron/uhabits";
pub const PRIVACY_POLICY_URL: &str = "http://loophabits.org/privacy";
pub const CODE_CONTRIBUTORS_URL: &str = "https://github.com/iSoron/uhabits/graphs/contributors";

/// Upstream `AboutView` over `about.xml`.
fn about_view(model: &Model) -> AboutVm {
    let version = model
        .platform
        .as_ref()
        .map_or("", |p| p.app_version.as_str());
    let link = |label: &str, url: &str| LinkVm {
        label: label.to_owned(),
        url: url.to_owned(),
    };
    AboutVm {
        title: strings::ABOUT.to_owned(),
        app_name: strings::APP_NAME.to_owned(),
        version: strings::VERSION_N.replace("%s", version),
        links_title: strings::LINKS.to_owned(),
        links: vec![
            link(strings::PREF_RATE_THIS_APP, PLAY_STORE_URL),
            link(strings::PREF_SEND_FEEDBACK, FEEDBACK_URL),
            link(strings::HELP_TRANSLATE, TRANSLATE_URL),
            link(strings::PREF_VIEW_SOURCE_CODE, SOURCE_CODE_URL),
            link(strings::PREF_VIEW_PRIVACY, PRIVACY_POLICY_URL),
        ],
        developers_title: strings::DEVELOPERS.to_owned(),
        developers: credits::DEVELOPERS
            .iter()
            .map(|d| (*d).to_owned())
            .collect(),
        contributors: link(strings::VIEW_ALL_CONTRIBUTORS, CODE_CONTRIBUTORS_URL),
        translators_title: strings::TRANSLATORS.to_owned(),
        translators: credits::TRANSLATORS
            .iter()
            .map(|(language, names)| TranslatorsVm {
                language: (*language).to_owned(),
                names: names.iter().map(|n| (*n).to_owned()).collect(),
            })
            .collect(),
    }
}

fn dialog_view(dialog: &Dialog, model: &Model) -> DialogVm {
    let prefs = &model.prefs;
    let color_of = |uuid: &str| model.cache.habit(uuid).map_or(0, |h| h.color.0);
    match dialog {
        Dialog::HabitType => DialogVm::HabitType {
            yes_no: ChoiceCardVm {
                title: strings::YES_OR_NO.to_owned(),
                description: strings::YES_OR_NO_EXAMPLE.to_owned(),
            },
            measurable: ChoiceCardVm {
                title: strings::MEASURABLE.to_owned(),
                description: strings::MEASURABLE_EXAMPLE.to_owned(),
            },
        },
        Dialog::Checkmark { habit, notes, .. } => DialogVm::Checkmark {
            color: color_of(habit),
            notes: notes.clone(),
            notes_hint: strings::NOTES.to_owned(),
            show_skip: prefs.is_skip_enabled(),
            show_unknown: prefs.are_question_marks_enabled(),
        },
        Dialog::Number {
            habit,
            value,
            notes,
            ..
        } => DialogVm::Number {
            color: color_of(habit),
            // NumberDialog: "0" below 0.01, else DecimalFormat("#.##").
            value: if *value < 0.01 {
                "0".to_owned()
            } else {
                format::decimal_format(*value, 2)
            },
            notes: notes.clone(),
            notes_hint: strings::NOTES.to_owned(),
            show_skip: prefs.is_skip_enabled(),
            show_unknown: prefs.are_question_marks_enabled(),
            save_label: strings::SAVE.to_owned(),
            skip_label: strings::SKIP_DAY.to_owned(),
        },
        Dialog::Color { selected, .. } => DialogVm::ColorPicker {
            title: strings::COLOR_PICKER_DEFAULT_TITLE.to_owned(),
            selected: selected.0,
            count: PALETTE_SIZE as i32,
        },
        Dialog::Category { current, target } => DialogVm::TextInput {
            title: strings::CATEGORIZE.to_owned(),
            text: match target {
                Target::Habits(_) | Target::EditForm => current.clone(),
            },
            hint: strings::CATEGORY.to_owned(),
            confirm_label: strings::SAVE.to_owned(),
            cancel_label: strings::CANCEL.to_owned(),
        },
        Dialog::RenameCategory { old } => DialogVm::TextInput {
            title: strings::CATEGORIZE.to_owned(),
            text: old.clone(),
            hint: strings::CATEGORY.to_owned(),
            confirm_label: strings::SAVE.to_owned(),
            cancel_label: strings::CANCEL.to_owned(),
        },
        Dialog::ConfirmDelete { habits, .. } => DialogVm::Confirm {
            title: strings::delete_habits_title(habits.len()).to_owned(),
            message: strings::delete_habits_message(habits.len()).to_owned(),
            confirm_label: strings::YES.to_owned(),
            cancel_label: strings::NO.to_owned(),
        },
        Dialog::Frequency { num, den } => DialogVm::Frequency(frequency_picker(*num, *den)),
        Dialog::NumericalFrequency => DialogVm::Options {
            title: strings::FREQUENCY.to_owned(),
            options: vec![
                strings::EVERY_DAY.to_owned(),
                strings::EVERY_WEEK.to_owned(),
                strings::EVERY_MONTH.to_owned(),
            ],
            selected: model.edit.as_ref().and_then(|f| match f.freq_den {
                1 => Some(0),
                7 => Some(1),
                30 => Some(2),
                _ => None,
            }),
        },
        Dialog::TargetType => DialogVm::Options {
            title: strings::TARGET_TYPE.to_owned(),
            options: vec![
                strings::TARGET_TYPE_AT_LEAST.to_owned(),
                strings::TARGET_TYPE_AT_MOST.to_owned(),
            ],
            selected: model.edit.as_ref().map(|f| match f.target_type {
                habits_domain::TargetType::AtLeast => 0,
                habits_domain::TargetType::AtMost => 1,
            }),
        },
        Dialog::Time { hour, minute } => DialogVm::Time {
            hour: *hour,
            minute: *minute,
            is_24_hour: model.is_24_hour(),
            done_label: strings::DONE.to_owned(),
            clear_label: strings::CLEAR.to_owned(),
        },
        Dialog::Weekdays { days } => DialogVm::Weekdays {
            title: strings::SELECT_WEEKDAYS.to_owned(),
            names: format::long_weekday_names(DayOfWeek::Saturday),
            selected: days.to_array().to_vec(),
            confirm_label: strings::OK.to_owned(),
            cancel_label: strings::CANCEL.to_owned(),
        },
        Dialog::Choice { setting } => settings::choice_dialog(*setting, model),
        Dialog::ServerUrl => DialogVm::TextInput {
            title: strings::SYNC_SERVER.to_owned(),
            text: prefs.sync_server_url(),
            hint: crate::prefs::DEFAULT_SERVER_URL.to_owned(),
            confirm_label: strings::SAVE.to_owned(),
            cancel_label: strings::CANCEL.to_owned(),
        },
        Dialog::AuthServer => settings::auth_server_dialog(model),
        Dialog::SnoozePicker { habit } => match model.cache.habit(habit) {
            Some(h) => DialogVm::SnoozePicker(crate::views::reminders::build_snooze_picker(h)),
            None => DialogVm::Options {
                title: strings::HABIT_NOT_FOUND.to_owned(),
                options: Vec::new(),
                selected: None,
            },
        },
        Dialog::SnoozeTime { .. } => {
            let (hour, minute) = model.now_local().map_or((8, 0), |t| (t.hour, t.minute));
            DialogVm::Time {
                hour,
                minute,
                is_24_hour: model.is_24_hour(),
                done_label: strings::DONE.to_owned(),
                clear_label: strings::CANCEL.to_owned(),
            }
        }
        Dialog::ConfirmSignOut => DialogVm::Confirm {
            title: strings::SIGN_OUT_TITLE.to_owned(),
            message: strings::SIGN_OUT_MESSAGE.to_owned(),
            confirm_label: strings::SIGN_OUT.to_owned(),
            cancel_label: strings::CANCEL.to_owned(),
        },
    }
}

/// `FrequencyPickerDialog.populateViews` + `addBeforeAfterText`.
pub fn frequency_picker(num: i32, den: i32) -> FrequencyPickerVm {
    let split = |s: &str| s.split("%d").map(|p| p.trim().to_owned()).collect();
    let mut vm = FrequencyPickerVm {
        selected: FrequencyChoice::EveryDay,
        every_day_label: strings::EVERY_DAY.to_owned(),
        every_x_days_label: split(strings::EVERY_X_DAYS),
        every_x_days: String::new(),
        x_times_per_week_label: split(strings::X_TIMES_PER_WEEK),
        x_times_per_week: String::new(),
        x_times_per_month_label: split(strings::X_TIMES_PER_MONTH),
        x_times_per_month: String::new(),
        x_times_per_y_days_label: split(strings::X_TIMES_PER_Y_DAYS),
        x_times: String::new(),
        y_days: String::new(),
        save_label: strings::SAVE.to_owned(),
    };
    if den == 30 || den == 31 {
        vm.selected = FrequencyChoice::XTimesPerMonth;
        vm.x_times_per_month = num.to_string();
    } else if num == 1 {
        if den != 1 {
            vm.selected = FrequencyChoice::EveryXDays;
            vm.every_x_days = den.to_string();
        }
    } else if den == 7 {
        vm.selected = FrequencyChoice::XTimesPerWeek;
        vm.x_times_per_week = num.to_string();
    } else {
        vm.selected = FrequencyChoice::XTimesPerYDays;
        vm.x_times = num.to_string();
        vm.y_days = den.to_string();
    }
    vm
}
