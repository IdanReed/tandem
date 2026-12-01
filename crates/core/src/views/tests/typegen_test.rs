//! The ViewModels go through Crux's facet typegen (Kotlin and Swift), as the
//! shells will get them once the app's `ViewModel` embeds them. Runs with
//! `--features facet_typegen`.

use crux_core::type_generation::facet::{Config, TypeRegistry};

use crate::views::ViewPrefs;
use crate::views::actions::EntryAction;
use crate::views::reminders::{
    LocalDateTime, ReminderDecision, ReminderNotification, ReminderSchedule, SnoozePickerViewModel,
};
use crate::views::show::{HistoryEditorViewModel, ShowHabitViewModel};
use crate::views::widgets::{WidgetPickerViewModel, WidgetViewModel};

#[test]
fn view_models_generate_kotlin_and_swift() {
    let mut registry = TypeRegistry::new();
    registry
        .register_type::<ShowHabitViewModel>()
        .unwrap()
        .register_type::<HistoryEditorViewModel>()
        .unwrap()
        .register_type::<WidgetViewModel>()
        .unwrap()
        .register_type::<WidgetPickerViewModel>()
        .unwrap()
        .register_type::<ReminderNotification>()
        .unwrap()
        .register_type::<SnoozePickerViewModel>()
        .unwrap()
        .register_type::<ReminderSchedule>()
        .unwrap()
        .register_type::<ReminderDecision>()
        .unwrap()
        .register_type::<EntryAction>()
        .unwrap()
        .register_type::<LocalDateTime>()
        .unwrap()
        .register_type::<ViewPrefs>()
        .unwrap();
    let typegen = registry.build().unwrap();

    let out =
        std::env::temp_dir().join(format!("habits-core-views-typegen-{}", std::process::id()));
    typegen
        .kotlin(&Config::builder("com.idanreed.habits.shared", out.join("kotlin")).build())
        .unwrap();
    typegen
        .swift(&Config::builder("SharedTypes", out.join("swift")).build())
        .unwrap();
    let kotlin = sources(&out.join("kotlin"), "kt");
    let swift = sources(&out.join("swift"), "swift");
    let _ = std::fs::remove_dir_all(&out);
    for name in [
        "ShowHabitViewModel",
        "HistoryChartViewModel",
        "WidgetViewModel",
        "IosReminderPlan",
    ] {
        // `data class X` / `sealed interface X`; `struct X` / `indirect enum X`.
        let declared = format!(" {name} ");
        assert!(kotlin.contains(&declared), "Kotlin lacks {name}");
        assert!(swift.contains(&declared), "Swift lacks {name}");
    }
}

/// The concatenated `.{ext}` files under `dir`.
fn sources(dir: &std::path::Path, ext: &str) -> String {
    let mut text = String::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            text.push_str(&sources(&path, ext));
        } else if path.extension().is_some_and(|e| e == ext) {
            text.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
        }
    }
    text
}
