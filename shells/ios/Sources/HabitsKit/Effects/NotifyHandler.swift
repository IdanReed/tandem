import Foundation

/// When a local notification fires, as `UNCalendarNotificationTrigger`
/// (or now) would take it. Components are local wall-clock values.
public enum NotificationTrigger: Hashable {
    case daily(hour: Int, minute: Int)
    /// `weekday`: 1 Sunday … 7 Saturday (`Calendar` numbering).
    case weekly(weekday: Int, hour: Int, minute: Int)
    case once(year: Int, month: Int, day: Int, hour: Int, minute: Int)
    case immediately

    public var repeats: Bool {
        switch self {
        case .daily, .weekly: return true
        case .once, .immediately: return false
        }
    }

    /// The `DateComponents` for `UNCalendarNotificationTrigger(dateMatching:)`.
    public var dateComponents: DateComponents? {
        switch self {
        case .daily(let hour, let minute):
            return DateComponents(hour: hour, minute: minute)
        case .weekly(let weekday, let hour, let minute):
            return DateComponents(hour: hour, minute: minute, weekday: weekday)
        case .once(let year, let month, let day, let hour, let minute):
            return DateComponents(year: year, month: month, day: day, hour: hour, minute: minute)
        case .immediately:
            return nil
        }
    }
}

/// A notification request, platform-neutral (`UNNotificationRequest` in the
/// app). `userInfo` carries what a response needs to become an event.
public struct LocalNotification: Hashable {
    public var identifier: String
    public var title: String
    public var body: String
    /// `NotificationCategory`'s name: "YesNo" or "Numerical".
    public var categoryIdentifier: String
    /// Groups a habit's notifications.
    public var threadIdentifier: String
    public var userInfo: [String: String]
    public var trigger: NotificationTrigger
}

/// An action button of a notification category.
public struct NotificationActionSpec: Hashable {
    /// `NotificationActionKind`'s name: "Yes", "No", "Enter" or "Snooze".
    public var identifier: String
    public var title: String
    /// Enter: a text field on the notification (`UNTextInputNotificationAction`).
    public var textInput: Bool
    /// Snooze opens the app (its picker is an in-app dialog).
    public var foreground: Bool
}

public struct NotificationCategorySpec: Hashable {
    public var identifier: String
    public var actions: [NotificationActionSpec]
}

/// `UNUserNotificationCenter`, narrowed to what the shell does with it.
public protocol NotificationCenterClient: AnyObject {
    /// Replace every pending request with these (all of them are ours).
    func replacePending(with notifications: [LocalNotification])
    /// Post now (`Show`).
    func post(_ notification: LocalNotification)
    /// Remove the habit's delivered notifications (`Cancel`).
    func removeDelivered(habit: String)
    /// Register the action categories (idempotent).
    func setCategories(_ categories: [NotificationCategorySpec])
}

/// `Notify`: applies the core's iOS plan (B4's `views::reminders`, at most
/// 64 requests) and posts or removes notifications. The schedule's
/// decisions (completed today, archived, weekday off, snoozes, the 64-slot
/// priority) are the core's; this only maps them onto the platform.
public final class NotifyHandler {
    /// iOS keeps at most this many pending requests per app (B4's
    /// `IOS_PENDING_LIMIT`; the core never plans more).
    public static let pendingLimit = 64

    public static let userInfoHabit = "habit"
    public static let userInfoDay = "day"
    /// "1" when the trigger repeats: the response's day is the delivery's.
    public static let userInfoRepeats = "repeats"

    private let center: NotificationCenterClient
    private var registered: [NotificationCategorySpec] = []

    public init(center: NotificationCenterClient) {
        self.center = center
    }

    public func handle(_ operation: NotifyOperation) {
        switch operation {
        case .schedule(let schedule):
            let plan = Self.plan(schedule)
            registerCategories(from: schedule.ios.requests.map(\.notification))
            center.replacePending(with: plan)
        case .show(let notification):
            registerCategories(from: [notification])
            center.post(Self.notification(notification, identifier: Self.shownIdentifier(notification.uuid),
                                          trigger: .immediately))
        case .cancel(let habit):
            center.removeDelivered(habit: habit)
        }
    }

    /// The identifier of a habit's shown-now notification.
    public static func shownIdentifier(_ habit: String) -> String {
        "\(habit).show"
    }

    /// The pending requests for a schedule: its iOS plan, in order, capped at
    /// the platform limit (the core already respects it; `overflow` is what
    /// didn't fit and is left out).
    public static func plan(_ schedule: ReminderSchedule) -> [LocalNotification] {
        schedule.ios.requests.prefix(pendingLimit).map { request in
            notification(request.notification, identifier: request.identifier, trigger: trigger(request.trigger))
        }
    }

    public static func trigger(_ trigger: IosTrigger) -> NotificationTrigger {
        switch trigger {
        case .daily(let hour, let minute):
            return .daily(hour: Int(hour), minute: Int(minute))
        case .weekly(let weekday, let hour, let minute):
            return .weekly(weekday: Int(weekday), hour: Int(hour), minute: Int(minute))
        case .once(let year, let month, let day, let hour, let minute):
            return .once(year: Int(year), month: Int(month), day: Int(day), hour: Int(hour), minute: Int(minute))
        }
    }

    public static func notification(
        _ n: ReminderNotification, identifier: String, trigger: NotificationTrigger
    ) -> LocalNotification {
        LocalNotification(
            identifier: identifier,
            title: n.title,
            body: n.text,
            categoryIdentifier: categoryIdentifier(n.category),
            threadIdentifier: n.uuid,
            userInfo: [
                userInfoHabit: n.uuid,
                userInfoDay: String(n.day),
                userInfoRepeats: trigger.repeats ? "1" : "0",
            ],
            trigger: trigger)
    }

    public static func categoryIdentifier(_ category: NotificationCategory) -> String {
        switch category {
        case .yesNo: return "YesNo"
        case .numerical: return "Numerical"
        }
    }

    public static func actionIdentifier(_ kind: NotificationActionKind) -> String {
        switch kind {
        case .yes: return "Yes"
        case .no: return "No"
        case .enter: return "Enter"
        case .snooze: return "Snooze"
        }
    }

    /// Categories with the core's action labels (every notification of a
    /// category carries the same actions).
    public static func categories(from notifications: [ReminderNotification]) -> [NotificationCategorySpec] {
        var seen: [String: NotificationCategorySpec] = [:]
        for n in notifications {
            let id = categoryIdentifier(n.category)
            guard seen[id] == nil else { continue }
            seen[id] = NotificationCategorySpec(
                identifier: id,
                actions: n.actions.map { action in
                    NotificationActionSpec(
                        identifier: actionIdentifier(action.kind),
                        title: action.label,
                        textInput: action.kind == .enter,
                        foreground: action.kind == .snooze)
                })
        }
        return seen.values.sorted { $0.identifier < $1.identifier }
    }

    private func registerCategories(from notifications: [ReminderNotification]) {
        var merged = Dictionary(uniqueKeysWithValues: registered.map { ($0.identifier, $0) })
        for category in Self.categories(from: notifications) { merged[category.identifier] = category }
        let next = merged.values.sorted { $0.identifier < $1.identifier }
        guard next != registered else { return }
        registered = next
        center.setCategories(next)
    }
}

/// A user's response to a notification, as the core's events.
public struct NotificationResponse: Equatable {
    public var events: [Event]
    /// Text typed into the Enter action's field: once `Enter` opened the
    /// number popup, the shell submits it as the popup's value.
    public var enteredText: String?
    /// The app must come to the foreground (Snooze opens a picker, a tap
    /// opens the habit).
    public var needsForeground: Bool

    public init(events: [Event], enteredText: String?, needsForeground: Bool) {
        self.events = events
        self.enteredText = enteredText
        self.needsForeground = needsForeground
    }

    public static let defaultAction = "com.apple.UNNotificationDefaultActionIdentifier"
    public static let dismissAction = "com.apple.UNNotificationDismissActionIdentifier"

    /// `actionIdentifier` as `UNNotificationResponse` gives it; `deliveredAt`
    /// is the notification's `date` (repeating reminders are for the day they
    /// arrive, B4).
    public static func from(
        actionIdentifier: String, userInfo: [AnyHashable: Any], text: String?, deliveredAt: Date,
        calendar: Calendar = .current
    ) -> NotificationResponse? {
        guard let habit = userInfo[NotifyHandler.userInfoHabit] as? String else { return nil }
        let repeats = (userInfo[NotifyHandler.userInfoRepeats] as? String) == "1"
        let storedDay = (userInfo[NotifyHandler.userInfoDay] as? String).flatMap { Int32($0) }
        let day = repeats || storedDay == nil ? LocalDay.of(deliveredAt, in: calendar) : storedDay!
        switch actionIdentifier {
        case "Yes":
            return NotificationResponse(events: [.notification(.yes(habit: habit, date: day))], enteredText: nil, needsForeground: false)
        case "No":
            return NotificationResponse(events: [.notification(.no(habit: habit, date: day))], enteredText: nil, needsForeground: false)
        case "Enter":
            let trimmed = text?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            return NotificationResponse(
                events: [.notification(.enter(habit: habit, date: day))],
                enteredText: trimmed.isEmpty ? nil : trimmed,
                needsForeground: trimmed.isEmpty)
        case "Snooze":
            return NotificationResponse(events: [.notification(.snooze(habit: habit))], enteredText: nil, needsForeground: true)
        case dismissAction:
            return NotificationResponse(events: [.notification(.dismissed(habit: habit))], enteredText: nil, needsForeground: false)
        default:
            return NotificationResponse(events: [.notification(.opened(habit: habit))], enteredText: nil, needsForeground: true)
        }
    }
}

extension Core {
    /// Sends a notification response's events; for Enter with typed text,
    /// answers the number popup Enter opened with that text and the day's
    /// notes, as typing it there would.
    public func handle(_ response: NotificationResponse) {
        for event in response.events { update(event) }
        if let text = response.enteredText,
            case .number(_, _, let notes, _, _, _, _)? = currentView().dialog
        {
            update(.dialog(.numberSaved(text: text, notes: notes)))
        }
    }
}
