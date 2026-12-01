#if os(iOS)
import HabitsCore
import HabitsKit
import HabitsUI
import SwiftUI

/// The habit screen (`ShowHabitViewModel`): upstream's cards in its order,
/// each drawn when present, under a toolbar in the habit's colour.
struct DetailScreen: View {
    @Environment(\.habitsTheme) private var theme
    let core: Core
    let detail: ShowHabitViewModel
    let editor: HistoryEditorViewModel?
    let dialog: DialogVm?
    let dialogActive: Bool

    private var color: Color { theme.paletteColor(detail.color) }

    private func send(_ event: DetailEvent) {
        core.update(.detail(event))
    }

    var body: some View {
        ScrollView {
            VStack(spacing: 1) {
                subtitle(detail.subtitle)
                if let notes = detail.notes {
                    Card(title: nil, color: color) { Text(notes.text).foregroundStyle(theme.contrast80.color) }
                }
                if let overview = detail.overview { overviewCard(overview) }
                if let target = detail.target {
                    Card(title: target.title, color: color) { TargetChartView(target.chart, color: detail.color) }
                }
                Card(title: nil, color: color) {
                    cardHeader(detail.score.title, bucket: detail.score.bucket) { send(.scoreSpinnerChanged(position: $0)) }
                    ScoreChartView(detail.score.chart, color: detail.color)
                }
                Card(title: nil, color: color) {
                    cardHeader(detail.bar.title, bucket: detail.bar.bucket) { send(.barSpinnerChanged(position: $0)) }
                    BarChartView(detail.bar.chart, color: detail.color)
                }
                Card(title: detail.history.title, color: color) {
                    HistoryChartView(detail.history.chart, color: detail.color)
                    Button(detail.history.editLabel) { send(.openHistoryEditor) }
                        .frame(maxWidth: .infinity)
                        .foregroundStyle(theme.contrast60.color)
                }
                Card(title: detail.streaks.title, color: color) { StreakChartView(detail.streaks.chart, color: detail.color) }
                Card(title: detail.frequency.title, color: color) {
                    FrequencyChartView(detail.frequency.chart, color: detail.color)
                }
            }
        }
        .background(theme.windowBackground.color)
        .navigationTitle(detail.title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbarBackground(color, for: .navigationBar)
        .toolbarBackground(.visible, for: .navigationBar)
        .toolbarColorScheme(.dark, for: .navigationBar)
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                ForEach(detail.menu.filter(\.showAsIcon), id: \.action) { item in
                    Button { send(.menu(action: item.action)) } label: { Image(systemName: icon(item.action)) }
                        .accessibilityLabel(item.label)
                }
                let overflow = detail.menu.filter { !$0.showAsIcon }
                if !overflow.isEmpty {
                    Menu {
                        ForEach(overflow, id: \.action) { item in
                            Button(role: item.action == .delete ? .destructive : nil) {
                                send(.menu(action: item.action))
                            } label: {
                                Label(item.label, systemImage: icon(item.action))
                            }
                        }
                    } label: {
                        Image(systemName: "ellipsis.circle")
                    }
                }
            }
        }
        .sheet(isPresented: editorShown) {
            if let editor {
                HistoryEditorSheet(core: core, editor: editor)
                    .modifier(DialogPresenter(core: core, dialog: dialog, active: dialogActive, theme: theme))
                    .environment(\.habitsTheme, theme)
                    .preferredColorScheme(theme.isDark ? .dark : .light)
            }
        }
    }

    private var editorShown: Binding<Bool> {
        Binding(
            get: { editor != nil },
            // Swiped away: back closes the history editor first.
            set: { shown in if !shown && editor != nil { core.update(.app(.back)) } })
    }

    private func icon(_ action: ShowMenuAction) -> String {
        switch action {
        case .export: return "square.and.arrow.up"
        case .archive: return "archivebox"
        case .unarchive: return "tray.and.arrow.up"
        case .delete: return "trash"
        case .edit: return "pencil"
        }
    }

    private func cardHeader(_ title: String, bucket: BucketSelector, select: @escaping (Int32) -> Void) -> some View {
        HStack {
            Text(title).font(.system(size: Metrics.regularText + 2)).foregroundStyle(color)
            Spacer()
            Menu {
                ForEach(Array(bucket.options.enumerated()), id: \.offset) { index, option in
                    Button(option) { select(Int32(index)) }
                }
            } label: {
                HStack(spacing: 4) {
                    Text(bucket.options.indices.contains(Int(bucket.selected)) ? bucket.options[Int(bucket.selected)] : "")
                    Image(systemName: "chevron.down").font(.caption)
                }
                .foregroundStyle(theme.contrast60.color)
            }
        }
    }

    private func subtitle(_ s: SubtitleCardViewModel) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            if let question = s.question {
                Text(question).font(.system(size: Metrics.regularText + 2)).foregroundStyle(color)
            }
            HStack(spacing: 16) {
                if let target = s.target {
                    Label { Text(target.label) } icon: { Image(systemName: target.glyph.symbolName) }
                }
                Label(s.frequencyLabel, systemImage: "calendar")
                Label(s.reminderLabel, systemImage: "bell")
            }
            if let category = s.category {
                Label(category, systemImage: "tag")
            }
        }
        .font(.system(size: Metrics.smallText))
        .foregroundStyle(theme.contrast60.color)
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(theme.windowBackground.color)
    }

    private func overviewCard(_ o: OverviewCardViewModel) -> some View {
        Card(title: o.title, color: color) {
            HStack(alignment: .center, spacing: 12) {
                Ring(fraction: Double(o.ringFraction), color: color, track: theme.contrast20.color, lineWidth: 6)
                    .frame(width: 48, height: 48)
                figure(o.scoreLabel, o.scoreCaption, color)
                figure(o.monthDiffLabel, o.monthCaption, o.monthDiffPositive ? color : theme.contrast60.color)
                figure(o.yearDiffLabel, o.yearCaption, o.yearDiffPositive ? color : theme.contrast60.color)
                figure(o.totalLabel, o.totalCaption, color)
            }
        }
    }

    private func figure(_ value: String, _ caption: String, _ valueColor: Color) -> some View {
        VStack(spacing: 2) {
            Text(value).font(.system(size: Metrics.regularText)).foregroundStyle(valueColor)
            Text(caption).font(.system(size: Metrics.smallerText)).foregroundStyle(theme.contrast60.color)
        }
        .frame(maxWidth: .infinity)
        .lineLimit(1)
        .minimumScaleFactor(0.7)
    }
}

/// The history editor (`HistoryEditorViewModel`): the calendar, where a tap
/// or long press is sent to the core, which toggles or opens a popup.
struct HistoryEditorSheet: View {
    @Environment(\.habitsTheme) private var theme
    let core: Core
    let editor: HistoryEditorViewModel

    var body: some View {
        NavigationStack {
            ScrollView {
                HistoryChartView(
                    editor.chart, color: editor.color, cellSize: 36,
                    onTap: { core.update(.detail(.historyTapped(date: $0.day))) },
                    onLongPress: { core.update(.detail(.historyLongPressed(date: $0.day))) })
                    .padding(16)
            }
            .background(theme.cardBackground.color)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button { core.update(.app(.back)) } label: { Image(systemName: "checkmark") }
                }
            }
        }
        .presentationDetents([.medium, .large])
    }
}
#endif
