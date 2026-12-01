//! The habit screen: upstream `ShowHabitMenuPresenter` and the history
//! editor (`HistoryCardPresenter`). The view models are B4's
//! (`views::show::build_show_habit`, `build_history_editor`).

use crux_core::Command;
use habits_domain::{Entry, LocalDate};

use crate::cmd::{self, Cmd};
use crate::edits;
use crate::effects::PlatformOperation;
use crate::event::DetailEvent;
use crate::io_flows;
use crate::model::{Dialog, LocalEdit, Model, Mutation, Route};
use crate::screens::{edit, list};
use crate::strings;
use crate::views::show::{
    HistoryEditorViewModel, ShowHabitViewModel, ShowMenuAction, build_history_editor,
    build_show_habit,
};

fn current(model: &Model) -> Option<String> {
    match model.top() {
        Route::Detail { uuid } => Some(uuid.clone()),
        _ => None,
    }
}

pub fn update(event: DetailEvent, model: &mut Model) -> Cmd {
    let Some(uuid) = current(model) else {
        return Command::done();
    };
    let Some(habit) = model.cache.habit(&uuid).cloned() else {
        return Command::done();
    };
    match event {
        DetailEvent::Menu {
            action: ShowMenuAction::Edit,
        } => {
            edit::open_existing(&uuid, model);
            Command::done()
        }
        DetailEvent::Menu {
            action: ShowMenuAction::Archive,
        } => edits::submit(
            LocalEdit::new(Mutation::SetArchived {
                habits: vec![uuid],
                archived: true,
            })
            .with_message(strings::toast_habits_archived(1)),
        ),
        DetailEvent::Menu {
            action: ShowMenuAction::Unarchive,
        } => edits::submit(
            LocalEdit::new(Mutation::SetArchived {
                habits: vec![uuid],
                archived: false,
            })
            .with_message(strings::toast_habits_unarchived(1)),
        ),
        DetailEvent::Menu {
            action: ShowMenuAction::Delete,
        } => {
            model.dialog = Some(Dialog::ConfirmDelete {
                habits: vec![uuid],
                from_detail: true,
            });
            Command::done()
        }
        DetailEvent::Menu {
            action: ShowMenuAction::Export,
        } => io_flows::request_export_csv(vec![uuid], model),
        DetailEvent::OpenHistoryEditor => {
            model.history_editor = true;
            Command::done()
        }
        DetailEvent::HistoryTapped { date } => history_press(&habit, LocalDate(date), false, model),
        DetailEvent::HistoryLongPressed { date } => {
            history_press(&habit, LocalDate(date), true, model)
        }
        DetailEvent::ScoreSpinnerChanged { position } => {
            model.prefs.set_score_card_spinner_position(position);
            Command::done()
        }
        DetailEvent::BarSpinnerChanged { position } => {
            if habit.is_numerical() {
                model
                    .prefs
                    .set_bar_card_numerical_spinner_position(position);
            } else {
                model.prefs.set_bar_card_bool_spinner_position(position);
            }
            Command::done()
        }
    }
}

/// `HistoryCardPresenter.onDateShortPress` / `onDateLongPress`.
fn history_press(
    habit: &habits_domain::Habit,
    date: LocalDate,
    long: bool,
    model: &mut Model,
) -> Cmd {
    let feedback = cmd::platform(PlatformOperation::Haptic);
    if habit.is_numerical() || long == model.prefs.is_short_toggle_enabled() {
        list::on_edit(&habit.uuid, date, 0.0, 0.0, model);
        return feedback;
    }
    let Some(data) = model.cache.data(&habit.uuid) else {
        return feedback;
    };
    let entry = data.computed.computed_entries.get(date);
    let value = Entry::next_toggle_value(
        entry.value,
        model.prefs.is_skip_enabled(),
        model.prefs.are_question_marks_enabled(),
    );
    Command::all([
        feedback,
        edits::submit(LocalEdit::new(Mutation::SetEntry {
            habit: habit.uuid.clone(),
            date,
            value,
            notes: entry.notes,
        })),
    ])
}

pub fn view(uuid: &str, model: &Model) -> Option<ShowHabitViewModel> {
    let habit = model.cache.habit(uuid)?;
    let data = model.cache.data(uuid)?;
    let clock = model.cache.clock?;
    Some(build_show_habit(
        habit,
        &data.computed,
        &data.entries,
        &model.view_prefs(),
        clock,
    ))
}

/// The history editor, when open over the top habit screen.
pub fn history_editor_view(model: &Model) -> Option<HistoryEditorViewModel> {
    if !model.history_editor {
        return None;
    }
    let uuid = current(model)?;
    let habit = model.cache.habit(&uuid)?;
    let data = model.cache.data(&uuid)?;
    let clock = model.cache.clock?;
    Some(build_history_editor(
        habit,
        &data.computed,
        &model.view_prefs(),
        clock,
    ))
}
