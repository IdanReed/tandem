import Foundation

/// Asks WidgetKit to redraw (`WidgetCenter.shared.reloadAllTimelines()`).
public protocol WidgetReloader {
    func reloadAll()
}

/// Widget payloads in the App Group container, one file per placed widget:
/// `<container>/Widgets/<widget id>.bin`, the bincode of the core's
/// `WidgetViewModel`. The app writes, the widget extension reads.
public final class WidgetStore {
    public let directory: URL

    public init(directory: URL) {
        self.directory = directory
    }

    /// `<App Group container>/Widgets`.
    public convenience init(container: URL) {
        self.init(directory: container.appendingPathComponent("Widgets", isDirectory: true))
    }

    private func file(_ widgetId: Int32) -> URL {
        directory.appendingPathComponent("\(widgetId).bin")
    }

    /// Writes every configured widget and removes the files of widgets the
    /// core no longer lists.
    public func write(_ widgets: [WidgetData]) throws {
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        for widget in widgets {
            try Data(widget.view.bincode()).write(to: file(widget.widgetId), options: .atomic)
        }
        let keep = Set(widgets.map { "\($0.widgetId).bin" })
        for name in (try? FileManager.default.contentsOfDirectory(atPath: directory.path)) ?? []
        where name.hasSuffix(".bin") && !keep.contains(name) {
            try? FileManager.default.removeItem(at: directory.appendingPathComponent(name))
        }
    }

    /// The widget's last view, or nil when it isn't configured yet.
    public func read(widgetId: Int32) -> WidgetViewModel? {
        guard let data = try? Data(contentsOf: file(widgetId)) else { return nil }
        return try? WidgetViewModel.fromBincode([UInt8](data))
    }

    public func configuredIds() -> [Int32] {
        ((try? FileManager.default.contentsOfDirectory(atPath: directory.path)) ?? [])
            .compactMap { $0.hasSuffix(".bin") ? Int32($0.dropLast(4)) : nil }
            .sorted()
    }
}

/// `Widgets`: store the payloads, then reload the timelines.
public struct WidgetsHandler {
    public let store: WidgetStore?
    public let reloader: WidgetReloader

    /// `store` is nil when the App Group is unavailable (free signing that
    /// dropped it): widgets then show their "open the app" placeholder.
    public init(store: WidgetStore?, reloader: WidgetReloader) {
        self.store = store
        self.reloader = reloader
    }

    public func handle(_ operation: WidgetsOperation) {
        switch operation {
        case .update(let widgets):
            guard let store else { return }
            do {
                try store.write(widgets)
            } catch {
                return
            }
            reloader.reloadAll()
        }
    }
}

/// The iOS home-screen widgets. Without App Intents (xtool can't build
/// them), a WidgetKit widget can't be configured per instance, so the
/// extension offers fixed *slots*: `slotsPerKind` widgets of each of the six
/// kinds, each with its own widget id in the core's widget configuration.
/// A slot configured with one habit is a single widget, with several a
/// stack (`WidgetViewModel.stack`). Tapping an unconfigured slot opens the
/// app's habit picker for it (`WidgetEvent.configure`), as placing a widget
/// does on Android.
public struct WidgetSlot: Hashable {
    public static let slotsPerKind = 3

    public let kind: WidgetKind
    /// 1 … `slotsPerKind`.
    public let number: Int

    public init(kind: WidgetKind, number: Int) {
        self.kind = kind
        self.number = number
    }

    public static let kinds: [WidgetKind] = [.checkmark, .history, .score, .streaks, .frequency, .target]

    public static let all: [WidgetSlot] = kinds.flatMap { kind in
        (1...slotsPerKind).map { WidgetSlot(kind: kind, number: $0) }
    }

    /// The core's widget id: 1000 + 10 × kind + number.
    public var widgetId: Int32 {
        Int32(1000 + 10 * (Self.kinds.firstIndex(of: kind) ?? 0) + number)
    }

    public static func slot(widgetId: Int32) -> WidgetSlot? {
        all.first { $0.widgetId == widgetId }
    }

    public static func name(_ kind: WidgetKind) -> String {
        switch kind {
        case .checkmark: return "checkmark"
        case .frequency: return "frequency"
        case .score: return "score"
        case .history: return "history"
        case .streaks: return "streaks"
        case .target: return "target"
        }
    }

    public static func kind(named name: String) -> WidgetKind? {
        kinds.first { Self.name($0) == name }
    }

    /// The WidgetKit `kind` string.
    public var widgetKitKind: String {
        "com.idanreed.tandem.widget.\(Self.name(kind)).\(number)"
    }

    public static func slot(widgetKitKind: String) -> WidgetSlot? {
        all.first { $0.widgetKitKind == widgetKitKind }
    }

    /// Shown in the widget gallery and the app's widget list.
    public var title: String {
        let base: String
        switch kind {
        case .checkmark: base = "Checkmark"
        case .frequency: base = "Frequency"
        case .score: base = "Habit strength"
        case .history: base = "History"
        case .streaks: base = "Streaks"
        case .target: base = "Target"
        }
        return number == 1 ? base : "\(base) \(number)"
    }
}

/// The app's URL scheme (also the OIDC redirect's, which never reaches
/// these: `ASWebAuthenticationSession` takes it).
public enum DeepLink: Hashable {
    /// The habit screen (`WidgetEvent.openHabit`; a widget or notification tap).
    case openHabit(habit: String)
    /// The value popup for a day (`WidgetTap.editToday`).
    case editDay(habit: String, day: Int32)
    /// The habit picker of a widget slot (`WidgetEvent.configure`).
    case configureWidget(widgetId: Int32, kind: WidgetKind)

    public static let scheme = "com.idanreed.tandem"

    public var url: URL {
        switch self {
        case .openHabit(let habit):
            return URL(string: "\(Self.scheme)://habit/\(FormEncoding.escape(habit))")!
        case .editDay(let habit, let day):
            return URL(string: "\(Self.scheme)://habit/\(FormEncoding.escape(habit))/day/\(day)")!
        case .configureWidget(let widgetId, let kind):
            return URL(string: "\(Self.scheme)://widget/\(widgetId)/configure?kind=\(WidgetSlot.name(kind))")!
        }
    }

    public init?(url: URL) {
        guard url.scheme == Self.scheme, let host = url.host else { return nil }
        let path = url.path.split(separator: "/").map { $0.removingPercentEncoding ?? String($0) }
        switch (host, path.count) {
        case ("habit", 1):
            self = .openHabit(habit: path[0])
        case ("habit", 3) where path[1] == "day":
            guard let day = Int32(path[2]) else { return nil }
            self = .editDay(habit: path[0], day: day)
        case ("widget", 2) where path[1] == "configure":
            guard let id = Int32(path[0]), let name = FormEncoding.query(of: url)["kind"],
                let kind = WidgetSlot.kind(named: name)
            else { return nil }
            self = .configureWidget(widgetId: id, kind: kind)
        default:
            return nil
        }
    }

    public var event: Event {
        switch self {
        case .openHabit(let habit):
            return .widget(.openHabit(habit: habit))
        case .editDay(let habit, let day):
            return .widget(.editToday(habit: habit, date: day))
        case .configureWidget(let widgetId, let kind):
            return .widget(.configure(widgetId: widgetId, kind: kind))
        }
    }

    /// Where tapping a read-only widget goes: the habit, or for `editToday`
    /// (numerical checkmarks) the day's value popup. A toggle needs App
    /// Intents, so `toggleToday` opens the habit too.
    public static func forWidget(_ widget: HabitWidgetViewModel) -> DeepLink {
        switch widget.tap {
        case .editToday: return .editDay(habit: widget.uuid, day: widget.day)
        case .toggleToday, .openHabit: return .openHabit(habit: widget.uuid)
        }
    }
}
