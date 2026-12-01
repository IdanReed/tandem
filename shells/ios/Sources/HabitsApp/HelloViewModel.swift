#if canImport(SwiftUI)
import Combine
import Foundation
import HabitsCore
#if canImport(WidgetKit)
import WidgetKit
#endif

/// S3 spike screen state. `ObservableObject` + `@Published` rather than
/// `@Observable`, which relies on macros xtool handles poorly (xtool #197).
@MainActor
final class HelloViewModel: ObservableObject {
    @Published private(set) var answer = "…"
    @Published private(set) var detail = ""
    @Published private(set) var appGroup = ""

    func load() {
        answer = String(RustBridge.answer())
        detail = "\(RustBridge.greeting()) · SQLite says \(RustBridge.sqliteAnswer())"

        // Hand the value to the widget through the App Group, which checks
        // that free-account signing kept the group working.
        let group = AppGroup.current
        if let shared = UserDefaults(suiteName: group) {
            shared.set("Hello from Rust: \(answer)", forKey: AppGroup.spikeGreetingKey)
            appGroup = group
        } else {
            appGroup = "\(group) (unavailable)"
        }
        #if canImport(WidgetKit)
        WidgetCenter.shared.reloadAllTimelines()
        #endif
    }
}
#endif
