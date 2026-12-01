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
        let data = try Data(contentsOf: Repo.shell.appendingPathComponent("Support/\(name)"))
        return try XCTUnwrap(PropertyListSerialization.propertyList(from: data, format: nil) as? [String: Any])
    }

    func testAppInfoPlistMatchesTheCode() throws {
        let info = try plist("Habits-Info.plist")
        let schemes = (info["CFBundleURLTypes"] as? [[String: Any]])?.flatMap { $0["CFBundleURLSchemes"] as? [String] ?? [] }
        XCTAssertEqual(schemes, [DeepLink.scheme], "deep links and the OIDC redirect share the app's scheme")
        XCTAssertTrue((info["BGTaskSchedulerPermittedIdentifiers"] as? [String])?.contains("com.idanreed.habits.sync") == true)
        XCTAssertTrue((info["UIBackgroundModes"] as? [String])?.contains("fetch") == true)
        let ats = info["NSAppTransportSecurity"] as? [String: Any]
        XCTAssertEqual(ats?["NSAllowsLocalNetworking"] as? Bool, true)
        XCTAssertNil(ats?["NSAllowsArbitraryLoads"], "no blanket HTTP")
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
