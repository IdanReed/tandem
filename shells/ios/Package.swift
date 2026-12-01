// swift-tools-version: 6.0
// iOS shell. One SwiftPM package serves three builds over the same sources:
//   - xtool on Linux (this file + xtool.yml) -> Habits.app / Habits.ipa
//   - `swift build` / `swift test` on Linux for everything that isn't SwiftUI
//   - later, Xcode on a Mac (XcodeGen spec or `xtool dev generate-xcode-project`)
// Architecture and what each target may contain: docs/ios.md.
//
// Generated/ and Sources/CHabitsFFI/boltffi.h come from `nix run .#ios-codegen`
// (git-ignored, like shells/android/generated/): run it before building.
import PackageDescription

// Rust staticlibs are staged here (git-ignored), one directory per Rust target
// triple, by `nix run .#ios-build` and `nix run .#swift-linux-test`.
let rustLibs = Context.packageDirectory + "/.rust"

// Swift 5 language mode everywhere: the generated code isn't Swift 6 clean
// (PLAN §10, Crux #670) and the UI targets haven't met the Darwin SDK yet.
let swift5: [SwiftSetting] = [.swiftLanguageMode(.v5)]

let package = Package(
    name: "Habits",
    platforms: [.iOS(.v17)],
    products: [
        // The app. xtool.yml selects it with `product: Habits`; the name becomes
        // the executable and bundle name (Habits.app).
        .library(name: "Habits", targets: ["HabitsApp"]),
        // WidgetKit extension, packed by xtool as PlugIns/HabitsWidget.appex.
        // It reads widget payloads from the App Group and never links Rust.
        .library(name: "HabitsWidget", targets: ["HabitsWidget"]),
        // Non-UI glue: what an Xcode project links as a local package.
        .library(name: "HabitsCore", targets: ["HabitsCore"]),
    ],
    targets: [
        // ── generated (nix run .#ios-codegen) ──
        // Facet typegen (crates/ffi codegen binary): Event, ViewModel, Effect,
        // Requests and every payload, with bincode serialization.
        .target(name: "Serde", path: "Generated/SharedTypes/Sources/Serde", swiftSettings: swift5),
        .target(
            name: "SharedTypes",
            dependencies: ["Serde"],
            path: "Generated/SharedTypes/Sources/SharedTypes",
            swiftSettings: swift5
        ),
        // C declarations of habits-ffi (boltffi.h); the module map links it.
        .systemLibrary(name: "CHabitsFFI", path: "Sources/CHabitsFFI"),
        // BoltFFI's Swift bindings: CoreFfi and the CruxShell callback.
        .target(
            name: "HabitsFFI",
            dependencies: ["CHabitsFFI"],
            path: "Generated/HabitsFFI",
            swiftSettings: swift5,
            linkerSettings: [
                .unsafeFlags(["-L\(rustLibs)/aarch64-apple-ios"], .when(platforms: [.iOS])),
                .unsafeFlags(["-L\(rustLibs)/x86_64-unknown-linux-gnu"], .when(platforms: [.linux])),
            ]
        ),

        // ── hand-written ──
        // Foundation only, no Rust: the shell's Core (bridge, effect
        // dispatch), effect handlers behind protocols, App Group payloads,
        // deep links, the fixture reader. Built and tested on Linux.
        .target(name: "HabitsKit", dependencies: ["SharedTypes"], swiftSettings: swift5),
        // HabitsKit's Core over the real FFI (links libhabits_ffi.a).
        .target(name: "HabitsCore", dependencies: ["HabitsKit", "HabitsFFI"], swiftSettings: swift5),
        // SwiftUI shared by the app and the widget: palette, charts (Canvas),
        // rings, widget views. Empty where SwiftUI doesn't exist.
        .target(name: "HabitsUI", dependencies: ["HabitsKit"], swiftSettings: swift5),
        // The app: screens, dialogs, and the iOS implementations of the
        // handler protocols (UserNotifications, AuthenticationServices,
        // BackgroundTasks, WidgetKit, Keychain, UIKit). Empty on Linux.
        .target(name: "HabitsApp", dependencies: ["HabitsCore", "HabitsUI"], swiftSettings: swift5),
        // The widget extension: read-only, tapping opens the app. Empty on Linux.
        .target(name: "HabitsWidget", dependencies: ["HabitsUI"], swiftSettings: swift5),

        // Fakes of the handler protocols and test helpers, for both test targets.
        .target(name: "HabitsTestSupport", dependencies: ["HabitsKit"], path: "Tests/HabitsTestSupport", swiftSettings: swift5),
        .testTarget(name: "HabitsKitTests", dependencies: ["HabitsKit", "HabitsTestSupport"], swiftSettings: swift5),
        .testTarget(name: "HabitsCoreTests", dependencies: ["HabitsCore", "HabitsTestSupport"], swiftSettings: swift5),
    ]
)
