import Foundation

/// An sRGB colour, 0xAARRGGBB as upstream's resources write it.
public struct ARGB: Hashable {
    public var value: UInt32

    public init(_ value: UInt32) {
        self.value = value
    }

    public var alpha: Double { Double((value >> 24) & 0xFF) / 255 }
    public var red: Double { Double((value >> 16) & 0xFF) / 255 }
    public var green: Double { Double((value >> 8) & 0xFF) / 255 }
    public var blue: Double { Double(value & 0xFF) / 255 }

    /// `self` drawn at `fraction` over `other` (upstream `ColorUtils.mixColors`).
    public func mixed(with other: ARGB, fraction: Double) -> ARGB {
        func channel(_ shift: UInt32) -> UInt32 {
            let a = Double((value >> shift) & 0xFF)
            let b = Double((other.value >> shift) & 0xFF)
            return UInt32((a * fraction + b * (1 - fraction)).rounded()) << shift
        }
        return ARGB(channel(24) | channel(16) | channel(8) | channel(0))
    }

    /// WCAG relative luminance.
    public var luminance: Double {
        func linear(_ c: Double) -> Double { c <= 0.03928 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4) }
        return 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
    }

    /// WCAG contrast ratio.
    public func contrast(with other: ARGB) -> Double {
        let (a, b) = (luminance, other.luminance)
        return (max(a, b) + 0.05) / (min(a, b) + 0.05)
    }

    public func withAlpha(_ alpha: Int) -> ARGB {
        ARGB((value & 0x00FF_FFFF) | (UInt32(max(0, min(255, alpha))) << 24))
    }
}

/// Upstream's themes (`res/values/styles.xml`, `colors.xml`): the 20-colour
/// palettes and the contrast levels the view models refer to. Colours live
/// in code because xtool has no asset catalogs.
public struct ThemeColors: Hashable {
    public var palette: [ARGB]
    public var windowBackground: ARGB
    public var cardBackground: ARGB
    public var contrast0: ARGB
    public var contrast20: ARGB
    public var contrast40: ARGB
    public var contrast60: ARGB
    public var contrast80: ARGB
    public var contrast100: ARGB
    /// Upstream core `Theme.highContrastTextColor` (chart labels on a
    /// transparent widget).
    public var highContrast: ARGB
    public var isDark: Bool

    public func palette(_ index: Int32) -> ARGB {
        palette.indices.contains(Int(index)) ? palette[Int(index)] : palette[palette.count - 1]
    }

    public func resolve(_ color: ColorVm) -> ARGB {
        switch color {
        case .palette(let index): return palette(index)
        case .contrast40: return contrast40
        case .contrast60: return contrast60
        }
    }

    /// `lightPalette`.
    public static let lightPalette: [ARGB] = [
        0xFFD3_2F2F, 0xFFE6_4A19, 0xFFF5_7C00, 0xFFFF_8F00, 0xFFF9_A825, 0xFFAF_B42B, 0xFF7C_B342,
        0xFF38_8E3C, 0xFF00_897B, 0xFF00_ACC1, 0xFF03_9BE5, 0xFF19_76D2, 0xFF30_3F9F, 0xFF5E_35B1,
        0xFF8E_24AA, 0xFFD8_1B60, 0xFF5D_4037, 0xFF42_4242, 0xFF75_7575, 0xFF9E_9E9E,
    ].map(ARGB.init)

    /// `darkPalette`.
    public static let darkPalette: [ARGB] = [
        0xFFEF_9A9A, 0xFFFF_AB91, 0xFFFF_CC80, 0xFFFF_ECB3, 0xFFFF_F59D, 0xFFE6_EE9C, 0xFFC5_E1A5,
        0xFF69_F0AE, 0xFF80_CBC4, 0xFF80_DEEA, 0xFF81_D4FA, 0xFF64_B5F6, 0xFF9F_A8DA, 0xFFB3_9DDB,
        0xFFCE_93D8, 0xFFF4_8FB1, 0xFFBC_AAA4, 0xFFF5_F5F5, 0xFFE0_E0E0, 0xFF9E_9E9E,
    ].map(ARGB.init)

    /// Upstream core `WidgetTheme.color` (the light palette with two lighter
    /// entries for a dark translucent card).
    public static let widgetPalette: [ARGB] = [
        0xFFD3_2F2F, 0xFFE6_4A19, 0xFFF5_7C00, 0xFFFF_8F00, 0xFFF9_A825, 0xFFAF_B42B, 0xFF7C_B342,
        0xFF38_8E3C, 0xFF00_897B, 0xFF00_ACC1, 0xFF03_9BE5, 0xFF19_76D2, 0xFF62_75F0, 0xFF5E_35B1,
        0xFF8E_24AA, 0xFFD8_1B60, 0xFF5D_4037, 0xFF75_7575, 0xFF75_7575, 0xFF9E_9E9E,
    ].map(ARGB.init)

    public static let light = ThemeColors(
        palette: lightPalette, windowBackground: ARGB(0xFFEE_EEEE), cardBackground: ARGB(0xFFFA_FAFA),
        contrast0: ARGB(0xFFFF_FFFF), contrast20: ARGB(0xFFE0_E0E0), contrast40: ARGB(0xFFD8_D8D8),
        contrast60: ARGB(0xFF9E_9E9E), contrast80: ARGB(0xFF61_6161), contrast100: ARGB(0xFF42_4242),
        highContrast: ARGB(0xFF20_2020), isDark: false)

    public static let dark = ThemeColors(
        palette: darkPalette, windowBackground: ARGB(0xFF21_2121), cardBackground: ARGB(0xFF30_3030),
        contrast0: ARGB(0xFF21_2121), contrast20: ARGB(0xFF42_4242), contrast40: ARGB(0xFF52_5252),
        contrast60: ARGB(0xFF9E_9E9E), contrast80: ARGB(0xFFE0_E0E0), contrast100: ARGB(0xFFF5_F5F5),
        highContrast: ARGB(0xFFF5_F5F5), isDark: true)

    public static let pureBlack = ThemeColors(
        palette: darkPalette, windowBackground: ARGB(0xFF00_0000), cardBackground: ARGB(0xFF00_0000),
        contrast0: ARGB(0xFF00_0000), contrast20: ARGB(0xFF21_2121), contrast40: ARGB(0xFF42_4242),
        contrast60: ARGB(0xFF9E_9E9E), contrast80: ARGB(0xFFBD_BDBD), contrast100: ARGB(0xFFEE_EEEE),
        highContrast: ARGB(0xFFF5_F5F5), isDark: true)

    /// `WidgetTheme`: white text over a translucent dark card (the card is
    /// `cardBgColor`, grey 850, at the view model's `background_alpha`).
    public static let widget = ThemeColors(
        palette: widgetPalette, windowBackground: ARGB(0x0000_0000), cardBackground: ARGB(0xFF30_3030),
        contrast0: ARGB(0xFFFF_FFFF), contrast20: ARGB(0x1AFF_FFFF), contrast40: ARGB(0x1AFF_FFFF),
        contrast60: ARGB(0x80FF_FFFF), contrast80: ARGB(0xFF42_4242), contrast100: ARGB(0xFFFF_FFFF),
        highContrast: ARGB(0xFFFF_FFFF), isDark: true)

    public static func from(_ theme: ThemeVm) -> ThemeColors {
        theme.dark ? (theme.pureBlack ? .pureBlack : .dark) : .light
    }

    // MARK: chart colours (docs/core-views.md)

    public func square(_ state: SquareState, habit: ARGB) -> ARGB {
        switch state {
        case .on: return habit
        case .off: return contrast20
        case .grey: return contrast60
        case .dimmed, .hatched: return habit.mixed(with: cardBackground, fraction: 0.5)
        }
    }

    /// The history cell's day label: whichever of the card background and
    /// the medium-contrast colour contrasts more with the square; on a
    /// transparent card (widgets) the high-contrast colour.
    public func dayLabel(on square: ARGB) -> ARGB {
        if cardBackground.alpha < 1 || self == .widget { return highContrast }
        return square.contrast(with: cardBackground) >= square.contrast(with: contrast60) ? cardBackground : contrast60
    }

    public func streak(_ shade: StreakShade, habit: ARGB) -> ARGB {
        switch shade {
        case .full: return habit
        case .strong: return habit.withAlpha(192)
        case .light: return habit.withAlpha(96)
        case .grey: return contrast20
        }
    }

    /// Frequency punchcard: 0 = contrast20 … 3 = habit colour.
    public func frequency(_ shade: Int32, habit: ARGB) -> ARGB {
        switch shade {
        case ...0: return contrast20
        case 1: return habit.mixed(with: contrast20, fraction: 0.34)
        case 2: return habit.mixed(with: contrast20, fraction: 0.67)
        default: return habit
        }
    }
}
