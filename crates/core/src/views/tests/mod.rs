//! Tests for the view builders: ported upstream tests (see
//! `docs/test-port-views.md`), chart shaping derived from the Android views,
//! and the ViewModel snapshots exported to `fixtures/viewmodels/`.

mod actions_test;
mod charts_test;
mod fixtures;
mod format_test;
mod reminders_test;
mod show_test;
mod snapshots_test;
#[cfg(feature = "facet_typegen")]
mod typegen_test;
mod widgets_test;
