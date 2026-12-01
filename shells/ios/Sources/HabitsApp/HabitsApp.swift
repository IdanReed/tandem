// UI code exists only where SwiftUI does; on Linux this target is empty so
// `swift test` can build the package.
#if canImport(SwiftUI)
import SwiftUI

@main
struct HabitsApp: App {
    @StateObject private var model = HelloViewModel()

    var body: some Scene {
        WindowGroup {
            HelloView(model: model)
        }
    }
}
#endif
