//! The habit list: upstream `ListHabitsBehavior`, `ListHabitsMenuBehavior`,
//! `ListHabitsSelectionMenuBehavior`, `HabitCardListController` and
//! `HabitCardListAdapter`, plus the drawing rules of its views.

use crux_core::Command;
use habits_domain::list::{self, HabitCardState, HabitMatcher, Order};
use habits_domain::{Entry, LocalDate, PaletteColor, TargetType};

use crate::cmd::{self, Cmd};
use crate::edits;
use crate::effects::PlatformOperation;
use crate::event::ListEvent;
use crate::format;
use crate::model::{Dialog, LocalEdit, MAX_CHECKMARK_COUNT, Model, Mutation, Route, Target};
use crate::prefs::{self, Prefs};
use crate::reminders;
use crate::screens::edit;
use crate::strings;
use crate::view_model::{
    CellContent, CellVm, CheckItemVm, ColorVm, DayVm, EmptyIcon, EmptyVm, HabitRowVm, HintVm,
    ListMenuVm, ListRowVm, ListVm, SearchVm, SelectionVm, SortArrow, SortItemVm, SortKind,
};
use crate::views::Glyph;

/// Upstream `helpURL`.
pub const HELP_URL: &str = "http://loophabits.org/faq.html";

pub fn update(event: ListEvent, model: &mut Model) -> Cmd {
    match event {
        ListEvent::HabitClicked { uuid } => {
            if model.list.selection.is_empty() {
                on_click_habit(&uuid, model);
            } else {
                toggle_selection(&uuid, model);
            }
            Command::done()
        }
        ListEvent::HabitLongPressed { uuid } => {
            toggle_selection(&uuid, model);
            Command::done()
        }
        ListEvent::CategoryLongPressed { name } => {
            // ListHabitsBehavior.onRenameCategory.
            model.dialog = Some(Dialog::RenameCategory { old: name });
            Command::done()
        }
        ListEvent::CellTapped { uuid, date, x, y } => {
            cell_pressed(&uuid, LocalDate(date), x, y, false, model)
        }
        ListEvent::CellLongPressed { uuid, date, x, y } => {
            cell_pressed(&uuid, LocalDate(date), x, y, true, model)
        }
        ListEvent::Reorder { from, to } => commit_reorder(from as usize, to as usize, model),
        ListEvent::CreateHabit => {
            // ListHabitsMenuBehavior.onCreateHabit.
            model.dialog = Some(Dialog::HabitType);
            Command::done()
        }
        ListEvent::OpenSettings => {
            model.nav.push(Route::Settings);
            Command::done()
        }
        ListEvent::OpenHelp => cmd::platform(PlatformOperation::OpenUrl {
            url: HELP_URL.to_owned(),
        }),
        ListEvent::OpenAbout => {
            model.nav.push(Route::About);
            Command::done()
        }
        ListEvent::ToggleNightMode => {
            toggle_night_mode(model);
            Command::done()
        }
        ListEvent::ToggleShowArchived => {
            let show = !model.prefs.show_archived();
            model.prefs.set_show_archived(show);
            Command::done()
        }
        ListEvent::ToggleShowCompleted => {
            let show = !model.prefs.show_completed();
            model.prefs.set_show_completed(show);
            Command::done()
        }
        ListEvent::SortManually => {
            model.list.sort.sort_manually();
            save_orders(model, false);
            Command::done()
        }
        ListEvent::SortByName => sort_toggle(model, Order::ByNameDesc, |s| s.sort_by_name()),
        ListEvent::SortByColor => sort_toggle(model, Order::ByColorDesc, |s| s.sort_by_color()),
        ListEvent::SortByScore => sort_toggle(model, Order::ByScoreAsc, |s| s.sort_by_score()),
        ListEvent::SortByStatus => sort_toggle(model, Order::ByStatusDesc, |s| s.sort_by_status()),
        ListEvent::OpenSearch => {
            model.list.search.get_or_insert_with(String::new);
            Command::done()
        }
        ListEvent::SearchChanged { query } => {
            model.list.search = Some(query);
            Command::done()
        }
        ListEvent::CloseSearch => {
            model.list.search = None;
            Command::done()
        }
        ListEvent::EditSelected => {
            // onEditHabits: edit the first selected habit.
            if let Some(first) = model.list.selection.first().cloned() {
                edit::open_existing(&first, model);
            }
            model.list.selection.clear();
            Command::done()
        }
        ListEvent::ArchiveSelected => {
            let selected = take_selection(model);
            archive(selected, true)
        }
        ListEvent::UnarchiveSelected => {
            let selected = take_selection(model);
            archive(selected, false)
        }
        ListEvent::ChangeColorOfSelected => {
            let selected = model.list.selection.clone();
            if let Some(color) = selected
                .first()
                .and_then(|u| model.cache.habit(u))
                .map(|h| h.color)
            {
                model.dialog = Some(Dialog::Color {
                    target: Target::Habits(selected),
                    selected: color,
                });
            }
            Command::done()
        }
        ListEvent::CategorizeSelected => {
            // onChangeCategory: prefill the first non-blank category.
            let selected = model.list.selection.clone();
            if selected.is_empty() {
                return Command::done();
            }
            let current = selected
                .iter()
                .filter_map(|u| model.cache.habit(u))
                .map(|h| h.category.clone())
                .find(|c| !habits_domain::jvm::trim(c).is_empty())
                .unwrap_or_default();
            model.dialog = Some(Dialog::Category {
                target: Target::Habits(selected),
                current,
            });
            Command::done()
        }
        ListEvent::DeleteSelected => {
            if !model.list.selection.is_empty() {
                model.dialog = Some(Dialog::ConfirmDelete {
                    habits: model.list.selection.clone(),
                    from_detail: false,
                });
            }
            Command::done()
        }
        ListEvent::NotifySelected => {
            let today = model.today;
            let selected = model.list.selection.clone();
            Command::all(
                selected
                    .iter()
                    .map(|u| reminders::show(u, today, model))
                    .collect::<Vec<_>>(),
            )
        }
        ListEvent::ClearSelection => {
            model.list.selection.clear();
            Command::done()
        }
        ListEvent::HintDismissed => {
            model.list.hint = crate::hints::HintPresenter::dismissed().text;
            Command::done()
        }
    }
}

/// `ListHabitsBehavior.onClickHabit`.
fn on_click_habit(uuid: &str, model: &mut Model) {
    if model.cache.habit(uuid).is_some() {
        model.nav.push(Route::Detail {
            uuid: uuid.to_owned(),
        });
    }
}

/// `HabitCardListAdapter.toggleSelection`.
fn toggle_selection(uuid: &str, model: &mut Model) {
    if model.cache.habit(uuid).is_none() {
        return;
    }
    let selection = &mut model.list.selection;
    if let Some(i) = selection.iter().position(|u| u == uuid) {
        selection.remove(i);
    } else {
        selection.push(uuid.to_owned());
    }
}

fn take_selection(model: &mut Model) -> Vec<String> {
    std::mem::take(&mut model.list.selection)
}

/// `ArchiveHabitsCommand` / `UnarchiveHabitsCommand`, with their messages.
pub fn archive(habits: Vec<String>, archived: bool) -> Cmd {
    if habits.is_empty() {
        return Command::done();
    }
    let message = if archived {
        strings::toast_habits_archived(habits.len())
    } else {
        strings::toast_habits_unarchived(habits.len())
    };
    edits::submit(LocalEdit::new(Mutation::SetArchived { habits, archived }).with_message(message))
}

/// `ThemeSwitcher.toggleNightMode`.
fn toggle_night_mode(model: &mut Model) {
    let system_dark = model.system_dark;
    let next = match (model.prefs.theme(), system_dark) {
        (prefs::THEME_AUTOMATIC, false) => prefs::THEME_DARK,
        (prefs::THEME_AUTOMATIC, true) => prefs::THEME_LIGHT,
        (prefs::THEME_LIGHT, false) => prefs::THEME_DARK,
        (prefs::THEME_LIGHT, true) => prefs::THEME_AUTOMATIC,
        (prefs::THEME_DARK, false) => prefs::THEME_AUTOMATIC,
        (prefs::THEME_DARK, true) => prefs::THEME_LIGHT,
        (other, _) => other,
    };
    if next != model.prefs.theme() {
        model.prefs.set_theme(next);
    }
}

/// `onSortToggleBy` through the adapter's setters, which persist the orders:
/// the secondary order is set (and written) unless the primary already was
/// this order, either way round.
fn sort_toggle(
    model: &mut Model,
    reversed: Order,
    toggle: impl FnOnce(&mut list::SortOrder),
) -> Cmd {
    let before = model.list.sort.primary;
    toggle(&mut model.list.sort);
    let default = match reversed {
        Order::ByNameDesc => Order::ByNameAsc,
        Order::ByColorDesc => Order::ByColorAsc,
        Order::ByScoreAsc => Order::ByScoreDesc,
        _ => Order::ByStatusAsc,
    };
    save_orders(model, before != default && before != reversed);
    Command::done()
}

fn save_orders(model: &mut Model, secondary_changed: bool) {
    let sort = model.list.sort;
    model.prefs.set_default_primary_order(sort.primary);
    if secondary_changed {
        model.prefs.set_default_secondary_order(sort.secondary);
    }
}

/// A checkmark or number button press (`CheckmarkButtonView`,
/// `NumberButtonView`): numbers always open the popup; checkmarks toggle on
/// a short press with "toggle with short press", else on a long press.
fn cell_pressed(uuid: &str, date: LocalDate, x: f32, y: f32, long: bool, model: &mut Model) -> Cmd {
    let Some(habit) = model.cache.habit(uuid) else {
        return Command::done();
    };
    if habit.is_numerical() || long == model.prefs.is_short_toggle_enabled() {
        on_edit(uuid, date, x, y, model);
        Command::done()
    } else {
        let Some(data) = model.cache.data(uuid) else {
            return Command::done();
        };
        let entry = data.computed.computed_entries.get(date);
        let value = Entry::next_toggle_value(
            entry.value,
            model.prefs.is_skip_enabled(),
            model.prefs.are_question_marks_enabled(),
        );
        Command::all([
            cmd::platform(PlatformOperation::Haptic),
            on_toggle(uuid, date, value, entry.notes, x, y, model),
        ])
    }
}

/// `ListHabitsBehavior.onToggle`.
pub fn on_toggle(
    uuid: &str,
    date: LocalDate,
    value: i32,
    notes: String,
    x: f32,
    y: f32,
    model: &Model,
) -> Cmd {
    let Some(habit) = model.cache.habit(uuid) else {
        return Command::done();
    };
    let confetti = if value == Entry::YES_MANUAL {
        confetti(habit.color, x, y, model)
    } else {
        Command::done()
    };
    Command::all([
        edits::submit(LocalEdit::new(Mutation::SetEntry {
            habit: uuid.to_owned(),
            date,
            value,
            notes,
        })),
        confetti,
    ])
}

/// `ListHabitsBehavior.onEdit`: the number or checkmark popup.
pub fn on_edit(uuid: &str, date: LocalDate, x: f32, y: f32, model: &mut Model) {
    let (Some(habit), Some(data)) = (model.cache.habit(uuid), model.cache.data(uuid)) else {
        return;
    };
    let entry = data.computed.computed_entries.get(date);
    model.dialog = Some(if habit.is_numerical() {
        Dialog::Number {
            habit: uuid.to_owned(),
            date,
            value: f64::from(entry.value) / 1000.0,
            notes: entry.notes,
            origin: (x, y),
        }
    } else {
        Dialog::Checkmark {
            habit: uuid.to_owned(),
            date,
            value: entry.value,
            notes: entry.notes,
            origin: (x, y),
        }
    });
}

/// The number popup's callback (`onEdit` for measurable habits).
pub fn on_number_picked(
    uuid: &str,
    date: LocalDate,
    old_value: f64,
    new_value: f64,
    notes: String,
    origin: (f32, f32),
    model: &Model,
) -> Cmd {
    let Some(habit) = model.cache.habit(uuid) else {
        return Command::done();
    };
    let value = format::round_to_int(new_value * 1000.0);
    let confetti = if new_value != old_value && habit.target_type == TargetType::AtLeast {
        confetti(habit.color, origin.0, origin.1, model)
    } else {
        Command::done()
    };
    Command::all([
        confetti,
        edits::submit(LocalEdit::new(Mutation::SetEntry {
            habit: uuid.to_owned(),
            date,
            value,
            notes,
        })),
    ])
}

/// The checkmark popup's callback (`onEdit` for yes/no habits).
pub fn on_checkmark_picked(
    uuid: &str,
    date: LocalDate,
    old_value: i32,
    new_value: i32,
    notes: String,
    origin: (f32, f32),
    model: &Model,
) -> Cmd {
    let Some(habit) = model.cache.habit(uuid) else {
        return Command::done();
    };
    let confetti = if new_value != old_value && new_value == Entry::YES_MANUAL {
        confetti(habit.color, origin.0, origin.1, model)
    } else {
        Command::done()
    };
    Command::all([
        confetti,
        edits::submit(LocalEdit::new(Mutation::SetEntry {
            habit: uuid.to_owned(),
            date,
            value: new_value,
            notes,
        })),
    ])
}

/// Either popup's callback when only the notes changed (dismissed, or "Done"
/// on the notes keyboard): the notes alone are written, never the value the
/// popup opened with (deviation core-10). The value didn't change, so there
/// is no confetti, as upstream.
pub fn on_notes_edited(uuid: &str, date: LocalDate, notes: String) -> Cmd {
    edits::submit(LocalEdit::new(Mutation::SetEntryNotes {
        habit: uuid.to_owned(),
        date,
        notes,
    }))
}

/// `ListHabitsScreen.showConfetti`: not at (0, 0), not with animations
/// disabled. (The system animator scale check is the shell's.)
fn confetti(color: PaletteColor, x: f32, y: f32, model: &Model) -> Cmd {
    if (x == 0.0 && y == 0.0) || model.prefs.is_confetti_animation_disabled() {
        return Command::done();
    }
    cmd::platform(PlatformOperation::Confetti {
        color: color.0,
        x,
        y,
    })
}

/// `HabitCardListController.commitReorder` + `HabitCardListAdapter.onDragEnd`.
fn commit_reorder(from: usize, to: usize, model: &mut Model) -> Cmd {
    if !model.list.sort.is_sortable() || from == to {
        return Command::done();
    }
    let mut rows = rows(model);
    if from >= rows.len() || to >= rows.len() {
        return Command::done();
    }
    let Row::Habit(dragged) = rows[from].clone() else {
        return Command::done();
    };
    if rows.iter().filter(|r| matches!(r, Row::Habit(_))).count() < 2 {
        return Command::done();
    }
    let row = rows.remove(from);
    rows.insert(to, row);
    let k = to;
    let target_category = rows[..k]
        .iter()
        .rev()
        .find_map(|r| match r {
            Row::Category(name) => Some(name.clone()),
            Row::Habit(_) => None,
        })
        .unwrap_or_default();
    let above = k.checked_sub(1).and_then(|i| rows.get(i));
    let below = rows.get(k + 1);
    let (reference, before) = match (above, below) {
        (Some(Row::Habit(h)), _) => (Some(h.clone()), false),
        (_, Some(Row::Habit(h))) => (Some(h.clone()), true),
        _ => (None, false),
    };
    model.list.selection.clear();
    reorder_habit(&dragged, reference, before, target_category)
}

/// `ListHabitsBehavior.reorderHabit` (`ReorderHabitCommand`).
pub fn reorder_habit(
    habit: &str,
    reference: Option<String>,
    before: bool,
    category: String,
) -> Cmd {
    edits::submit(LocalEdit::new(Mutation::Reorder {
        habit: habit.to_owned(),
        reference,
        before,
        category,
    }))
}

// ───────────────────────────── list state ─────────────────────────────

/// The list screen's filter (`ListHabitsMenuBehavior.updateAdapterFilter`).
pub fn matcher(model: &Model) -> HabitMatcher {
    HabitMatcher::for_list_screen(
        model.prefs.show_archived(),
        model.prefs.show_completed(),
        model.list.query(),
        model.prefs.are_question_marks_enabled(),
    )
}

/// `ListHabitsPresenter.buildState` for the current filter and orders.
pub fn build_state(model: &Model) -> list::ListHabitsState {
    let items = model.cache.items();
    list::build_list_state(
        &items,
        Some(&matcher(model)),
        model.list.sort.primary,
        model.list.sort.secondary,
        MAX_CHECKMARK_COUNT,
        model.today,
    )
}

/// An adapter row.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Category(String),
    Habit(String),
}

/// `HabitCardListAdapter.buildRows`: a header before each run of a
/// non-blank category.
fn rows_of(items: &[HabitCardState]) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut last_header: Option<&str> = None;
    for card in items {
        let category = card.category.as_str();
        if !habits_domain::jvm::trim(category).is_empty() && Some(category) != last_header {
            rows.push(Row::Category(category.to_owned()));
            last_header = Some(category);
        }
        rows.push(Row::Habit(card.uuid.clone()));
    }
    rows
}

fn rows(model: &Model) -> Vec<Row> {
    rows_of(&build_state(model).items)
}

/// `HabitCardListAdapter.setState`: the selection keeps only visible habits.
pub fn prune_selection(model: &mut Model) {
    if model.list.selection.is_empty() || model.cache.clock.is_none() {
        return;
    }
    let state = build_state(model);
    model
        .list
        .selection
        .retain(|u| state.items.iter().any(|i| &i.uuid == u));
}

// ────────────────────────────── view model ─────────────────────────────

pub fn view(model: &Model) -> ListVm {
    let prefs = &model.prefs;
    let ready = model.cache.clock.is_some();
    let state = ready.then(|| build_state(model));
    let qm = prefs.are_question_marks_enabled();

    let days = (0..MAX_CHECKMARK_COUNT)
        .map(|i| {
            let date = model.today.minus(i);
            DayVm {
                date: date.0,
                weekday: format::header_weekday(date),
                day: date.day().to_string(),
            }
        })
        .collect();

    let mut rows = Vec::new();
    let mut empty = None;
    if let Some(state) = &state {
        let mut last_header: Option<&str> = None;
        for card in &state.items {
            let category = card.category.as_str();
            if !habits_domain::jvm::trim(category).is_empty() && Some(category) != last_header {
                rows.push(ListRowVm::Category {
                    name: category.to_owned(),
                });
                last_header = Some(category);
            }
            rows.push(ListRowVm::Habit(habit_row(card, model, qm)));
        }
        if state.items.is_empty() {
            empty = Some(if state.has_habits {
                EmptyVm {
                    icon: EmptyIcon::UmbrellaBeach,
                    text: strings::NO_HABITS_LEFT_TO_DO.to_owned(),
                }
            } else {
                EmptyVm {
                    icon: EmptyIcon::StarHalf,
                    text: strings::NO_HABITS_FOUND.to_owned(),
                }
            });
        }
    }

    let selection = (!model.list.selection.is_empty()).then(|| selection_vm(model));

    ListVm {
        title: strings::MAIN_ACTIVITY_TITLE.to_owned(),
        days,
        reverse_days: prefs.is_checkmark_sequence_reversed(),
        rows,
        empty,
        can_reorder: model.list.sort.is_sortable(),
        selection,
        menu: menu_vm(model),
        search: model.list.search.as_ref().map(|q| SearchVm {
            query: q.clone(),
            hint: strings::SEARCH.to_owned(),
        }),
        hint: model.list.hint.as_ref().map(|text| HintVm {
            title: strings::HINT_TITLE.to_owned(),
            text: text.clone(),
        }),
        add_label: strings::ADD_HABIT.to_owned(),
    }
}

/// `HabitCardView.getActiveColor`.
fn active_color(card: &HabitCardState) -> ColorVm {
    if card.archived {
        ColorVm::Contrast60
    } else {
        ColorVm::Palette {
            index: card.color.0,
        }
    }
}

fn habit_row(card: &HabitCardState, model: &Model, qm: bool) -> HabitRowVm {
    let active = active_color(card);
    let today = model.today;
    let cells = card
        .checkmarks
        .iter()
        .enumerate()
        .map(|(i, &value)| {
            let date = today.minus(i as i32);
            let notes = card.notes.get(i).map_or("", String::as_str);
            let completed = card.completed.get(i).copied().unwrap_or(false);
            let (content, color) = if card.is_numerical {
                number_cell(value, completed, active, qm)
            } else {
                checkmark_cell(value, active, qm)
            };
            CellVm {
                date: date.0,
                content,
                color,
                unit: if card.is_numerical {
                    card.unit.clone()
                } else {
                    String::new()
                },
                has_notes: !notes.is_empty(),
            }
        })
        .collect();
    HabitRowVm {
        uuid: card.uuid.clone(),
        name: card.name.clone(),
        color: active,
        score: card.score as f32,
        selected: model.list.selection.contains(&card.uuid),
        is_numerical: card.is_numerical,
        cells,
    }
}

/// `CheckmarkButtonView.Drawer.draw`.
pub fn checkmark_cell(value: i32, active: ColorVm, qm: bool) -> (CellContent, ColorVm) {
    let color = match value {
        Entry::YES_MANUAL | Entry::YES_AUTO | Entry::SKIP => active,
        Entry::NO if qm => ColorVm::Contrast60,
        _ => ColorVm::Contrast40,
    };
    let glyph = match value {
        Entry::SKIP => Glyph::Skipped,
        Entry::NO => Glyph::Times,
        Entry::UNKNOWN if qm => Glyph::Question,
        Entry::UNKNOWN => Glyph::Times,
        _ => Glyph::Check,
    };
    let stroked = value == Entry::YES_AUTO;
    (CellContent::Glyph { glyph, stroked }, color)
}

/// `NumberButtonView.Drawer.draw`.
pub fn number_cell(
    value: i32,
    completed: bool,
    active: ColorVm,
    qm: bool,
) -> (CellContent, ColorVm) {
    let v = f64::from(value) / 1000.0;
    let color = if completed {
        active
    } else if v < 0.0 {
        ColorVm::Contrast40
    } else {
        ColorVm::Contrast60
    };
    let content = if v == f64::from(Entry::SKIP) / 1000.0 {
        CellContent::Glyph {
            glyph: Glyph::Skipped,
            stroked: false,
        }
    } else if v >= 0.0 {
        CellContent::Number {
            text: habits_domain::cards::to_short_string(v),
        }
    } else if qm {
        CellContent::Glyph {
            glyph: Glyph::Question,
            stroked: false,
        }
    } else {
        CellContent::Number {
            text: "0".to_owned(),
        }
    };
    (content, color)
}

/// `ListHabitsSelectionMenu.onPrepareActionMode` + the behaviour's `can*`.
fn selection_vm(model: &Model) -> SelectionVm {
    let selected: Vec<_> = model
        .list
        .selection
        .iter()
        .filter_map(|u| model.cache.habit(u))
        .collect();
    SelectionVm {
        title: model.list.selection.len().to_string(),
        can_edit: selected.len() == 1,
        can_archive: selected.iter().all(|h| !h.archived),
        can_unarchive: selected.iter().all(|h| h.archived),
        can_notify: model.prefs.is_developer(),
        edit_label: strings::EDIT.to_owned(),
        color_label: strings::COLOR_PICKER_DEFAULT_TITLE.to_owned(),
        archive_label: strings::ARCHIVE.to_owned(),
        unarchive_label: strings::UNARCHIVE.to_owned(),
        categorize_label: strings::CATEGORIZE.to_owned(),
        delete_label: strings::DELETE.to_owned(),
        notify_label: strings::REMINDER.to_owned(),
    }
}

/// `ListHabitsMenu.createMenuItems` + `updateArrows`.
fn menu_vm(model: &Model) -> ListMenuVm {
    let prefs = &model.prefs;
    let arrow_of = |kind: SortKind| -> Option<SortArrow> {
        let primary = primary_order_pref(prefs);
        let (k, arrow) = match primary {
            Order::ByNameAsc => (SortKind::ByName, SortArrow::Down),
            Order::ByNameDesc => (SortKind::ByName, SortArrow::Up),
            Order::ByColorAsc => (SortKind::ByColor, SortArrow::Down),
            Order::ByColorDesc => (SortKind::ByColor, SortArrow::Up),
            Order::ByScoreAsc => (SortKind::ByScore, SortArrow::Down),
            Order::ByScoreDesc => (SortKind::ByScore, SortArrow::Up),
            Order::ByStatusAsc => (SortKind::ByStatus, SortArrow::Down),
            Order::ByStatusDesc => (SortKind::ByStatus, SortArrow::Up),
            Order::ByPosition => (SortKind::Manually, SortArrow::Up),
        };
        (k == kind).then_some(arrow)
    };
    let sort = [
        (SortKind::Manually, strings::MANUALLY),
        (SortKind::ByName, strings::BY_NAME),
        (SortKind::ByColor, strings::BY_COLOR),
        (SortKind::ByScore, strings::BY_SCORE),
        (SortKind::ByStatus, strings::BY_STATUS),
    ]
    .into_iter()
    .map(|(kind, label)| SortItemVm {
        kind,
        label: label.to_owned(),
        arrow: arrow_of(kind),
    })
    .collect();
    let hide_completed_label = if prefs.are_question_marks_enabled() || prefs.is_skip_enabled() {
        strings::HIDE_ENTERED
    } else {
        strings::HIDE_COMPLETED
    };
    ListMenuVm {
        sort,
        hide_archived: CheckItemVm {
            label: strings::HIDE_ARCHIVED.to_owned(),
            checked: !prefs.show_archived(),
        },
        hide_completed: CheckItemVm {
            label: hide_completed_label.to_owned(),
            checked: !prefs.show_completed(),
        },
        night_mode: CheckItemVm {
            label: strings::NIGHT_MODE.to_owned(),
            checked: model.is_night_mode(),
        },
        filter_label: strings::FILTER.to_owned(),
        sort_label: strings::SORT.to_owned(),
        search_label: strings::SEARCH.to_owned(),
        settings_label: strings::ACTION_SETTINGS.to_owned(),
        help_label: strings::HELP.to_owned(),
        about_label: strings::ABOUT.to_owned(),
        reorder_label: strings::REORDER.to_owned(),
        reorder_done_label: strings::DONE.to_owned(),
    }
}

/// `preferences.defaultPrimaryOrder` as the menu reads it (the stored name).
fn primary_order_pref(prefs: &Prefs) -> Order {
    prefs::order_from_name(&prefs.get_string(prefs::keys::DEFAULT_ORDER, "BY_POSITION"))
        .unwrap_or(Order::ByPosition)
}
