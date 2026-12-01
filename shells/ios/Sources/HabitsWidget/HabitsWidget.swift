// Read-only widget for the S3 spike: shows what the app wrote into the App
// Group, which proves extension packaging and App Group sharing survive
// free-account signing. Empty on Linux (no WidgetKit).
#if canImport(WidgetKit) && canImport(SwiftUI)
import HabitsCore
import SwiftUI
import WidgetKit

@main
struct HabitsWidgetBundle: WidgetBundle {
    var body: some Widget {
        SpikeWidget()
    }
}

struct SpikeWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "SpikeWidget", provider: Provider()) { entry in
            Text(entry.text)
                .font(.headline)
                .multilineTextAlignment(.center)
                .containerBackground(.fill.tertiary, for: .widget)
        }
        .configurationDisplayName("Habits")
        .description("Shows the value the app shared through its App Group.")
        .supportedFamilies([.systemSmall])
    }

    struct Entry: TimelineEntry {
        var date = Date()
        var text: String
    }

    struct Provider: TimelineProvider {
        func placeholder(in context: Context) -> Entry {
            Entry(text: "Hello from Rust")
        }

        func getSnapshot(in context: Context, completion: @escaping (Entry) -> Void) {
            completion(current())
        }

        func getTimeline(in context: Context, completion: @escaping (Timeline<Entry>) -> Void) {
            completion(Timeline(entries: [current()], policy: .never))
        }

        private func current() -> Entry {
            let group = AppGroup.current
            let text = UserDefaults(suiteName: group)?.string(forKey: AppGroup.spikeGreetingKey)
            return Entry(text: text ?? "No App Group data (\(group))")
        }
    }
}
#endif
