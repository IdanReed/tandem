//! The create/edit form (`EditHabitActivity`, `FrequencyPickerDialog`,
//! `WeekdayPickerDialog`, the time picker). Upstream has no unit tests for
//! these Android classes; these pin their logic.

use habits_domain::testing::HabitFixtures;
use habits_domain::{Frequency, HabitType, PaletteColor, Reminder, TargetType, WeekdayList};

use super::harness::Shell;
use crate::event::{DialogEvent, EditEvent, Event, FrequencyChoice, ListEvent};
use crate::view_model::{DialogVm, RouteVm};

fn save(name: &str, target: &str) -> Event {
    Event::Edit(EditEvent::Save {
        name: name.to_owned(),
        question: " Did I? ".to_owned(),
        notes: "  some notes ".to_owned(),
        category: " Health ".to_owned(),
        unit: " km ".to_owned(),
        target: target.to_owned(),
    })
}

fn new_habit(shell: &mut Shell, numerical: bool) {
    shell.send(Event::List(ListEvent::CreateHabit));
    assert!(matches!(
        shell.view().dialog,
        Some(DialogVm::HabitType { .. })
    ));
    shell.send(Event::Dialog(DialogEvent::HabitTypePicked { numerical }));
}

fn empty_shell() -> Shell {
    Shell::new().not_first_run().start()
}

#[test]
fn create_yes_no_habit() {
    let mut shell = empty_shell();
    new_habit(&mut shell, false);
    let edit = shell.view().edit.unwrap();
    assert_eq!(edit.title, "Create habit");
    assert_eq!(edit.color, 11);
    assert_eq!(edit.frequency.unwrap().value, "Every day");
    assert!(edit.unit.is_none() && edit.target.is_none() && edit.target_type.is_none());
    assert_eq!(edit.name.hint, "e.g. Exercise");
    assert_eq!(edit.reminder_time.value, "Off");
    assert!(edit.reminder_days.is_none());

    shell.send(save(" Exercise ", ""));
    assert_eq!(shell.view().stack, vec![RouteVm::List]);
    let uuid = shell.uuid_of("Exercise");
    let habit = shell.habit(&uuid);
    assert_eq!(habit.question, "Did I?");
    assert_eq!(habit.description, "some notes");
    assert_eq!(habit.category, "Health");
    assert_eq!(habit.color, PaletteColor(11));
    assert_eq!(habit.habit_type, HabitType::YesNo);
    // Yes/no habits keep the defaults for the measurable fields.
    assert_eq!(habit.unit, "");
    assert_eq!(habit.target_value, 0.0);
    assert_eq!(shell.messages(), ["Habit created"]);
}

#[test]
fn validation_messages() {
    let mut shell = empty_shell();
    new_habit(&mut shell, true);
    shell.send(save("", ""));
    let edit = shell.view().edit.expect("still editing");
    assert_eq!(edit.name.error.as_deref(), Some("Cannot be blank"));
    assert_eq!(
        edit.target.unwrap().error.as_deref(),
        Some("Cannot be blank")
    );
    // A blank-but-not-empty name passes, as upstream (it checks the raw text).
    shell.send(save("  ", "1.5"));
    assert!(shell.view().edit.is_none());
    let uuid = shell.model.cache.habits[0].uuid.clone();
    assert_eq!(shell.habit(&uuid).name, "");
}

#[test]
fn unparseable_target_is_a_validation_error() {
    let mut shell = empty_shell();
    new_habit(&mut shell, true);
    for bad in [".", "-5", "NaN", "Infinity"] {
        shell.send(save("Run", bad));
        assert_eq!(
            shell.view().edit.unwrap().target.unwrap().error.as_deref(),
            Some("Cannot be blank"),
            "{bad}"
        );
    }
}

#[test]
fn create_measurable_habit() {
    let mut shell = empty_shell();
    new_habit(&mut shell, true);
    let edit = shell.view().edit.unwrap();
    assert_eq!(edit.name.hint, "e.g. Run");
    assert_eq!(edit.numerical_frequency.unwrap().value, "Every day");
    assert!(edit.frequency.is_none());
    // Every week, at most.
    shell.send(Event::Edit(EditEvent::PickFrequency));
    assert!(matches!(
        shell.view().dialog,
        Some(DialogVm::Options { .. })
    ));
    shell.send(Event::Dialog(DialogEvent::OptionPicked { index: 1 }));
    shell.send(Event::Edit(EditEvent::PickTargetType));
    shell.send(Event::Dialog(DialogEvent::OptionPicked { index: 1 }));
    let edit = shell.view().edit.unwrap();
    assert_eq!(edit.numerical_frequency.unwrap().value, "Every week");
    assert_eq!(edit.target_type.unwrap().value, "At most");
    shell.send(save("Run", "10"));
    let habit = shell.habit(&shell.uuid_of("Run"));
    assert_eq!(habit.habit_type, HabitType::Numerical);
    assert_eq!(habit.frequency, Frequency::WEEKLY);
    assert_eq!(habit.target_type, TargetType::AtMost);
    assert_eq!(habit.target_value, 10.0);
    assert_eq!(habit.unit, "km");
}

/// Picks a yes/no frequency in the dialog; returns the form's label.
fn pick_frequency(shell: &mut Shell, choice: FrequencyChoice, fields: [&str; 5]) -> String {
    shell.send(Event::Edit(EditEvent::PickFrequency));
    shell.send(Event::Dialog(DialogEvent::FrequencySaved {
        choice,
        every_x_days: fields[0].to_owned(),
        x_times_per_week: fields[1].to_owned(),
        x_times_per_month: fields[2].to_owned(),
        x_times: fields[3].to_owned(),
        y_days: fields[4].to_owned(),
    }));
    shell.view().edit.unwrap().frequency.unwrap().value
}

#[test]
fn every_frequency_form() {
    let mut shell = empty_shell();
    new_habit(&mut shell, false);
    use FrequencyChoice::*;
    assert_eq!(
        pick_frequency(&mut shell, EveryXDays, ["3", "", "", "", ""]),
        "Every 3 days"
    );
    assert_eq!(
        pick_frequency(&mut shell, XTimesPerWeek, ["", "4", "", "", ""]),
        "4 times per week"
    );
    assert_eq!(
        pick_frequency(&mut shell, XTimesPerMonth, ["", "", "10", "", ""]),
        "10 times per month"
    );
    assert_eq!(
        pick_frequency(&mut shell, XTimesPerYDays, ["", "", "", "3", "10"]),
        "3 times in 10 days"
    );
    assert_eq!(
        pick_frequency(&mut shell, EveryDay, ["5", "5", "5", "5", "5"]),
        "Every day"
    );
    // Normalisation: numerator ≥ denominator or < 1 → 1/1; empty fields keep
    // the defaults.
    assert_eq!(
        pick_frequency(&mut shell, XTimesPerWeek, ["", "7", "", "", ""]),
        "Every day"
    );
    assert_eq!(
        pick_frequency(&mut shell, XTimesPerYDays, ["", "", "", "0", "5"]),
        "Every day"
    );
    assert_eq!(
        pick_frequency(&mut shell, XTimesPerWeek, ["", "", "", "", ""]),
        "Every day"
    );
    assert_eq!(
        pick_frequency(&mut shell, EveryXDays, ["1", "", "", "", ""]),
        "Every day"
    );
    assert_eq!(
        pick_frequency(&mut shell, XTimesPerMonth, ["", "", "1", "", ""]),
        "Every month"
    );
}

#[test]
fn frequency_picker_prefill() {
    let mut shell = empty_shell();
    new_habit(&mut shell, false);
    pick_frequency(
        &mut shell,
        FrequencyChoice::XTimesPerYDays,
        ["", "", "", "3", "10"],
    );
    shell.send(Event::Edit(EditEvent::PickFrequency));
    match shell.view().dialog {
        Some(DialogVm::Frequency(f)) => {
            assert_eq!(f.selected, FrequencyChoice::XTimesPerYDays);
            assert_eq!((f.x_times.as_str(), f.y_days.as_str()), ("3", "10"));
            assert_eq!(f.x_times_per_y_days_label, ["", "times in", "days"]);
            assert_eq!(f.every_x_days_label, ["Every", "days"]);
        }
        other => panic!("expected the frequency picker, got {other:?}"),
    }
}

#[test]
fn reminder_time_and_days() {
    let mut shell = empty_shell();
    new_habit(&mut shell, false);
    shell.send(Event::Edit(EditEvent::PickReminderTime));
    match shell.view().dialog {
        Some(DialogVm::Time { hour, minute, .. }) => assert_eq!((hour, minute), (8, 0)),
        other => panic!("expected the time picker, got {other:?}"),
    }
    shell.send(Event::Dialog(DialogEvent::TimeSet {
        hour: 19,
        minute: 5,
    }));
    let edit = shell.view().edit.unwrap();
    assert_eq!(edit.reminder_time.value, "7:05 PM");
    assert_eq!(edit.reminder_days.unwrap().value, "Any day of the week");
    // No days picked means every day.
    shell.send(Event::Edit(EditEvent::PickReminderDays));
    shell.send(Event::Dialog(DialogEvent::WeekdaysPicked {
        days: vec![false; 7],
    }));
    assert_eq!(
        shell.view().edit.unwrap().reminder_days.unwrap().value,
        "Any day of the week"
    );
    shell.send(Event::Edit(EditEvent::PickReminderDays));
    shell.send(Event::Dialog(DialogEvent::WeekdaysPicked {
        days: vec![true, true, false, false, false, false, false],
    }));
    assert_eq!(
        shell.view().edit.unwrap().reminder_days.unwrap().value,
        "Weekends"
    );
    shell.send(save("Read", ""));
    let habit = shell.habit(&shell.uuid_of("Read"));
    assert_eq!(
        habit.reminder,
        Some(Reminder {
            hour: 19,
            minute: 5,
            days: WeekdayList::from_packed(0b11),
        })
    );
}

#[test]
fn clearing_the_time_turns_the_reminder_off() {
    let mut shell = empty_shell();
    new_habit(&mut shell, false);
    shell.send(Event::Edit(EditEvent::PickReminderTime));
    shell.send(Event::Dialog(DialogEvent::TimeSet { hour: 7, minute: 0 }));
    shell.send(Event::Edit(EditEvent::PickReminderDays));
    shell.send(Event::Dialog(DialogEvent::WeekdaysPicked {
        days: vec![true, false, false, false, false, false, false],
    }));
    shell.send(Event::Edit(EditEvent::PickReminderTime));
    shell.send(Event::Dialog(DialogEvent::TimeCleared));
    let form = shell.model.edit.as_ref().unwrap();
    assert_eq!(form.reminder, None);
    assert_eq!(form.reminder_days, WeekdayList::EVERY_DAY);
    assert_eq!(shell.view().edit.unwrap().reminder_time.value, "Off");
}

#[test]
fn edit_existing_habit() {
    let mut fixtures = HabitFixtures::default();
    let mut habit = fixtures.create_numerical_habit();
    habit.habit.reminder = Some(Reminder {
        hour: 6,
        minute: 30,
        days: WeekdayList::EVERY_DAY,
    });
    let mut shell = Shell::new()
        .with_fixtures(&[&habit])
        .not_first_run()
        .start();
    let uuid = habit.habit.uuid.clone();
    shell.send(Event::List(ListEvent::HabitLongPressed {
        uuid: uuid.clone(),
    }));
    shell.send(Event::List(ListEvent::EditSelected));
    let edit = shell.view().edit.unwrap();
    assert_eq!(edit.title, "Edit habit");
    assert_eq!(edit.name.text, "Run");
    // targetInput.setText(habit.targetValue.toString())
    assert_eq!(edit.target.unwrap().text, "2.0");
    assert_eq!(edit.reminder_time.value, "6:30 AM");
    shell.send(Event::Edit(EditEvent::PickColor));
    shell.send(Event::Dialog(DialogEvent::ColorPicked { color: 7 }));
    shell.send(Event::Edit(EditEvent::Save {
        name: "Jog".to_owned(),
        question: "How many miles did you run today?".to_owned(),
        notes: String::new(),
        category: String::new(),
        unit: "miles".to_owned(),
        target: "2.0".to_owned(),
    }));
    let edited = shell.habit(&uuid);
    assert_eq!(edited.name, "Jog");
    assert_eq!(edited.color, PaletteColor(7));
    assert_eq!(edited.reminder, habit.habit.reminder);
    assert_eq!(shell.messages(), ["Habit changed"]);
    // Only the changed fields were written.
    let fields: Vec<_> = shell
        .store
        .outbox
        .iter()
        .map(|(_, c)| match c {
            habits_sync::Change::Habit { field, .. } => format!("{field:?}"),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(fields.len(), 2, "{fields:?}");
}

#[test]
fn back_discards_the_form() {
    let mut shell = empty_shell();
    new_habit(&mut shell, false);
    shell.send(Event::App(crate::event::AppEvent::Back));
    assert!(shell.view().edit.is_none());
    assert_eq!(shell.view().stack, vec![RouteVm::List]);
    assert!(shell.model.cache.habits.is_empty());
}
