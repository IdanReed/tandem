// swift-tools-version: 6.0
// iOS shell. One SwiftPM package serves three builds over the same Sources/:
//   - xtool on Linux (this file + xtool.yml) -> Habits.app / Habits.ipa
//   - `swift test` on Linux for the non-UI glue (HabitsCore)
//   - later, Xcode on a Mac (XcodeGen spec or `xtool dev generate-xcode-project`)
// See docs/adr/0003-ios-on-linux.md.
import PackageDescription

// Rust staticlibs are staged here (gitignored), one directory per Rust target
// triple, by `nix run .#ios-build` and `nix run .#swift-linux-test`.
let rustLibs = Context.packageDirectory + "/.rust"

let package = Package(
    name: "Habits",
    platforms: [.iOS(.v17)],
    products: [
        // The app. xtool.yml selects it with `product: Habits`; the name becomes
        // the executable and bundle name (Habits.app).
        .library(name: "Habits", targets: ["HabitsApp"]),
        // WidgetKit extension, packed by xtool as PlugIns/HabitsWidget.appex.
        .library(name: "HabitsWidget", targets: ["HabitsWidget"]),
        // Non-UI glue. Also what an Xcode project links as a local package.
        .library(name: "HabitsCore", targets: ["HabitsCore"]),
    ],
    targets: [
        // C declarations of the Rust staticlib; the module map links it.
        .systemLibrary(name: "CHabitsFFI", path: "Sources/CHabitsFFI"),
        .target(
            name: "HabitsCore",
            dependencies: ["CHabitsFFI"],
            linkerSettings: [
                .unsafeFlags(["-L\(rustLibs)/aarch64-apple-ios"], .when(platforms: [.iOS])),
                .unsafeFlags(["-L\(rustLibs)/x86_64-unknown-linux-gnu"], .when(platforms: [.linux])),
            ]
        ),
        // SwiftUI and WidgetKit code: compiled only where those frameworks
        // exist (`#if canImport`), so the package still builds on Linux.
        // Swift 5 mode until these have compiled against the Darwin SDK once.
        .target(
            name: "HabitsApp",
            dependencies: ["HabitsCore"],
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        .target(
            name: "HabitsWidget",
            dependencies: ["HabitsCore"],
            swiftSettings: [.swiftLanguageMode(.v5)]
        ),
        .testTarget(name: "HabitsCoreTests", dependencies: ["HabitsCore"]),
    ]
)
