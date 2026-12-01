import Foundation
import HabitsKit
import HabitsTestSupport
import XCTest

/// Applying the core's iOS reminder plan (B4's `views::reminders`) and
/// turning responses into events.
final class NotifyHandlerTests: XCTestCase {
    private func schedule() throws -> ReminderSchedule {
        try Repo.transcoder().decode(ReminderSchedule.self, from: Repo.fixture("notification__schedule"))
    }

    func testThePlanReplacesEveryPendingRequest() throws {
        let schedule = try schedule()
        let center = FakeNotificationCenter()
        let handler = NotifyHandler(center: center)
        handler.handle(.schedule(schedule: schedule))

        XCTAssertEqual(center.pending.map(\.identifier), schedule.ios.requests.map(\.identifier))
        for (request, pending) in zip(schedule.ios.requests, center.pending) {
            XCTAssertEqual(pending.title, request.notification.title)
            XCTAssertEqual(pending.body, request.notification.text)
            XCTAssertEqual(pending.threadIdentifier, request.uuid)
            XCTAssertEqual(pending.userInfo[NotifyHandler.userInfoHabit], request.uuid)
            XCTAssertEqual(pending.userInfo[NotifyHandler.userInfoDay], String(request.notification.day))
            switch (request.trigger, pending.trigger) {
            case (.daily(let h, let m), .daily(let ph, let pm)):
                XCTAssertEqual([Int(h), Int(m)], [ph, pm])
                XCTAssertEqual(pending.trigger.dateComponents, DateComponents(hour: ph, minute: pm))
            case (.weekly(let d, let h, let m), .weekly(let pd, let ph, let pm)):
                XCTAssertEqual([Int(d), Int(h), Int(m)], [pd, ph, pm])
            case (.once(let y, let mo, let d, let h, let m), .once(let py, let pmo, let pd, let ph, let pm)):
                XCTAssertEqual([Int(y), Int(mo), Int(d), Int(h), Int(m)], [py, pmo, pd, ph, pm])
                XCTAssertFalse(pending.trigger.repeats)
            default:
                XCTFail("\(request.identifier): \(request.trigger) became \(pending.trigger)")
            }
        }
        // Every kind of trigger the fixture has made it.
        let kinds = Set(center.pending.map { "\($0.trigger)".prefix(4) })
        XCTAssertTrue(kinds.isSuperset(of: ["dail", "week", "once"]), "\(kinds)")

        // A replan replaces, never adds.
        handler.handle(.schedule(schedule: ReminderSchedule(fires: [], ios: IosReminderPlan(requests: [], overflow: []))))
        XCTAssertTrue(center.pending.isEmpty)
        XCTAssertEqual(center.replacements, 2)
    }

    func testCategoriesCarryTheCoreLabels() throws {
        let center = FakeNotificationCenter()
        let handler = NotifyHandler(center: center)
        handler.handle(.schedule(schedule: try schedule()))
        let numerical = try Repo.transcoder().decode(ReminderNotification.self, from: Repo.fixture("notification__numerical"))
        // Registering replaces the whole set (as UNUserNotificationCenter
        // does), so the handler keeps every category it has seen.
        handler.handle(.show(notification: numerical))
        let byId = Dictionary(uniqueKeysWithValues: center.categories.map { ($0.identifier, $0) })
        XCTAssertEqual(byId["YesNo"]?.actions.map(\.identifier), ["Yes", "No", "Snooze"])
        XCTAssertEqual(byId["Numerical"]?.actions.map(\.identifier), ["Enter", "Snooze"])
        XCTAssertEqual(byId["Numerical"]?.actions.first?.textInput, true)
        XCTAssertEqual(byId["YesNo"]?.actions.last?.foreground, true, "Snooze opens the in-app picker")
        XCTAssertEqual(byId["YesNo"]?.actions.map(\.title), yesNoLabels(try schedule()))
    }

    private func yesNoLabels(_ schedule: ReminderSchedule) -> [String] {
        schedule.ios.requests.first { $0.notification.category == .yesNo }!.notification.actions.map(\.label)
    }

    /// The core never plans more than 64; the shell caps anyway.
    func testAtMost64PendingRequests() throws {
        var schedule = try schedule()
        let template = schedule.ios.requests[0]
        schedule.ios.requests = (0..<80).map { i in
            var r = template
            r.identifier = "habit\(i).weekly"
            r.trigger = .weekly(weekday: Int32(i % 7 + 1), hour: 8, minute: Int32(i % 60))
            return r
        }
        let center = FakeNotificationCenter()
        NotifyHandler(center: center).handle(.schedule(schedule: schedule))
        XCTAssertEqual(center.pending.count, NotifyHandler.pendingLimit)
        XCTAssertEqual(center.pending.last?.identifier, "habit63.weekly", "the plan's priority order is kept")
    }

    func testShowAndCancel() throws {
        let center = FakeNotificationCenter()
        let handler = NotifyHandler(center: center)
        let yesNo = try Repo.transcoder().decode(ReminderNotification.self, from: Repo.fixture("notification__yes_no"))
        handler.handle(.show(notification: yesNo))
        handler.handle(.show(notification: yesNo))
        XCTAssertEqual(center.delivered.count, 1, "re-posting replaces")
        XCTAssertEqual(center.delivered[0].identifier, NotifyHandler.shownIdentifier(yesNo.uuid))
        XCTAssertEqual(center.delivered[0].trigger, .immediately)
        XCTAssertEqual(center.delivered[0].categoryIdentifier, "YesNo")
        handler.handle(.cancel(habit: "someone else"))
        XCTAssertEqual(center.delivered.count, 1)
        handler.handle(.cancel(habit: yesNo.uuid))
        XCTAssertTrue(center.delivered.isEmpty)
    }

    func testResponsesBecomeEvents() {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "America/New_York")!
        // 2015-01-26 07:30 in New York (12:30 UTC): day 5504.
        let delivered = Date(timeIntervalSince1970: 1_422_275_400)
        let once: [AnyHashable: Any] = ["habit": "h", "day": "5503", "repeats": "0"]
        let repeating: [AnyHashable: Any] = ["habit": "h", "day": "5490", "repeats": "1"]
        func events(_ action: String, _ info: [AnyHashable: Any], text: String? = nil) -> NotificationResponse? {
            NotificationResponse.from(actionIdentifier: action, userInfo: info, text: text, deliveredAt: delivered, calendar: calendar)
        }
        XCTAssertEqual(events("Yes", once)?.events, [.notification(.yes(habit: "h", date: 5503))])
        XCTAssertEqual(events("Yes", repeating)?.events, [.notification(.yes(habit: "h", date: 5504))], "the delivery's day")
        XCTAssertEqual(events("No", repeating)?.events, [.notification(.no(habit: "h", date: 5504))])
        XCTAssertEqual(events("Snooze", once)?.events, [.notification(.snooze(habit: "h"))])
        XCTAssertEqual(events("Snooze", once)?.needsForeground, true)
        XCTAssertEqual(events(NotificationResponse.defaultAction, once)?.events, [.notification(.opened(habit: "h"))])
        XCTAssertEqual(events(NotificationResponse.dismissAction, once)?.events, [.notification(.dismissed(habit: "h"))])
        let entered = events("Enter", once, text: " 12.5 ")
        XCTAssertEqual(entered?.events, [.notification(.enter(habit: "h", date: 5503))])
        XCTAssertEqual(entered?.enteredText, "12.5")
        XCTAssertEqual(entered?.needsForeground, false)
        XCTAssertEqual(events("Enter", once, text: "")?.needsForeground, true, "nothing typed: open the popup")
        XCTAssertNil(events("Yes", [:]), "not ours")
    }

    func testEnteredTextAnswersTheNumberPopup() {
        var view = ViewModel.placeholder
        view.loading = false
        view.dialog = .number(
            color: 3, value: "", notes: "felt good", notesHint: "Notes", showSkip: false, showUnknown: false, saveLabel: "Save")
        let (shell, bridge) = fakeBridgeShell(view: view)
        defer { shell.close() }
        let response = NotificationResponse(
            events: [.notification(.enter(habit: "h", date: 5503))], enteredText: "12.5", needsForeground: false)
        shell.executor.sync { shell.core.handle(response) }
        XCTAssertEqual(
            bridge.events,
            [.notification(.enter(habit: "h", date: 5503)), .dialog(.numberSaved(text: "12.5", notes: "felt good"))])
    }
}
