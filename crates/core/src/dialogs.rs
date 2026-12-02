//! Answers to the open dialog. Each dialog's callback is upstream's (the
//! lambda passed to `showCheckmarkPopup`, `showColorPicker`, …).

use crux_core::Command;
use habits_domain::{Entry, PaletteColor, TargetType, WeekdayList};

use crate::cmd::{self, Cmd};
use crate::edits;
use crate::event::{CheckmarkChoice, DialogEvent, FrequencyChoice};
use crate::format;
use crate::model::{Dialog, LocalEdit, Model, Mutation, Pending, Target};
use crate::screens::{self, list, settings};
use crate::strings;
use crate::{reminders, sync};

pub fn update(event: DialogEvent, model: &mut Model) -> Cmd {
    let Some(dialog) = model.dialog.take() else {
        return Command::done();
    };
    match (dialog, event) {
        // ── popups (ListHabitsBehavior.onEdit, HistoryCardPresenter) ──
        (
            Dialog::Checkmark {
                habit,
                date,
                value,
                notes: original,
                origin,
            },
            event,
        ) => {
            let picked = match event {
                DialogEvent::CheckmarkPicked { choice, notes } => {
                    let notes = trimmed(&notes);
                    match choice {
                        CheckmarkChoice::Yes => Answer::Value(Entry::YES_MANUAL, notes),
                        CheckmarkChoice::No => Answer::Value(Entry::NO, notes),
                        CheckmarkChoice::Skip => Answer::Value(Entry::SKIP, notes),
                        CheckmarkChoice::Unknown => Answer::Value(Entry::UNKNOWN, notes),
                        // "Done" on the notes keyboard: upstream saves the
                        // value the popup opened with, i.e. only the notes.
                        CheckmarkChoice::KeepValue => Answer::Notes(notes),
                    }
                }
                // onDismiss: changed notes are saved with the original value.
                DialogEvent::Dismissed { notes: Some(notes) } if trimmed(&notes) != original => {
                    Answer::Notes(trimmed(&notes))
                }
                _ => Answer::Nothing,
            };
            match picked {
                Answer::Value(v, n) => {
                    list::on_checkmark_picked(&habit, date, value, v, n, origin, model)
                }
                Answer::Notes(n) => list::on_notes_edited(&habit, date, n),
                Answer::Nothing => Command::done(),
            }
        }
        (
            Dialog::Number {
                habit,
                date,
                value,
                notes: original,
                origin,
            },
            event,
        ) => {
            let picked = match event {
                DialogEvent::NumberSaved { text, notes } => {
                    Answer::Value(parse_number(&text, value), trimmed(&notes))
                }
                // The skip and unknown buttons type SKIP/1000 or UNKNOWN/1000
                // into the field (DecimalFormat "#.###") and save.
                DialogEvent::NumberSkipped { notes } => Answer::Value(
                    parse_number(
                        &format::decimal_format(f64::from(Entry::SKIP) / 1000.0, 3),
                        value,
                    ),
                    trimmed(&notes),
                ),
                DialogEvent::NumberUnknown { notes } => Answer::Value(
                    parse_number(
                        &format::decimal_format(f64::from(Entry::UNKNOWN) / 1000.0, 3),
                        value,
                    ),
                    trimmed(&notes),
                ),
                // onDismiss: changed notes are saved with the original value.
                DialogEvent::Dismissed { notes: Some(notes) } if trimmed(&notes) != original => {
                    Answer::Notes(trimmed(&notes))
                }
                _ => Answer::Nothing,
            };
            match picked {
                Answer::Value(v, n) => {
                    list::on_number_picked(&habit, date, value, v, n, origin, model)
                }
                Answer::Notes(n) => list::on_notes_edited(&habit, date, n),
                Answer::Nothing => Command::done(),
            }
        }

        // ── list menus and selection ──
        (Dialog::HabitType, DialogEvent::HabitTypePicked { numerical }) => {
            screens::edit::open_new(numerical, model);
            Command::done()
        }
        (Dialog::Color { target, .. }, DialogEvent::ColorPicked { color }) => {
            let color = PaletteColor(color);
            match target {
                Target::Habits(habits) => {
                    // ChangeHabitColorCommand, then clearSelection.
                    model.list.selection.clear();
                    let message = strings::toast_habits_changed(habits.len());
                    edits::submit(
                        LocalEdit::new(Mutation::SetColor { habits, color }).with_message(message),
                    )
                }
                Target::EditForm => {
                    if let Some(form) = &mut model.edit {
                        form.color = color;
                    }
                    Command::done()
                }
            }
        }
        (Dialog::Category { target, .. }, DialogEvent::TextConfirmed { text }) => {
            // CategoryDialog trims; ChangeHabitCategoryCommand has no message.
            let category = trimmed(&text);
            match target {
                Target::Habits(habits) => {
                    model.list.selection.clear();
                    edits::submit(LocalEdit::new(Mutation::SetCategory { habits, category }))
                }
                Target::EditForm => Command::done(),
            }
        }
        (Dialog::RenameCategory { old }, DialogEvent::TextConfirmed { text }) => {
            edits::submit(LocalEdit::new(Mutation::RenameCategory {
                old,
                new: trimmed(&text),
            }))
        }
        (
            Dialog::ConfirmDelete {
                habits,
                from_detail,
            },
            DialogEvent::Confirmed,
        ) => {
            model.list.selection.clear();
            if from_detail {
                // ShowHabitMenuPresenter.onDeleteHabit: screen.close().
                model.nav.pop();
                model.history_editor = false;
            }
            let message = strings::toast_habits_deleted(habits.len());
            edits::submit(LocalEdit::new(Mutation::Delete { habits }).with_message(message))
        }

        // ── edit form pickers ──
        (
            Dialog::Frequency { .. },
            DialogEvent::FrequencySaved {
                choice,
                every_x_days,
                x_times_per_week,
                x_times_per_month,
                x_times,
                y_days,
            },
        ) => {
            if let Some(form) = &mut model.edit {
                let (num, den) = frequency_from_picker(
                    choice,
                    &every_x_days,
                    &x_times_per_week,
                    &x_times_per_month,
                    &x_times,
                    &y_days,
                );
                form.freq_num = num;
                form.freq_den = den;
            }
            Command::done()
        }
        (Dialog::NumericalFrequency, DialogEvent::OptionPicked { index }) => {
            if let Some(form) = &mut model.edit {
                form.freq_den = match index {
                    1 => 7,
                    2 => 30,
                    _ => 1,
                };
            }
            Command::done()
        }
        (Dialog::TargetType, DialogEvent::OptionPicked { index }) => {
            if let Some(form) = &mut model.edit {
                form.target_type = match index {
                    0 => TargetType::AtLeast,
                    _ => TargetType::AtMost,
                };
            }
            Command::done()
        }
        (Dialog::Time { .. }, DialogEvent::TimeSet { hour, minute }) => {
            if let Some(form) = &mut model.edit {
                form.reminder = Some((hour, minute));
            }
            Command::done()
        }
        (Dialog::Time { .. }, DialogEvent::TimeCleared) => {
            if let Some(form) = &mut model.edit {
                form.reminder = None;
                form.reminder_days = WeekdayList::EVERY_DAY;
            }
            Command::done()
        }
        (Dialog::Weekdays { .. }, DialogEvent::WeekdaysPicked { days }) => {
            if let Some(form) = &mut model.edit {
                let mut flags = [false; 7];
                for (slot, on) in flags.iter_mut().zip(days) {
                    *slot = on;
                }
                let days = WeekdayList(flags);
                form.reminder_days = if days.is_empty() {
                    WeekdayList::EVERY_DAY
                } else {
                    days
                };
            }
            Command::done()
        }

        // ── settings and account ──
        (Dialog::Choice { setting }, DialogEvent::OptionPicked { index }) => {
            settings::option_picked(setting, index, model)
        }
        (Dialog::ServerUrl { .. }, DialogEvent::TextConfirmed { text }) => {
            settings::server_url_set(&text, model)
        }
        (
            Dialog::AuthServer,
            DialogEvent::AuthServerSaved {
                issuer, client_id, ..
            },
        ) => settings::auth_server_set(&issuer, &client_id, model),
        (Dialog::ConfirmSignOut, DialogEvent::Confirmed) => sync::sign_out(model),

        // ── reminders ──
        (Dialog::SnoozePicker { habit }, DialogEvent::SnoozePicked { minutes }) => {
            reminders::snooze_picked(habit, minutes, model)
        }
        (Dialog::SnoozeTime { habit }, DialogEvent::TimeSet { hour, minute }) => {
            cmd::now(Pending::Snooze {
                habit,
                minutes: None,
                at: Some((hour, minute)),
            })
        }

        // Anything else (a dismissal, a stale answer) just closes the dialog.
        _ => Command::done(),
    }
}

/// How a checkmark or number popup was closed.
enum Answer<V> {
    /// A value was picked or typed (with the notes as edited).
    Value(V, String),
    /// Only the notes changed. Upstream re-saves the value the popup opened
    /// with; here only the notes are written, so a value another device set
    /// while the popup was open isn't reverted (deviation core-10).
    Notes(String),
    Nothing,
}

/// Kotlin `trim()`, owned.
fn trimmed(s: &str) -> String {
    habits_domain::jvm::trim(s).to_owned()
}

/// `NumberDialog.save`: an empty field is UNKNOWN; unparseable text keeps the
/// original value (the `ParseException` is swallowed).
pub(crate) fn parse_number(text: &str, original: f64) -> f64 {
    if text.is_empty() {
        f64::from(Entry::UNKNOWN) / 1000.0
    } else {
        format::parse_number_format(text).unwrap_or(original)
    }
}

/// `FrequencyPickerDialog.onSaveClicked`.
pub fn frequency_from_picker(
    choice: FrequencyChoice,
    every_x_days: &str,
    x_times_per_week: &str,
    x_times_per_month: &str,
    x_times: &str,
    y_days: &str,
) -> (i32, i32) {
    let int = |s: &str| format::parse_java_int(s);
    let (mut numerator, mut denominator) = (1, 1);
    match choice {
        FrequencyChoice::EveryDay => {}
        FrequencyChoice::EveryXDays => {
            if !every_x_days.is_empty() {
                denominator = int(every_x_days).unwrap_or(1);
            }
        }
        FrequencyChoice::XTimesPerWeek => {
            if !x_times_per_week.is_empty() {
                numerator = int(x_times_per_week).unwrap_or(1);
                denominator = 7;
            }
        }
        FrequencyChoice::XTimesPerYDays => {
            if !x_times.is_empty() && !y_days.is_empty() {
                numerator = int(x_times).unwrap_or(1);
                denominator = int(y_days).unwrap_or(1);
            }
        }
        FrequencyChoice::XTimesPerMonth => {
            if !x_times_per_month.is_empty() {
                numerator = int(x_times_per_month).unwrap_or(1);
                denominator = 30;
            }
        }
    }
    if numerator >= denominator || numerator < 1 {
        numerator = 1;
        denominator = 1;
    }
    (numerator, denominator)
}
