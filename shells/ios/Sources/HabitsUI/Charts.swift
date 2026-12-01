// The detail cards' and widgets' charts, drawn from the core's chart view
// models (docs/core-views.md "Charts"): columns oldest first, the newest on
// the right and scrolled into view; sizes are fractions; colours are the
// theme's. No values are computed here.
#if canImport(SwiftUI)
import HabitsKit
import SwiftUI

/// Scrolls horizontally, starting at the newest (rightmost) column, as
/// upstream's charts do. Widgets can't scroll: there the newest columns
/// that fit are shown, clipped on the left.
struct NewestFirstScroll<Content: View>: View {
    let scrolls: Bool
    let content: Content

    init(scrolls: Bool = true, @ViewBuilder content: () -> Content) {
        self.scrolls = scrolls
        self.content = content()
    }

    var body: some View {
        if scrolls {
            ScrollView(.horizontal, showsIndicators: false) { content }
                .defaultScrollAnchor(.trailing)
        } else {
            content.frame(maxWidth: .infinity, alignment: .trailing).clipped()
        }
    }
}

// MARK: history (calendar grid)

public struct HistoryChartView: View {
    @Environment(\.habitsTheme) private var theme
    let chart: HistoryChartViewModel
    let color: Int32
    let cellSize: CGFloat
    let scrolls: Bool
    let onTap: ((HistoryCell) -> Void)?
    let onLongPress: ((HistoryCell) -> Void)?

    public init(
        _ chart: HistoryChartViewModel, color: Int32, cellSize: CGFloat = 24, scrolls: Bool = true,
        onTap: ((HistoryCell) -> Void)? = nil, onLongPress: ((HistoryCell) -> Void)? = nil
    ) {
        self.chart = chart
        self.color = color
        self.cellSize = cellSize
        self.scrolls = scrolls
        self.onTap = onTap
        self.onLongPress = onLongPress
    }

    private var spacing: CGFloat { max(1, cellSize * 0.1) }

    public var body: some View {
        HStack(alignment: .top, spacing: spacing * 2) {
            NewestFirstScroll(scrolls: scrolls) { grid }
            weekdayLabels
        }
    }

    private var grid: some View {
        HStack(alignment: .top, spacing: spacing) {
            ForEach(Array(chart.columns.enumerated()), id: \.offset) { _, column in
                VStack(spacing: spacing) {
                    Text(column.header)
                        .font(.system(size: cellSize * 0.45))
                        .foregroundStyle(theme.contrast60.color)
                        .fixedSize()
                        .frame(width: cellSize, height: cellSize * 0.7, alignment: .leading)
                    ForEach(Array(column.cells.enumerated()), id: \.offset) { _, cell in
                        cellView(cell)
                    }
                    // Short columns (the current week) keep the rows aligned.
                    ForEach(column.cells.count..<max(7, column.cells.count), id: \.self) { _ in
                        Color.clear.frame(width: cellSize, height: cellSize)
                    }
                }
            }
        }
        .padding(.trailing, 1)
    }

    private var weekdayLabels: some View {
        let labels = cellSize < 18 ? chart.narrowWeekdayLabels : chart.weekdayLabels
        return VStack(alignment: .leading, spacing: spacing) {
            Color.clear.frame(height: cellSize * 0.7)
            ForEach(Array(labels.enumerated()), id: \.offset) { _, label in
                Text(label)
                    .font(.system(size: cellSize * 0.45))
                    .foregroundStyle(theme.contrast60.color)
                    .frame(height: cellSize)
            }
        }
        .fixedSize()
    }

    @ViewBuilder
    private func cellView(_ cell: HistoryCell) -> some View {
        let habit = theme.palette(color)
        let square = theme.square(cell.square, habit: habit)
        let view = ZStack {
            RoundedRectangle(cornerRadius: cellSize * 0.12).fill(square.color)
            if cell.square == .hatched {
                Hatch().stroke(theme.cardBackground.color, lineWidth: max(1, cellSize * 0.06))
                    .clipShape(RoundedRectangle(cornerRadius: cellSize * 0.12))
            }
            Text(cell.dayLabel)
                .font(.system(size: cellSize * 0.42, weight: cell.isToday ? .bold : .regular))
                .foregroundStyle(theme.dayLabel(on: square).color)
            if let dot = cell.notesDot {
                Circle()
                    .fill(dot == .habitColor ? habit.color : theme.contrast20.color)
                    .frame(width: cellSize * 0.2, height: cellSize * 0.2)
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
                    .padding(cellSize * 0.08)
            }
        }
        .frame(width: cellSize, height: cellSize)
        if onTap != nil || onLongPress != nil, cell.edit != nil {
            view
                .contentShape(Rectangle())
                .onTapGesture { onTap?(cell) }
                .onLongPressGesture(minimumDuration: 0.4) { onLongPress?(cell) }
        } else {
            view
        }
    }
}

/// Five short diagonal strokes in the top-left and bottom-right corners
/// (a skipped day).
struct Hatch: Shape {
    func path(in rect: CGRect) -> Path {
        var path = Path()
        let step = rect.width / 10
        for i in 1...5 {
            let d = CGFloat(i) * step
            path.move(to: CGPoint(x: rect.minX, y: rect.minY + d))
            path.addLine(to: CGPoint(x: rect.minX + d, y: rect.minY))
            path.move(to: CGPoint(x: rect.maxX - d, y: rect.maxY))
            path.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY - d))
        }
        return path
    }
}

// MARK: score (line)

public struct ScoreChartView: View {
    @Environment(\.habitsTheme) private var theme
    let chart: ScoreChartViewModel
    let color: Int32
    let height: CGFloat
    let columnWidth: CGFloat
    let scrolls: Bool

    public init(
        _ chart: ScoreChartViewModel, color: Int32, height: CGFloat = 200, columnWidth: CGFloat = 36,
        scrolls: Bool = true
    ) {
        self.chart = chart
        self.color = color
        self.height = height
        self.columnWidth = columnWidth
        self.scrolls = scrolls
    }

    public var body: some View {
        NewestFirstScroll(scrolls: scrolls) {
            Canvas { context, size in
                let footer: CGFloat = 32
                let plot = CGRect(x: 0, y: 8, width: size.width, height: size.height - footer - 8)
                let grid = theme.contrast20.color
                let label = theme.contrast60.color
                let rows = max(1, chart.gridLabels.count)
                for (i, text) in chart.gridLabels.enumerated() {
                    let y = plot.minY + plot.height * CGFloat(i) / CGFloat(rows)
                    context.stroke(Path { $0.move(to: CGPoint(x: 0, y: y)); $0.addLine(to: CGPoint(x: size.width, y: y)) },
                                   with: .color(grid), lineWidth: 1)
                    context.draw(Text(text).font(.system(size: 11)).foregroundColor(label),
                                 at: CGPoint(x: 4, y: y + 3), anchor: .topLeading)
                }
                context.stroke(Path { $0.move(to: CGPoint(x: 0, y: plot.maxY)); $0.addLine(to: CGPoint(x: size.width, y: plot.maxY)) },
                               with: .color(grid), lineWidth: 1)
                let habit = theme.paletteColor(color)
                let points = chart.points.enumerated().map { i, p in
                    CGPoint(x: (CGFloat(i) + 0.5) * columnWidth, y: plot.minY + (1 - CGFloat(p.value)) * plot.height)
                }
                if points.count > 1 {
                    var line = Path()
                    line.addLines(points)
                    context.stroke(line, with: .color(habit), lineWidth: 2)
                }
                for (point, p) in zip(points, chart.points) {
                    context.fill(Path(ellipseIn: CGRect(x: point.x - 3.5, y: point.y - 3.5, width: 7, height: 7)), with: .color(habit))
                    context.draw(Text(p.label).font(.system(size: 11)).foregroundColor(label),
                                 at: CGPoint(x: point.x, y: plot.maxY + 4), anchor: .top)
                    if !p.yearLabel.isEmpty {
                        context.draw(Text(p.yearLabel).font(.system(size: 11)).foregroundColor(label),
                                     at: CGPoint(x: point.x, y: plot.maxY + 17), anchor: .top)
                    }
                }
            }
            .frame(width: max(CGFloat(chart.points.count) * columnWidth, 1), height: height)
        }
    }
}

// MARK: bars

public struct BarChartView: View {
    @Environment(\.habitsTheme) private var theme
    let chart: BarChartViewModel
    let color: Int32
    let height: CGFloat
    let columnWidth: CGFloat

    let scrolls: Bool

    public init(
        _ chart: BarChartViewModel, color: Int32, height: CGFloat = 200, columnWidth: CGFloat = 34,
        scrolls: Bool = true
    ) {
        self.chart = chart
        self.color = color
        self.height = height
        self.columnWidth = columnWidth
        self.scrolls = scrolls
    }

    public var body: some View {
        NewestFirstScroll(scrolls: scrolls) {
            Canvas { context, size in
                let footer: CGFloat = 32
                let header: CGFloat = 16
                let plot = CGRect(x: 0, y: header, width: size.width, height: size.height - footer - header)
                let grid = theme.contrast20.color
                let label = theme.contrast60.color
                let lines = max(1, Int(chart.gridLines))
                for i in 0...lines {
                    let y = plot.minY + plot.height * CGFloat(i) / CGFloat(lines)
                    context.stroke(Path { $0.move(to: CGPoint(x: 0, y: y)); $0.addLine(to: CGPoint(x: size.width, y: y)) },
                                   with: .color(grid), lineWidth: 1)
                }
                let habit = theme.paletteColor(color)
                for (i, bar) in chart.bars.enumerated() {
                    let center = (CGFloat(i) + 0.5) * columnWidth
                    let barHeight = CGFloat(max(0, min(1, bar.height))) * plot.height
                    if barHeight > 0 {
                        let rect = CGRect(x: center - columnWidth * 0.25, y: plot.maxY - barHeight,
                                          width: columnWidth * 0.5, height: barHeight)
                        context.fill(Path(roundedRect: rect, cornerRadius: 1.5), with: .color(habit))
                        context.draw(Text(bar.valueLabel).font(.system(size: 10)).foregroundColor(habit),
                                     at: CGPoint(x: center, y: rect.minY - 2), anchor: .bottom)
                    }
                    context.draw(Text(bar.label).font(.system(size: 11)).foregroundColor(label),
                                 at: CGPoint(x: center, y: plot.maxY + 4), anchor: .top)
                    if !bar.yearLabel.isEmpty {
                        context.draw(Text(bar.yearLabel).font(.system(size: 11)).foregroundColor(label),
                                     at: CGPoint(x: center, y: plot.maxY + 17), anchor: .top)
                    }
                }
            }
            .frame(width: max(CGFloat(chart.bars.count) * columnWidth, 1), height: height)
        }
    }
}

// MARK: streaks

public struct StreakChartView: View {
    @Environment(\.habitsTheme) private var theme
    let chart: StreakChartViewModel
    let color: Int32
    /// Rows that fit (widgets); nil shows all.
    let maxRows: Int?
    let rowHeight: CGFloat

    public init(_ chart: StreakChartViewModel, color: Int32, maxRows: Int? = nil, rowHeight: CGFloat = 26) {
        self.chart = chart
        self.color = color
        self.maxRows = maxRows
        self.rowHeight = rowHeight
    }

    /// With room for k rows, the rows with `length_rank < k`, in order.
    private var rows: [StreakRow] {
        guard let k = maxRows, k < chart.rows.count else { return chart.rows }
        return chart.rows.filter { $0.lengthRank < k }
    }

    public var body: some View {
        GeometryReader { geo in
            let labelWidth: CGFloat = 96
            let showLabels = geo.size.width - 2 * labelWidth >= geo.size.width / 4
            let barArea = showLabels ? geo.size.width - 2 * labelWidth - 8 : geo.size.width
            let habit = theme.palette(color)
            VStack(spacing: 2) {
                ForEach(Array(rows.enumerated()), id: \.offset) { _, row in
                    HStack(spacing: 4) {
                        if showLabels {
                            Text(row.startLabel).frame(width: labelWidth, alignment: .trailing)
                        }
                        ZStack {
                            Rectangle()
                                .fill(theme.streak(row.shade, habit: habit).color)
                                .frame(width: max(CGFloat(row.fraction) * barArea, CGFloat(row.lengthLabel.count) * 8 + 16))
                            Text(row.lengthLabel)
                                .foregroundStyle((row.lightText ? theme.contrast0 : theme.contrast60).color)
                        }
                        .frame(width: barArea)
                        if showLabels {
                            Text(row.endLabel).frame(width: labelWidth, alignment: .leading)
                        }
                    }
                    .font(.system(size: Metrics.smallerText))
                    .foregroundStyle(theme.contrast60.color)
                    .lineLimit(1)
                    .frame(height: rowHeight)
                }
            }
        }
        .frame(height: CGFloat(rows.count) * (rowHeight + 2))
    }
}

// MARK: frequency (weekday punchcard)

public struct FrequencyChartView: View {
    @Environment(\.habitsTheme) private var theme
    let chart: FrequencyChartViewModel
    let color: Int32
    let cellSize: CGFloat
    let scrolls: Bool

    public init(_ chart: FrequencyChartViewModel, color: Int32, cellSize: CGFloat = 24, scrolls: Bool = true) {
        self.chart = chart
        self.color = color
        self.cellSize = cellSize
        self.scrolls = scrolls
    }

    public var body: some View {
        HStack(alignment: .top, spacing: 4) {
            NewestFirstScroll(scrolls: scrolls) {
                Canvas { context, size in
                    let habit = theme.palette(color)
                    let label = theme.contrast60.color
                    for (c, column) in chart.columns.enumerated() {
                        let x = (CGFloat(c) + 0.5) * cellSize
                        for (r, cell) in column.cells.enumerated() where cell.scale > 0 {
                            let radius = CGFloat(cell.scale) * cellSize * 0.4
                            let y = (CGFloat(r) + 0.5) * cellSize
                            context.fill(
                                Path(ellipseIn: CGRect(x: x - radius, y: y - radius, width: radius * 2, height: radius * 2)),
                                with: .color(theme.frequency(cell.shade, habit: habit).color))
                        }
                        let base = CGFloat(7) * cellSize + 4
                        context.draw(Text(column.monthLabel).font(.system(size: 11)).foregroundColor(label),
                                     at: CGPoint(x: x, y: base), anchor: .top)
                        if !column.yearLabel.isEmpty {
                            context.draw(Text(column.yearLabel).font(.system(size: 11)).foregroundColor(label),
                                         at: CGPoint(x: x, y: base + 14), anchor: .top)
                        }
                    }
                }
                .frame(width: max(CGFloat(chart.columns.count) * cellSize, 1), height: 7 * cellSize + 34)
            }
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(chart.weekdayLabels.enumerated()), id: \.offset) { _, label in
                    Text(label).font(.system(size: 11)).foregroundStyle(theme.contrast60.color).frame(height: cellSize)
                }
            }
            .fixedSize()
        }
    }
}

// MARK: target

public struct TargetChartView: View {
    @Environment(\.habitsTheme) private var theme
    let chart: TargetChartViewModel
    let color: Int32

    public init(_ chart: TargetChartViewModel, color: Int32) {
        self.chart = chart
        self.color = color
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            ForEach(Array(chart.rows.enumerated()), id: \.offset) { _, row in
                VStack(alignment: .leading, spacing: 4) {
                    Text(row.label).font(.system(size: Metrics.smallerText)).foregroundStyle(theme.contrast60.color)
                    GeometryReader { geo in
                        let corner: CGFloat = 4
                        let fill = row.fraction > 0 ? max(CGFloat(row.fraction) * geo.size.width, 2 * corner) : 0
                        ZStack(alignment: .leading) {
                            RoundedRectangle(cornerRadius: corner).fill(theme.contrast20.color)
                            RoundedRectangle(cornerRadius: corner).fill(theme.paletteColor(color)).frame(width: fill)
                            if fits(row.completedLabel, fill) {
                                Text(row.completedLabel).foregroundStyle(theme.contrast0.color)
                                    .frame(width: fill)
                            }
                            if fits(row.remainingLabel, geo.size.width - fill) {
                                Text(row.remainingLabel).foregroundStyle(theme.contrast60.color)
                                    .frame(width: geo.size.width - fill).offset(x: fill)
                            }
                        }
                        .font(.system(size: Metrics.smallerText))
                        .lineLimit(1)
                    }
                    .frame(height: 22)
                }
            }
        }
    }

    /// Each label shows only where it fits (an estimate of its width).
    private func fits(_ label: String, _ width: CGFloat) -> Bool {
        !label.isEmpty && CGFloat(label.count) * 7 + 8 <= width
    }
}
#endif
