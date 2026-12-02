import Foundation
import HabitsKit
import HabitsTestSupport
import XCTest

/// The colours the shell draws with, and the bundle metadata the code
/// relies on (what xtool merges into the app and widget Info.plists).
final class PaletteTests: XCTestCase {
    func testPalettesMatchUpstream() {
        XCTAssertEqual(ThemeColors.lightPalette.count, 20)
        XCTAssertEqual(ThemeColors.darkPalette.count, 20)
        XCTAssertEqual(ThemeColors.widgetPalette.count, 20)
        // red_700, blue_700, grey_500 (light); red_200, blue_300 (dark).
        XCTAssertEqual(ThemeColors.light.palette(0), ARGB(0xFFD3_2F2F))
        XCTAssertEqual(ThemeColors.light.palette(11), ARGB(0xFF19_76D2))
        XCTAssertEqual(ThemeColors.light.palette(19), ARGB(0xFF9E_9E9E))
        XCTAssertEqual(ThemeColors.dark.palette(0), ARGB(0xFFEF_9A9A))
        XCTAssertEqual(ThemeColors.dark.palette(11), ARGB(0xFF64_B5F6))
        XCTAssertEqual(ThemeColors.widget.palette(12), ARGB(0xFF62_75F0))
        XCTAssertEqual(ThemeColors.light.palette(99), ThemeColors.light.palette(19), "out of range: the last")
    }

    func testThemeSelection() {
        XCTAssertEqual(ThemeColors.from(ThemeVm(dark: false, pureBlack: true)), .light)
        XCTAssertEqual(ThemeColors.from(ThemeVm(dark: true, pureBlack: false)), .dark)
        XCTAssertEqual(ThemeColors.from(ThemeVm(dark: true, pureBlack: true)), .pureBlack)
        XCTAssertEqual(ThemeColors.light.resolve(.palette(index: 3)), ThemeColors.lightPalette[3])
        XCTAssertEqual(ThemeColors.dark.resolve(.contrast40), ThemeColors.dark.contrast40)
        XCTAssertEqual(ThemeColors.dark.resolve(.contrast60), ARGB(0xFF9E_9E9E))
    }

    func testChartColours() {
        let theme = ThemeColors.light
        let habit = ARGB(0xFFD8_1B60)
        XCTAssertEqual(theme.square(.on, habit: habit), habit)
        XCTAssertEqual(theme.square(.off, habit: habit), theme.contrast20)
        XCTAssertEqual(theme.square(.grey, habit: habit), theme.contrast60)
        XCTAssertEqual(theme.square(.dimmed, habit: habit), habit.mixed(with: theme.cardBackground, fraction: 0.5))
        XCTAssertEqual(theme.streak(.strong, habit: habit), ARGB(0xC0D8_1B60))
        XCTAssertEqual(theme.streak(.light, habit: habit), ARGB(0x60D8_1B60))
        XCTAssertEqual(theme.frequency(0, habit: habit), theme.contrast20)
        XCTAssertEqual(theme.frequency(3, habit: habit), habit)
        XCTAssertEqual(ARGB(0xFFFF_FFFF).mixed(with: ARGB(0xFF00_0000), fraction: 0.5), ARGB(0xFF80_8080))
        // A dark square takes the light card colour; a pale one the grey.
        XCTAssertEqual(theme.dayLabel(on: habit), theme.cardBackground)
        XCTAssertEqual(theme.dayLabel(on: theme.contrast20), theme.contrast60)
        XCTAssertEqual(ThemeColors.widget.dayLabel(on: habit), ThemeColors.widget.highContrast)
    }
}

final class PackagingTests: XCTestCase {
    private func plist(_ name: String) throws -> [String: Any] {
        try plist(path: "Support/\(name)")
    }

    private func plist(path: String) throws -> [String: Any] {
        let data = try Data(contentsOf: Repo.shell.appendingPathComponent(path))
        return try XCTUnwrap(PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any])
    }

    /// A plist value with dictionaries in key order, for comparing.
    private func canonical(_ value: Any) -> String {
        switch value {
        case let dictionary as [String: Any]:
            return "{" + dictionary.keys.sorted().map { "\($0)=\(canonical(dictionary[$0]!))" }.joined(separator: ";") + "}"
        case let array as [Any]:
            return "[" + array.map(canonical).joined(separator: ",") + "]"
        default:
            return "\(value)"
        }
    }

    func testAppInfoPlistMatchesTheCode() throws {
        let info = try plist("Habits-Info.plist")
        let schemes = (info["CFBundleURLTypes"] as? [[String: Any]])?.flatMap { $0["CFBundleURLSchemes"] as? [String] ?? [] }
        XCTAssertEqual(schemes, [DeepLink.scheme], "deep links and the OIDC redirect share the app's scheme")
        XCTAssertEqual(info["CFBundleDisplayName"] as? String, "Tandem")
        XCTAssertTrue((info["BGTaskSchedulerPermittedIdentifiers"] as? [String])?.contains("com.idanreed.tandem.sync") == true)
        XCTAssertTrue((info["UIBackgroundModes"] as? [String])?.contains("fetch") == true)
        XCTAssertNil(info["NSAppTransportSecurity"], "every configuration's keys: no ATS exception")
    }

    /// `ios-codegen` writes the app's Info.plist per configuration and
    /// `ios-build` hands xtool the one it builds: the release app carries no
    /// App Transport Security exception, the debug app only
    /// `NSAllowsLocalNetworking` (dev-oidc and a dev server).
    func testOnlyTheDebugAppMayUsePlainHTTP() throws {
        let shared = try plist("Habits-Info.plist")
        let release = try plist(path: "Generated/Info/Habits-Info.release.plist")
        let debug = try plist(path: "Generated/Info/Habits-Info.debug.plist")

        XCTAssertNil(release["NSAppTransportSecurity"], "a release build is https only")
        XCTAssertEqual(canonical(release), canonical(shared), "release: the shared keys, nothing else")

        let ats = try XCTUnwrap(debug["NSAppTransportSecurity"] as? [String: Any])
        XCTAssertEqual(ats.keys.sorted(), ["NSAllowsLocalNetworking"], "no blanket HTTP")
        XCTAssertEqual(ats["NSAllowsLocalNetworking"] as? Bool, true)
        var rest = debug
        rest["NSAppTransportSecurity"] = nil
        XCTAssertEqual(canonical(rest), canonical(shared), "debug: the shared keys plus the ATS exception")

        let xtool = try String(contentsOf: Repo.shell.appendingPathComponent("xtool.yml"), encoding: .utf8)
        XCTAssertTrue(xtool.contains("\ninfoPath: Generated/Info/Habits-Info.plist\n"), "xtool builds the generated plist")
    }

    func testWidgetExtensionAndAppGroup() throws {
        let widget = try plist("HabitsWidget-Info.plist")
        XCTAssertEqual(
            (widget["NSExtension"] as? [String: Any])?["NSExtensionPointIdentifier"] as? String,
            "com.apple.widgetkit-extension")
        for name in ["Habits.entitlements", "HabitsWidget.entitlements"] {
            XCTAssertEqual(try plist(name)["com.apple.security.application-groups"] as? [String], [AppGroup.requested], name)
        }
    }
}
