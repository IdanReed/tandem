// Home-screen widget content (B4's `views::widgets`), drawn in upstream's
// WidgetTheme. The extension (HabitsWidget) wraps these in WidgetKit; they
// take plain sizes so the app could preview them too.
#if canImport(SwiftUI)
import HabitsKit
import SwiftUI

public enum WidgetSize {
    case small, medium, large

    /// Habits a stack shows at once (no swiping on iOS).
    func stackCount(_ kind: WidgetKind) -> Int {
        switch (kind, self) {
        case (.checkmark, .small): return 4
        case (.checkmark, .medium): return 4
        case (.checkmark, .large): return 8
        case (_, .large): return 2
        default: return 1
        }
    }
}

public struct HabitWidgetView: View {
    let widget: HabitWidgetViewModel
    let size: WidgetSize
    let compact: Bool
    private let theme = ThemeColors.widget

    public init(_ widget: HabitWidgetViewModel, size: WidgetSize, compact: Bool = false) {
        self.widget = widget
        self.size = size
        self.compact = compact
    }

    /// The rounded card's colour: the habit's when a checkmark is checked,
    /// else upstream's widget card, at the view model's opacity.
    public static func background(_ widget: HabitWidgetViewModel) -> Color {
        let theme = ThemeColors.widget
        var base = theme.cardBackground
        if case .checkmark(let content) = widget.content, content.checked {
            base = theme.palette(widget.color)
        }
        return base.withAlpha(Int(widget.backgroundAlpha)).color
    }

    public var body: some View {
        Group {
            switch widget.content {
            case .checkmark(let content):
                checkmark(content)
            case .history(let chart):
                titled { HistoryChartView(chart, color: widget.color, cellSize: cell, scrolls: false) }
            case .score(let chart):
                titled { ScoreChartView(chart, color: widget.color, height: chartHeight, columnWidth: 28, scrolls: false) }
            case .streaks(let chart):
                titled { StreakChartView(chart, color: widget.color, maxRows: streakRows, rowHeight: 16) }
            case .frequency(let chart):
                titled { FrequencyChartView(chart, color: widget.color, cellSize: cell, scrolls: false) }
            case .target(let chart):
                titled { TargetChartView(chart, color: widget.color) }
            }
        }
        .environment(\.habitsTheme, theme)
    }

    private var cell: CGFloat { size == .large && !compact ? 18 : 12 }
    private var chartHeight: CGFloat { size == .large && !compact ? 220 : 110 }
    private var streakRows: Int { size == .large && !compact ? 10 : (size == .small ? 3 : 4) }

    private func titled<Content: View>(@ViewBuilder _ content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(widget.title)
                .font(.system(size: Metrics.smallText, weight: .semibold))
                .foregroundStyle(theme.highContrast.color)
                .lineLimit(1)
            content()
        }
        .padding(8)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func checkmark(_ content: CheckmarkWidgetContent) -> some View {
        let foreground = (content.checked ? theme.contrast0 : theme.contrast60).color
        return VStack(spacing: 4) {
            ZStack {
                Ring(
                    fraction: Double(content.ringFraction), color: foreground,
                    track: foreground.opacity(0.25), lineWidth: compact ? 3 : 4)
                switch content.label {
                case .glyph(let glyph):
                    GlyphView(glyph, stroked: content.strokedLabel, size: compact ? 14 : 20, color: foreground)
                case .text(let text):
                    Text(text).font(.system(size: compact ? 12 : 16, weight: .bold)).foregroundStyle(foreground)
                        .minimumScaleFactor(0.5).lineLimit(1)
                }
            }
            .frame(width: compact ? 36 : 56, height: compact ? 36 : 56)
            Text(widget.title)
                .font(.system(size: compact ? Metrics.tinyText : Metrics.smallerText))
                .foregroundStyle(foreground)
                .lineLimit(2)
                .multilineTextAlignment(.center)
        }
        .padding(6)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// A stack: as many habits as fit, each with its own tap target.
public struct StackWidgetView: View {
    let stack: StackWidgetViewModel
    let size: WidgetSize
    private let theme = ThemeColors.widget

    public init(_ stack: StackWidgetViewModel, size: WidgetSize) {
        self.stack = stack
        self.size = size
    }

    public var body: some View {
        let shown = Array(stack.items.prefix(size.stackCount(stack.kind)))
        if shown.isEmpty {
            Text(stack.emptyLabel)
                .font(.system(size: Metrics.smallText, weight: .bold))
                .foregroundStyle(Color.white)
                .multilineTextAlignment(.center)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        } else if stack.kind == .checkmark {
            let columns = Array(repeating: GridItem(.flexible(), spacing: 6), count: size == .small ? 2 : 4)
            LazyVGrid(columns: columns, spacing: 6) {
                ForEach(Array(shown.enumerated()), id: \.offset) { _, item in
                    Link(destination: DeepLink.forWidget(item).url) {
                        HabitWidgetView(item, size: size, compact: true)
                            .background(RoundedRectangle(cornerRadius: 10).fill(HabitWidgetView.background(item)))
                    }
                }
            }
            .padding(6)
        } else {
            VStack(spacing: 6) {
                ForEach(Array(shown.enumerated()), id: \.offset) { _, item in
                    Link(destination: DeepLink.forWidget(item).url) {
                        HabitWidgetView(item, size: size, compact: shown.count > 1)
                    }
                }
                if stack.items.count > shown.count {
                    Text("+\(stack.items.count - shown.count)")
                        .font(.system(size: Metrics.tinyText))
                        .foregroundStyle(theme.contrast60.color)
                }
            }
        }
    }
}
#endif
