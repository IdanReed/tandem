// The widget extension: read-only home-screen widgets. Interactive widgets
// need App Intents, which xtool can't build, so a tap opens the app (the
// habit, or the day's value popup for a numerical checkmark). WidgetKit
// widgets can't be configured per instance without intents either: each
// kind comes in `WidgetSlot.slotsPerKind` slots, configured in the app
// (tapping an empty slot opens its habit picker). The app writes each
// slot's view model to the App Group (HabitsKit `WidgetStore`); this never
// links the Rust core. Compiles only against the Darwin SDK (empty on Linux).
#if canImport(WidgetKit) && canImport(SwiftUI)
import HabitsKit
import HabitsUI
import SwiftUI
import WidgetKit

@main
struct HabitsWidgetBundle: WidgetBundle {
    // Nested bundles keep each builder under WidgetKit's per-block limit.
    var body: some Widget {
        CheckmarkWidgets().body
        HistoryWidgets().body
        ScoreWidgets().body
        StreakWidgets().body
        FrequencyWidgets().body
        TargetWidgets().body
    }
}

struct CheckmarkWidgets: WidgetBundle {
    var body: some Widget {
        SlotWidget(slot: WidgetSlot(kind: .checkmark, number: 1))
        SlotWidget(slot: WidgetSlot(kind: .checkmark, number: 2))
        SlotWidget(slot: WidgetSlot(kind: .checkmark, number: 3))
    }
}

struct HistoryWidgets: WidgetBundle {
    var body: some Widget {
        SlotWidget(slot: WidgetSlot(kind: .history, number: 1))
        SlotWidget(slot: WidgetSlot(kind: .history, number: 2))
        SlotWidget(slot: WidgetSlot(kind: .history, number: 3))
    }
}

struct ScoreWidgets: WidgetBundle {
    var body: some Widget {
        SlotWidget(slot: WidgetSlot(kind: .score, number: 1))
        SlotWidget(slot: WidgetSlot(kind: .score, number: 2))
        SlotWidget(slot: WidgetSlot(kind: .score, number: 3))
    }
}

struct StreakWidgets: WidgetBundle {
    var body: some Widget {
        SlotWidget(slot: WidgetSlot(kind: .streaks, number: 1))
        SlotWidget(slot: WidgetSlot(kind: .streaks, number: 2))
        SlotWidget(slot: WidgetSlot(kind: .streaks, number: 3))
    }
}

struct FrequencyWidgets: WidgetBundle {
    var body: some Widget {
        SlotWidget(slot: WidgetSlot(kind: .frequency, number: 1))
        SlotWidget(slot: WidgetSlot(kind: .frequency, number: 2))
        SlotWidget(slot: WidgetSlot(kind: .frequency, number: 3))
    }
}

struct TargetWidgets: WidgetBundle {
    var body: some Widget {
        SlotWidget(slot: WidgetSlot(kind: .target, number: 1))
        SlotWidget(slot: WidgetSlot(kind: .target, number: 2))
        SlotWidget(slot: WidgetSlot(kind: .target, number: 3))
    }
}

struct SlotWidget: Widget {
    let slot: WidgetSlot

    var body: some WidgetConfiguration {
        StaticConfiguration(kind: slot.widgetKitKind, provider: SlotProvider(slot: slot)) { entry in
            SlotWidgetView(entry: entry)
        }
        .configurationDisplayName(slot.title)
        .description("Choose its habit in the app; pick several for a stack.")
        .supportedFamilies(slot.kind == .checkmark ? [.systemSmall, .systemMedium] : [.systemSmall, .systemMedium, .systemLarge])
        .contentMarginsDisabled()
    }
}

struct SlotEntry: TimelineEntry {
    enum Content {
        case view(WidgetViewModel)
        case unconfigured
        case noAppGroup
    }

    var date = Date()
    let slot: WidgetSlot
    let content: Content
}

struct SlotProvider: TimelineProvider {
    let slot: WidgetSlot

    func placeholder(in context: Context) -> SlotEntry {
        SlotEntry(slot: slot, content: .unconfigured)
    }

    func getSnapshot(in context: Context, completion: @escaping (SlotEntry) -> Void) {
        completion(current())
    }

    /// The app reloads every timeline whenever the data changes, so one entry
    /// and no schedule.
    func getTimeline(in context: Context, completion: @escaping (Timeline<SlotEntry>) -> Void) {
        completion(Timeline(entries: [current()], policy: .never))
    }

    private func current() -> SlotEntry {
        guard let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: AppGroup.current)
        else { return SlotEntry(slot: slot, content: .noAppGroup) }
        guard let view = WidgetStore(container: container).read(widgetId: slot.widgetId) else {
            return SlotEntry(slot: slot, content: .unconfigured)
        }
        return SlotEntry(slot: slot, content: .view(view))
    }
}

struct SlotWidgetView: View {
    @Environment(\.widgetFamily) private var family
    let entry: SlotEntry

    private var size: WidgetSize {
        switch family {
        case .systemSmall: return .small
        case .systemLarge, .systemExtraLarge: return .large
        default: return .medium
        }
    }

    var body: some View {
        switch entry.content {
        case .view(.single(let widget)):
            HabitWidgetView(widget, size: size)
                .widgetURL(DeepLink.forWidget(widget).url)
                .containerBackground(for: .widget) { HabitWidgetView.background(widget) }
        case .view(.stack(let stack)):
            // Medium and large widgets link each habit; a small one has a
            // single tap target: the first habit.
            StackWidgetView(stack, size: size)
                .widgetURL(
                    stack.items.first.map { DeepLink.forWidget($0).url }
                        ?? DeepLink.configureWidget(widgetId: entry.slot.widgetId, kind: entry.slot.kind).url)
                .containerBackground(for: .widget) { cardBackground(stack.items.first?.backgroundAlpha ?? 255) }
        case .view(.error(let label)):
            message(label)
                .widgetURL(DeepLink.configureWidget(widgetId: entry.slot.widgetId, kind: entry.slot.kind).url)
                .containerBackground(for: .widget) { cardBackground(255) }
        case .unconfigured:
            message("\(entry.slot.title)\nTap to choose a habit")
                .widgetURL(DeepLink.configureWidget(widgetId: entry.slot.widgetId, kind: entry.slot.kind).url)
                .containerBackground(for: .widget) { cardBackground(255) }
        case .noAppGroup:
            message("Open Habits to set up widgets")
                .containerBackground(for: .widget) { cardBackground(255) }
        }
    }

    private func cardBackground(_ alpha: Int32) -> Color {
        ThemeColors.widget.cardBackground.withAlpha(Int(alpha)).color
    }

    private func message(_ text: String) -> some View {
        Text(text)
            .font(.system(size: Metrics.smallText, weight: .semibold))
            .foregroundStyle(Color.white)
            .multilineTextAlignment(.center)
            .padding(8)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}
#endif
