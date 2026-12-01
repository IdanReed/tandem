// SwiftUI side of HabitsKit's `ThemeColors`. Everything in HabitsUI is
// SwiftUI, so it compiles only against the Darwin SDK; on Linux the target
// is empty. Unverified until the first SDK build (docs/ios.md).
#if canImport(SwiftUI)
import HabitsKit
import SwiftUI

extension ARGB {
    public var color: Color {
        Color(.sRGB, red: red, green: green, blue: blue, opacity: alpha)
    }
}

extension ThemeColors {
    public func color(_ vm: ColorVm) -> Color { resolve(vm).color }
    public func paletteColor(_ index: Int32) -> Color { palette(index).color }
}

private struct ThemeColorsKey: EnvironmentKey {
    static let defaultValue = ThemeColors.light
}

extension EnvironmentValues {
    /// The app's resolved theme (`ViewModel.theme`), or the widget theme.
    public var habitsTheme: ThemeColors {
        get { self[ThemeColorsKey.self] }
        set { self[ThemeColorsKey.self] = newValue }
    }
}

/// Upstream's sizes (`res/values/dimens.xml`).
public enum Metrics {
    public static let regularText: CGFloat = 16
    public static let smallText: CGFloat = 14
    public static let smallerText: CGFloat = 12
    public static let tinyText: CGFloat = 10
    /// A checkmark or number button in the habit list.
    public static let cellWidth: CGFloat = 44
    public static let rowHeight: CGFloat = 56
}

/// A card as upstream draws them: the theme's card background, title in the
/// habit colour.
public struct Card<Content: View>: View {
    @Environment(\.habitsTheme) private var theme
    let title: String?
    let color: Color
    let content: Content

    public init(title: String?, color: Color, @ViewBuilder content: () -> Content) {
        self.title = title
        self.color = color
        self.content = content()
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let title {
                Text(title).font(.system(size: Metrics.regularText + 2)).foregroundStyle(color)
            }
            content
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(theme.cardBackground.color)
    }
}
#endif
