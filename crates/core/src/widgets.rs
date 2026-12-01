//! Home-screen widgets: upstream `WidgetBehavior` (B4's `views::actions`),
//! the widget configuration (`WidgetPreferences`, the habit picker) and
//! `WidgetUpdater` (B4's `views::widgets::build_widget` for every placed
//! widget).

use crux_core::Command;
use habits_domain::LocalDate;

use crate::cmd::{self, Cmd};
use crate::edits;
use crate::effects::{NotifyOperation, WidgetData, WidgetsOperation};
use crate::event::WidgetEvent;
use crate::model::{LocalEdit, Model, Mutation, Route, WidgetConfiguring};
use crate::prefs::WidgetConfig;
use crate::screens::list;
use crate::views::actions::{self, EntryAction};
use crate::views::widgets::{
    WidgetHabit, WidgetKind, WidgetPickerViewModel, build_widget, build_widget_picker,
    habit_not_found_widget,
};

pub fn update(event: WidgetEvent, model: &mut Model) -> Cmd {
    match event {
        WidgetEvent::Refresh => push(model),
        WidgetEvent::EditToday { habit, date } => {
            model.nav.truncate(1);
            list::on_edit(&habit, LocalDate(date), 0.0, 0.0, model);
            Command::done()
        }
        WidgetEvent::OpenHabit { habit } => {
            if model.cache.habit(&habit).is_some() {
                model.nav.truncate(1);
                model.nav.push(Route::Detail { uuid: habit });
            }
            Command::done()
        }
        WidgetEvent::Configure { widget_id, kind } => {
            // A newer placement replaces a picker left open.
            model.widget_config = Some(WidgetConfiguring { widget_id, kind });
            Command::done()
        }
        WidgetEvent::ConfigureCancelled { widget_id } => {
            if model
                .widget_config
                .is_some_and(|c| c.widget_id == widget_id)
            {
                model.widget_config = None;
            }
            Command::done()
        }
        WidgetEvent::Picked { widget_id, habits } => {
            let Some(WidgetConfiguring { kind, .. }) =
                model.widget_config.filter(|c| c.widget_id == widget_id)
            else {
                return Command::done();
            };
            model.widget_config = None;
            let mut widgets = model.prefs.widgets();
            widgets.retain(|w| w.widget_id != widget_id);
            widgets.push(WidgetConfig {
                widget_id,
                kind,
                habits,
            });
            model.prefs.set_widgets(&widgets);
            push(model)
        }
        WidgetEvent::Removed { widget_id } => {
            let mut widgets = model.prefs.widgets();
            widgets.retain(|w| w.widget_id != widget_id);
            model.prefs.set_widgets(&widgets);
            Command::done()
        }
        action => run(&action, model),
    }
}

/// The `WidgetBehavior` action for an event, or `None` for an unknown habit.
pub fn widget_action(event: &WidgetEvent, model: &Model) -> Option<EntryAction> {
    let (uuid, date) = match event {
        WidgetEvent::AddRepetition { habit, date }
        | WidgetEvent::RemoveRepetition { habit, date }
        | WidgetEvent::ToggleRepetition { habit, date }
        | WidgetEvent::Increment { habit, date, .. }
        | WidgetEvent::Decrement { habit, date, .. } => (habit, LocalDate(*date)),
        _ => return None,
    };
    let habit = model.cache.habit(uuid)?;
    let data = model.cache.data(uuid)?;
    Some(match event {
        WidgetEvent::AddRepetition { .. } => actions::add_repetition(habit, &data.entries, date),
        WidgetEvent::RemoveRepetition { .. } => {
            actions::remove_repetition(habit, &data.entries, date)
        }
        WidgetEvent::ToggleRepetition { .. } => {
            actions::toggle_repetition(habit, &data.entries, date, &model.view_prefs())
        }
        WidgetEvent::Increment { amount, .. } => {
            actions::increment(habit, &data.computed, date, *amount)
        }
        WidgetEvent::Decrement { amount, .. } => {
            actions::decrement(habit, &data.computed, date, *amount)
        }
        _ => return None,
    })
}

/// An entry action: dismiss the notification, then the command.
fn apply_action(action: EntryAction) -> Cmd {
    let EntryAction {
        update,
        cancel_notification,
    } = action;
    let cancel = if cancel_notification {
        cmd::notify(NotifyOperation::Cancel {
            habit: update.uuid.clone(),
        })
    } else {
        Command::done()
    };
    Command::all([
        cancel,
        edits::submit(LocalEdit::new(Mutation::SetEntry {
            habit: update.uuid,
            date: LocalDate(update.day),
            value: update.value,
            notes: update.notes,
        })),
    ])
}

fn run(event: &WidgetEvent, model: &Model) -> Cmd {
    widget_action(event, model).map_or_else(Command::done, apply_action)
}

pub fn add_repetition(habit: &str, date: i32, model: &Model) -> Cmd {
    run(
        &WidgetEvent::AddRepetition {
            habit: habit.to_owned(),
            date,
        },
        model,
    )
}

pub fn remove_repetition(habit: &str, date: i32, model: &Model) -> Cmd {
    run(
        &WidgetEvent::RemoveRepetition {
            habit: habit.to_owned(),
            date,
        },
        model,
    )
}

/// Every placed widget's view.
pub fn widget_views(model: &Model) -> Vec<WidgetData> {
    let Some(clock) = model.cache.clock else {
        return Vec::new();
    };
    let prefs = model.view_prefs();
    model
        .prefs
        .widgets()
        .into_iter()
        .map(|config| {
            let habits: Option<Vec<WidgetHabit<'_>>> = config
                .habits
                .iter()
                .map(|uuid| {
                    let habit = model.cache.habit(uuid)?;
                    let data = model.cache.data(uuid)?;
                    Some(WidgetHabit {
                        habit,
                        original_entries: &data.entries,
                        computed: &data.computed,
                    })
                })
                .collect();
            let view = match habits {
                // A configured habit no longer exists.
                None => habit_not_found_widget(),
                Some(habits) => build_widget(config.kind, &habits, &prefs, clock),
            };
            WidgetData {
                widget_id: config.widget_id,
                view,
            }
        })
        .collect()
}

/// `WidgetUpdater.updateWidgets`.
pub fn push(model: &Model) -> Cmd {
    if model.cache.clock.is_none() {
        return Command::done();
    }
    cmd::widgets(WidgetsOperation::Update {
        widgets: widget_views(model),
    })
}

/// The habit picker of a widget being configured, over the app's habit list
/// in its own order (category, position, name).
pub fn picker(kind: WidgetKind, model: &Model) -> WidgetPickerViewModel {
    use habits_domain::list::Order;
    let items = model.cache.items();
    let sorted =
        habits_domain::list::sorted(&items, Order::ByPosition, Order::ByNameAsc, model.today);
    build_widget_picker(kind, &sorted, model.today)
}
