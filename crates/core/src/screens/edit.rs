//! Create / edit habit: upstream `EditHabitActivity` (validation, frequency
//! forms, reminder) and its pickers.

use crux_core::Command;
use habits_domain::jvm::trim;
use habits_domain::{Frequency, Habit, HabitType, PaletteColor, Reminder, TargetType, WeekdayList};

use crate::cmd::Cmd;
use crate::edits;
use crate::event::EditEvent;
use crate::format;
use crate::model::{Dialog, EditForm, LocalEdit, Model, Mutation, Route, Target};
use crate::strings;
use crate::view_model::{EditVm, PickerVm, TextFieldVm};

/// Upstream's colour for a new habit (`EditHabitActivity.color`).
pub const NEW_HABIT_COLOR: PaletteColor = PaletteColor(11);

/// `HabitTypeDialog` → `startEditActivity(habitType)`.
pub fn open_new(numerical: bool, model: &mut Model) {
    model.next_form_id += 1;
    model.edit = Some(EditForm {
        form_id: model.next_form_id,
        habit: None,
        baseline: None,
        habit_type: if numerical {
            HabitType::Numerical
        } else {
            HabitType::YesNo
        },
        color: NEW_HABIT_COLOR,
        freq_num: 1,
        freq_den: 1,
        reminder: None,
        reminder_days: WeekdayList::EVERY_DAY,
        target_type: TargetType::AtLeast,
        name: String::new(),
        question: String::new(),
        notes: String::new(),
        category: String::new(),
        unit: String::new(),
        target: String::new(),
        name_error: None,
        target_error: None,
    });
    push_edit_route(model);
}

/// `startEditActivity(habit)`: the form prefilled from the habit.
pub fn open_existing(uuid: &str, model: &mut Model) {
    let Some(habit) = model.cache.habit(uuid).cloned() else {
        return;
    };
    model.next_form_id += 1;
    model.edit = Some(EditForm {
        form_id: model.next_form_id,
        habit: Some(habit.uuid.clone()),
        habit_type: habit.habit_type,
        color: habit.color,
        freq_num: habit.frequency.numerator,
        freq_den: habit.frequency.denominator,
        reminder: habit.reminder.map(|r| (r.hour, r.minute)),
        reminder_days: habit.reminder.map_or(WeekdayList::EVERY_DAY, |r| r.days),
        target_type: habit.target_type,
        name: habit.name.clone(),
        question: habit.question.clone(),
        notes: habit.description.clone(),
        category: habit.category.clone(),
        unit: habit.unit.clone(),
        // binding.targetInput.setText(habit.targetValue.toString())
        target: format::java_double_to_string(habit.target_value),
        name_error: None,
        target_error: None,
        baseline: Some(Box::new(habit)),
    });
    push_edit_route(model);
}

fn push_edit_route(model: &mut Model) {
    model.nav.retain(|r| *r != Route::Edit);
    model.nav.push(Route::Edit);
}

fn close(model: &mut Model) {
    model.edit = None;
    model.nav.retain(|r| *r != Route::Edit);
}

pub fn update(event: EditEvent, model: &mut Model) -> Cmd {
    let Some(form) = model.edit.as_ref() else {
        return Command::done();
    };
    match event {
        EditEvent::PickColor => {
            model.dialog = Some(Dialog::Color {
                target: Target::EditForm,
                selected: form.color,
            });
        }
        EditEvent::PickFrequency => {
            model.dialog = Some(match form.habit_type {
                HabitType::YesNo => Dialog::Frequency {
                    num: form.freq_num,
                    den: form.freq_den,
                },
                HabitType::Numerical => Dialog::NumericalFrequency,
            });
        }
        EditEvent::PickTargetType => model.dialog = Some(Dialog::TargetType),
        EditEvent::PickReminderTime => {
            let (hour, minute) = form.reminder.unwrap_or((8, 0));
            model.dialog = Some(Dialog::Time { hour, minute });
        }
        EditEvent::PickReminderDays => {
            model.dialog = Some(Dialog::Weekdays {
                days: form.reminder_days,
            });
        }
        EditEvent::Save {
            name,
            question,
            notes,
            category,
            unit,
            target,
        } => return save(name, question, notes, category, unit, target, model),
    }
    Command::done()
}

/// `validate()` then `save()`.
fn save(
    name: String,
    question: String,
    notes: String,
    category: String,
    unit: String,
    target: String,
    model: &mut Model,
) -> Cmd {
    let Some(form) = model.edit.as_mut() else {
        return Command::done();
    };
    let numerical = form.habit_type == HabitType::Numerical;
    // Upstream checks the raw text (so "  " passes and saves a blank name).
    form.name_error = name
        .is_empty()
        .then(|| strings::VALIDATION_CANNOT_BE_BLANK.to_owned());
    // `targetInput.text.toString().toDouble()` throws on text Android's
    // decimal keyboard still allows ("."); that is a validation error here
    // (deviation core-1).
    // A negative or non-finite target ("-5", "NaN") can't be replicated
    // (ADR 0004 validation), so it is rejected here too.
    let target_value = if numerical {
        format::parse_java_double(&target).filter(|v| v.is_finite() && *v >= 0.0)
    } else {
        None
    };
    form.target_error = (numerical && target_value.is_none())
        .then(|| strings::VALIDATION_CANNOT_BE_BLANK.to_owned());
    // Keep what was typed (the form shows it again with the errors).
    form.name = name.clone();
    form.question = question.clone();
    form.notes = notes.clone();
    form.category = category.clone();
    form.unit = unit.clone();
    form.target = target;
    if form.name_error.is_some() || form.target_error.is_some() {
        return Command::done();
    }

    // The form's fields over the habit as the form opened it: the fields the
    // user didn't touch equal the baseline, so they aren't written (the live
    // habit may have newer values from another device by now).
    let original = form.habit.as_deref().and_then(|u| model.cache.habit(u));
    let mut habit = match (&form.baseline, original) {
        (Some(baseline), Some(_)) => (**baseline).clone(),
        (None, Some(live)) => live.clone(),
        (_, None) => Habit::new(String::new()),
    };
    habit.name = trim(&name).to_owned();
    habit.question = trim(&question).to_owned();
    habit.description = trim(&notes).to_owned();
    habit.category = trim(&category).to_owned();
    habit.color = form.color;
    habit.reminder = form.reminder.map(|(hour, minute)| Reminder {
        hour,
        minute,
        days: form.reminder_days,
    });
    habit.frequency = Frequency::new(form.freq_num, form.freq_den);
    if numerical {
        habit.target_value = target_value.unwrap_or(0.0);
        habit.target_type = form.target_type;
        habit.unit = trim(&unit).to_owned();
    }
    habit.habit_type = form.habit_type;

    let edit = if original.is_some() {
        LocalEdit::new(Mutation::EditHabit {
            habit: Box::new(habit),
            baseline: form.baseline.clone(),
        })
        .with_message(strings::toast_habits_changed(1))
    } else {
        LocalEdit::new(Mutation::CreateHabit {
            habit: Box::new(habit),
        })
        .with_message(strings::TOAST_HABIT_CREATED)
    };
    close(model);
    edits::submit(edit)
}

pub fn view(form: &EditForm, model: &Model) -> EditVm {
    let numerical = form.habit_type == HabitType::Numerical;
    let field = |label: &str, text: &str, hint: &str, error: Option<&String>| TextFieldVm {
        label: label.to_owned(),
        text: text.to_owned(),
        hint: hint.to_owned(),
        error: error.cloned(),
    };
    let (name_hint, question_hint) = if numerical {
        (
            strings::MEASURABLE_SHORT_EXAMPLE,
            strings::MEASURABLE_QUESTION_EXAMPLE,
        )
    } else {
        (
            strings::YES_OR_NO_SHORT_EXAMPLE,
            strings::EXAMPLE_QUESTION_BOOLEAN,
        )
    };
    EditVm {
        form_id: form.form_id,
        title: if form.habit.is_some() {
            strings::EDIT_HABIT
        } else {
            strings::CREATE_HABIT
        }
        .to_owned(),
        is_numerical: numerical,
        color: form.color.0,
        name: field(
            strings::NAME,
            &form.name,
            name_hint,
            form.name_error.as_ref(),
        ),
        question: field(strings::QUESTION, &form.question, question_hint, None),
        notes: field(strings::NOTES, &form.notes, strings::EXAMPLE_NOTES, None),
        category: field(
            strings::CATEGORY,
            &form.category,
            strings::EXAMPLE_NOTES,
            None,
        ),
        frequency: (!numerical).then(|| PickerVm {
            label: strings::FREQUENCY.to_owned(),
            value: format::format_frequency(form.freq_num, form.freq_den),
        }),
        numerical_frequency: numerical.then(|| PickerVm {
            label: strings::FREQUENCY.to_owned(),
            value: format::numerical_frequency_label(form.freq_num, form.freq_den),
        }),
        unit: numerical.then(|| {
            field(
                strings::UNIT,
                &form.unit,
                strings::MEASURABLE_UNITS_EXAMPLE,
                None,
            )
        }),
        target: numerical.then(|| {
            field(
                strings::TARGET,
                &form.target,
                strings::EXAMPLE_TARGET,
                form.target_error.as_ref(),
            )
        }),
        target_type: numerical.then(|| PickerVm {
            label: strings::TARGET_TYPE.to_owned(),
            value: match form.target_type {
                TargetType::AtMost => strings::TARGET_TYPE_AT_MOST,
                TargetType::AtLeast => strings::TARGET_TYPE_AT_LEAST,
            }
            .to_owned(),
        }),
        reminder_time: PickerVm {
            label: strings::REMINDER.to_owned(),
            value: match form.reminder {
                None => strings::REMINDER_OFF.to_owned(),
                Some((h, m)) => format::format_time(h, m, model.is_24_hour()),
            },
        },
        reminder_days: form.reminder.map(|_| PickerVm {
            label: strings::SELECT_WEEKDAYS.to_owned(),
            value: format::weekday_list_label(form.reminder_days),
        }),
        save_label: strings::SAVE.to_owned(),
        color_label: strings::COLOR.to_owned(),
    }
}
