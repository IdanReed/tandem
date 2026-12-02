//! Behaviour tests: ports of upstream's core tests (tracked in
//! `docs/test-port-core.md`), flows beyond upstream (sync, import/export),
//! and the view-model fixtures.

mod app_test;
mod backup_folder_test;
mod commands_test;
mod edit_habit_test;
mod fixtures_test;
mod harness;
mod hint_list_test;
mod io_test;
mod list_habits_behavior_test;
mod list_habits_menu_behavior_test;
mod list_habits_selection_menu_behavior_test;
mod reminders_test;
mod settings_test;
mod show_habit_menu_presenter_test;
mod sync_test;
mod widget_behavior_test;
