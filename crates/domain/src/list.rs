//! The list screen's filtering and ordering, ported from `HabitMatcher`,
//! `HabitList.Order` + `MemoryHabitList`'s comparators, the sort toggles of
//! `ListHabitsMenuBehavior`, `MemoryHabitList.reorder`/`moveBefore`/`moveAfter`
//! and `ListHabitsPresenter.buildState`.
//!
//! Upstream keeps habits in a mutable, observable `HabitList`; here the same
//! logic operates on slices of [`ListHabit`] items (a habit plus its computed
//! data), and habit identity is the uuid.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::habit::ComputedHabit;
use crate::jvm;
use crate::models::{Habit, PaletteColor};
use crate::time::LocalDate;

/// A habit together with its derived data, as the list screen sees it.
pub trait ListHabit {
    fn habit(&self) -> &Habit;
    fn computed(&self) -> &ComputedHabit;
}

/// A [`ListHabit`] whose definition can be updated (for reordering).
pub trait ListHabitMut: ListHabit {
    fn habit_mut(&mut self) -> &mut Habit;
}

impl ListHabit for (Habit, ComputedHabit) {
    fn habit(&self) -> &Habit {
        &self.0
    }
    fn computed(&self) -> &ComputedHabit {
        &self.1
    }
}

impl ListHabitMut for (Habit, ComputedHabit) {
    fn habit_mut(&mut self) -> &mut Habit {
        &mut self.0
    }
}

impl ListHabit for (&Habit, &ComputedHabit) {
    fn habit(&self) -> &Habit {
        self.0
    }
    fn computed(&self) -> &ComputedHabit {
        self.1
    }
}

impl<T: ListHabit + ?Sized> ListHabit for &T {
    fn habit(&self) -> &Habit {
        (**self).habit()
    }
    fn computed(&self) -> &ComputedHabit {
        (**self).computed()
    }
}

/// Upstream `HabitMatcher`. `Default` is upstream's default constructor
/// (archived habits excluded, everything else allowed).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HabitMatcher {
    pub is_archived_allowed: bool,
    pub is_reminder_required: bool,
    pub is_completed_allowed: bool,
    pub is_entered_allowed: bool,
    pub search_query: String,
}

impl Default for HabitMatcher {
    fn default() -> Self {
        HabitMatcher {
            is_archived_allowed: false,
            is_reminder_required: false,
            is_completed_allowed: true,
            is_entered_allowed: true,
            search_query: String::new(),
        }
    }
}

impl HabitMatcher {
    /// Matches every habit: `HabitMatcher(isArchivedAllowed = true)`, which is
    /// what `HabitList.getFiltered(null)` uses.
    pub fn all() -> Self {
        HabitMatcher {
            is_archived_allowed: true,
            ..Default::default()
        }
    }

    /// Upstream `HabitMatcher.WITH_ALARM`.
    pub fn with_alarm() -> Self {
        HabitMatcher {
            is_archived_allowed: true,
            is_reminder_required: true,
            ..Default::default()
        }
    }

    /// The list screen's filter (`ListHabitsMenuBehavior.updateAdapterFilter`):
    /// with question marks enabled, "hide completed" hides habits that have
    /// any entry today; otherwise it hides habits completed today.
    pub fn for_list_screen(
        show_archived: bool,
        show_completed: bool,
        search_query: impl Into<String>,
        question_marks_enabled: bool,
    ) -> Self {
        let mut matcher = HabitMatcher {
            is_archived_allowed: show_archived,
            search_query: search_query.into(),
            ..Default::default()
        };
        if question_marks_enabled {
            matcher.is_entered_allowed = show_completed;
        } else {
            matcher.is_completed_allowed = show_completed;
        }
        matcher
    }

    /// Upstream `matches`. The search is a case-insensitive substring match
    /// on name, question and notes (description), with the query trimmed.
    pub fn matches(&self, habit: &Habit, computed: &ComputedHabit, today: LocalDate) -> bool {
        if !self.is_archived_allowed && habit.archived {
            return false;
        }
        if self.is_reminder_required && !habit.has_reminder() {
            return false;
        }
        if !self.is_completed_allowed && computed.is_completed_on(today) {
            return false;
        }
        if !self.is_entered_allowed
            && computed.computed_entries.get_value(today) != crate::models::Entry::UNKNOWN
        {
            return false;
        }
        if !self.search_query.is_empty() {
            let q = jvm::trim(&self.search_query);
            if !q.is_empty()
                && !jvm::contains_ignore_case(&habit.name, q)
                && !jvm::contains_ignore_case(&habit.question, q)
                && !jvm::contains_ignore_case(&habit.description, q)
            {
                return false;
            }
        }
        true
    }

    pub fn matches_item(&self, item: &impl ListHabit, today: LocalDate) -> bool {
        self.matches(item.habit(), item.computed(), today)
    }
}

/// Upstream `HabitList.getFiltered`: the matching items, in input order.
pub fn filter<'a, T: ListHabit>(
    items: &'a [T],
    matcher: &HabitMatcher,
    today: LocalDate,
) -> Vec<&'a T> {
    items
        .iter()
        .filter(|item| matcher.matches_item(*item, today))
        .collect()
}

/// Upstream `HabitList.Order`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Order {
    ByNameAsc,
    ByNameDesc,
    ByColorAsc,
    ByColorDesc,
    ByScoreAsc,
    ByScoreDesc,
    ByStatusAsc,
    ByStatusDesc,
    ByPosition,
}

/// `MemoryHabitList.categoryComparator`: uncategorised habits first, then
/// categories by their trimmed, lowercased name.
pub fn compare_category(h1: &Habit, h2: &Habit) -> Ordering {
    let c1 = jvm::trim(&h1.category);
    let c2 = jvm::trim(&h2.category);
    match (c1.is_empty(), c2.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => jvm::compare_str(&c1.to_lowercase(), &c2.to_lowercase()),
    }
}

/// `MemoryHabitList.getComparatorByOrder`.
pub fn compare_by_order(
    order: Order,
    h1: &impl ListHabit,
    h2: &impl ListHabit,
    today: LocalDate,
) -> Ordering {
    let name = || jvm::compare_str(&h1.habit().name, &h2.habit().name);
    let color = || h1.habit().color.0.cmp(&h2.habit().color.0);
    // Upstream names these the other way round: its "scoreComparatorDesc"
    // sorts ascending, and BY_SCORE_DESC uses it.
    let score = || {
        jvm::compare_f64(
            h1.computed().score(today).value,
            h2.computed().score(today).value,
        )
    };
    let status_desc = || {
        let (c1, c2) = (
            h1.computed().is_completed_on(today),
            h2.computed().is_completed_on(today),
        );
        if c1 != c2 {
            return if c1 {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let (n1, n2) = (h1.habit().is_numerical(), h2.habit().is_numerical());
        if n1 != n2 {
            return if n1 {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let v1 = h1.computed().computed_entries.get_value(today);
        let v2 = h2.computed().computed_entries.get_value(today);
        v2.cmp(&v1)
    };
    match order {
        Order::ByPosition => h1.habit().position.cmp(&h2.habit().position),
        Order::ByNameAsc => name(),
        Order::ByNameDesc => name().reverse(),
        Order::ByColorAsc => color(),
        Order::ByColorDesc => color().reverse(),
        Order::ByScoreDesc => score(),
        Order::ByScoreAsc => score().reverse(),
        Order::ByStatusDesc => status_desc(),
        Order::ByStatusAsc => status_desc().reverse(),
    }
}

/// `MemoryHabitList.getComposedComparatorByOrder`: category first, then the
/// primary order, then the secondary order.
pub fn compare(
    h1: &impl ListHabit,
    h2: &impl ListHabit,
    primary: Order,
    secondary: Order,
    today: LocalDate,
) -> Ordering {
    compare_category(h1.habit(), h2.habit())
        .then_with(|| compare_by_order(primary, h1, h2, today))
        .then_with(|| compare_by_order(secondary, h1, h2, today))
}

/// Upstream `resort()`: a stable sort by [`compare`]. Items that compare
/// equal keep their input order (upstream: the parent list's order).
pub fn sort<T: ListHabit>(items: &mut [T], primary: Order, secondary: Order, today: LocalDate) {
    items.sort_by(|a, b| compare(a, b, primary, secondary, today));
}

/// Upstream's display order: the order a `HabitList` with these sort orders
/// iterates in (category first, then `primary`, then `secondary`; ties keep
/// the input order). Returns indices into `items`.
///
/// This is also the order of upstream's CSV export (`HabitList.writeCSV`
/// and the `NNN` folder prefixes).
pub fn display_order<T: ListHabit>(
    items: &[T],
    primary: Order,
    secondary: Order,
    today: LocalDate,
) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..items.len()).collect();
    indices.sort_by(|&a, &b| compare(&items[a], &items[b], primary, secondary, today));
    indices
}

/// [`display_order`], as references to the items.
pub fn sorted<T: ListHabit>(
    items: &[T],
    primary: Order,
    secondary: Order,
    today: LocalDate,
) -> Vec<&T> {
    display_order(items, primary, secondary, today)
        .into_iter()
        .map(|i| &items[i])
        .collect()
}

/// The list screen's sort menu state (`ListHabitsMenuBehavior` +
/// `MemoryHabitList`'s defaults: manual order, then by name).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SortOrder {
    pub primary: Order,
    pub secondary: Order,
}

impl Default for SortOrder {
    fn default() -> Self {
        SortOrder {
            primary: Order::ByPosition,
            secondary: Order::ByNameAsc,
        }
    }
}

impl SortOrder {
    /// Upstream `onSortByManually`.
    pub fn sort_manually(&mut self) {
        self.primary = Order::ByPosition;
    }

    /// Upstream `onSortByColor`.
    pub fn sort_by_color(&mut self) {
        self.toggle(Order::ByColorAsc, Order::ByColorDesc);
    }

    /// Upstream `onSortByScore`.
    pub fn sort_by_score(&mut self) {
        self.toggle(Order::ByScoreDesc, Order::ByScoreAsc);
    }

    /// Upstream `onSortByName`.
    pub fn sort_by_name(&mut self) {
        self.toggle(Order::ByNameAsc, Order::ByNameDesc);
    }

    /// Upstream `onSortByStatus`.
    pub fn sort_by_status(&mut self) {
        self.toggle(Order::ByStatusAsc, Order::ByStatusDesc);
    }

    /// Upstream `onSortToggleBy`: picking a new order demotes the current one
    /// to secondary (unless it is the same order reversed); picking the same
    /// order again reverses it.
    fn toggle(&mut self, default_order: Order, reversed_order: Order) {
        if self.primary != default_order {
            if self.primary != reversed_order {
                self.secondary = self.primary;
            }
            self.primary = default_order;
        } else {
            self.primary = reversed_order;
        }
    }

    /// Drag-to-reorder is only available in manual order.
    pub fn is_sortable(&self) -> bool {
        self.primary == Order::ByPosition
    }
}

/// Why a reorder was rejected (upstream throws `IllegalStateException` for
/// [`ReorderError::NotManualOrder`], `IllegalArgumentException` otherwise).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReorderError {
    /// The list is not in [`Order::ByPosition`].
    NotManualOrder,
    /// A habit is not in the list.
    NotInList,
    /// Moving a habit relative to itself.
    SameHabit,
}

fn index_of<T: ListHabit>(list: &[T], uuid: &str) -> Option<usize> {
    list.iter().position(|h| h.habit().uuid == uuid)
}

fn renumber<T: ListHabitMut>(list: &mut [T]) {
    for (position, h) in list.iter_mut().enumerate() {
        h.habit_mut().position = position as i32;
    }
}

/// Upstream `MemoryHabitList.reorder(from, to)`: moves `from` to the index
/// `to` occupies, then renumbers every position. `list` is in display order.
pub fn reorder<T: ListHabitMut>(
    list: &mut Vec<T>,
    from: &str,
    to: &str,
    primary: Order,
) -> Result<(), ReorderError> {
    if primary != Order::ByPosition {
        return Err(ReorderError::NotManualOrder);
    }
    let from_pos = index_of(list, from).ok_or(ReorderError::NotInList)?;
    let to_pos = index_of(list, to).ok_or(ReorderError::NotInList)?;
    let habit = list.remove(from_pos);
    list.insert(to_pos, habit);
    renumber(list);
    Ok(())
}

/// Upstream `MemoryHabitList.moveBefore`.
pub fn move_before<T: ListHabitMut>(
    list: &mut Vec<T>,
    habit: &str,
    reference: &str,
    primary: Order,
) -> Result<(), ReorderError> {
    move_relative(list, habit, reference, primary, true)
}

/// Upstream `MemoryHabitList.moveAfter`.
pub fn move_after<T: ListHabitMut>(
    list: &mut Vec<T>,
    habit: &str,
    reference: &str,
    primary: Order,
) -> Result<(), ReorderError> {
    move_relative(list, habit, reference, primary, false)
}

fn move_relative<T: ListHabitMut>(
    list: &mut Vec<T>,
    habit: &str,
    reference: &str,
    primary: Order,
    before: bool,
) -> Result<(), ReorderError> {
    if primary != Order::ByPosition {
        return Err(ReorderError::NotManualOrder);
    }
    let from_pos = index_of(list, habit).ok_or(ReorderError::NotInList)?;
    index_of(list, reference).ok_or(ReorderError::NotInList)?;
    if habit == reference {
        return Err(ReorderError::SameHabit);
    }
    let moved = list.remove(from_pos);
    let ref_pos = index_of(list, reference).expect("reference is still in the list");
    list.insert(if before { ref_pos } else { ref_pos + 1 }, moved);
    renumber(list);
    Ok(())
}

/// Upstream `HabitCardState`: one row of the list screen. Upstream keys rows
/// by the local row id; here it is the uuid.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HabitCardState {
    pub uuid: String,
    pub name: String,
    pub color: PaletteColor,
    pub unit: String,
    pub is_numerical: bool,
    pub archived: bool,
    /// Today's score.
    pub score: f64,
    /// Computed values for the last `checkmark_count` days, newest first.
    pub checkmarks: Vec<i32>,
    pub completed: Vec<bool>,
    pub notes: Vec<String>,
    pub category: String,
}

/// Upstream `ListHabitsState`, without the theme.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListHabitsState {
    pub items: Vec<HabitCardState>,
    pub has_habits: bool,
    pub primary_order: Order,
    pub secondary_order: Order,
    pub is_sortable: bool,
    pub checkmark_count: i32,
}

/// Upstream `ListHabitsPresenter.buildState`: filters `all_habits`, sorts
/// them, and takes the last `checkmark_count` days of each. `None` matches
/// every habit, like upstream's `null` filter.
///
/// Upstream sorts in three stable steps, and ties under the final order keep
/// the earlier steps' order: `getFiltered` sorts by the app list's own orders
/// (never changed from manual, then by name), then setting the primary order
/// resorts with the list's secondary order (by name), then setting the
/// secondary order resorts again. This replicates all three, so the input
/// order only matters between habits with equal category, position and name.
pub fn build_list_state<T: ListHabit>(
    all_habits: &[T],
    filter_by: Option<&HabitMatcher>,
    primary_order: Order,
    secondary_order: Order,
    checkmark_count: i32,
    today: LocalDate,
) -> ListHabitsState {
    let all = HabitMatcher::all();
    let matcher = filter_by.unwrap_or(&all);
    let parent = SortOrder::default();
    let mut view = filter(all_habits, matcher, today);
    sort(&mut view, parent.primary, parent.secondary, today);
    sort(&mut view, primary_order, parent.secondary, today);
    sort(&mut view, primary_order, secondary_order, today);

    let date_from = today.minus(checkmark_count - 1);
    let items = view
        .into_iter()
        .map(|item| {
            let habit = item.habit();
            let computed = item.computed();
            let entries = computed.computed_entries.get_by_interval(date_from, today);
            HabitCardState {
                uuid: habit.uuid.clone(),
                name: habit.name.clone(),
                color: habit.color,
                unit: habit.unit.clone(),
                is_numerical: habit.is_numerical(),
                archived: habit.archived,
                score: computed.score(today).value,
                checkmarks: entries.iter().map(|e| e.value).collect(),
                completed: entries.iter().map(|e| e.completed).collect(),
                notes: entries.into_iter().map(|e| e.notes).collect(),
                category: habit.category.clone(),
            }
        })
        .collect();

    ListHabitsState {
        items,
        has_habits: !all_habits.is_empty(),
        primary_order,
        secondary_order,
        is_sortable: primary_order == Order::ByPosition,
        checkmark_count,
    }
}
