//! The data path: `DashboardData` → `ReplicaState` → `habits_domain::recompute`.
//! Everything is computed per request; the data is small.

use habits_domain::list::ListHabit;
use habits_domain::{Clock, ComputedHabit, EntryList, Habit, recompute};
use habits_sync::ReplicaState;

use crate::format::path_segment;
use crate::{DashboardData, DashboardUser};

/// One live habit with its original entries and derived data.
pub struct LoadedHabit {
    pub habit: Habit,
    pub entries: EntryList,
    pub computed: ComputedHabit,
}

impl ListHabit for LoadedHabit {
    fn habit(&self) -> &Habit {
        &self.habit
    }
    fn computed(&self) -> &ComputedHabit {
        &self.computed
    }
}

fn load(state: &ReplicaState, habit: Habit, clock: Clock) -> LoadedHabit {
    let entries = state.entries(&habit.uuid);
    let computed = recompute(&habit, &entries, clock);
    LoadedHabit {
        habit,
        entries,
        computed,
    }
}

/// Every live habit, in manual order (`ReplicaState::habits`).
pub fn load_habits(state: &ReplicaState, clock: Clock) -> Vec<LoadedHabit> {
    state
        .habits()
        .into_iter()
        .map(|h| load(state, h, clock))
        .collect()
}

/// One live habit by uuid; `None` if unknown or deleted.
pub fn load_habit(state: &ReplicaState, uuid: &str, clock: Clock) -> Option<LoadedHabit> {
    state
        .habits()
        .into_iter()
        .find(|h| h.uuid == uuid)
        .map(|h| load(state, h, clock))
}

/// The URL key of a user: the username, or the numeric id when the username
/// is empty or shared with another user.
pub fn user_key(user: &DashboardUser, all: &[DashboardUser]) -> String {
    let unique = all.iter().filter(|u| u.username == user.username).count() == 1;
    if !user.username.is_empty() && unique && user.username.parse::<i64>().is_err() {
        user.username.clone()
    } else {
        user.id.to_string()
    }
}

/// The user a URL key names (see [`user_key`]).
pub fn find_user(data: &dyn DashboardData, key: &str) -> Result<Option<DashboardUser>, String> {
    let users = data.users()?;
    let found = users.iter().find(|u| user_key(u, &users) == key).cloned();
    Ok(found)
}

/// `/u/{user}/h/{uuid}` for a user and habit.
pub fn habit_path(user_key: &str, uuid: &str) -> String {
    format!("/u/{}/h/{}", path_segment(user_key), path_segment(uuid))
}

/// How the dashboard names a user.
pub fn display_name(user: &DashboardUser) -> String {
    if user.username.is_empty() {
        format!("User {}", user.id)
    } else {
        user.username.clone()
    }
}
