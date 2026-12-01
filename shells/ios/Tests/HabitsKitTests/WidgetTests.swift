import Foundation
import HabitsKit
import HabitsTestSupport
import XCTest

final class WidgetTests: XCTestCase {
    private func widget(_ name: String) throws -> WidgetViewModel {
        try Repo.transcoder().decode(WidgetViewModel.self, from: Repo.fixture(name))
    }

    func testUpdateWritesPayloadsThenReloads() throws {
        let dir = TempDir()
        defer { dir.remove() }
        let store = WidgetStore(directory: dir.url)
        let reloader = CountingReloader()
        let handler = WidgetsHandler(store: store, reloader: reloader)
        let checkmark = try widget("widget__checkmark__yes_no_checked")
        let stack = try widget("widget__history_stack__two")

        handler.handle(.update(widgets: [WidgetData(widgetId: 1001, view: checkmark), WidgetData(widgetId: 1031, view: stack)]))
        XCTAssertEqual(reloader.reloads, 1)
        XCTAssertEqual(store.configuredIds(), [1001, 1031])
        // The extension reads exactly what the core sent.
        XCTAssertEqual(WidgetStore(directory: dir.url).read(widgetId: 1001), checkmark)
        XCTAssertEqual(WidgetStore(directory: dir.url).read(widgetId: 1031), stack)
        XCTAssertNil(store.read(widgetId: 1002), "unconfigured")

        // A widget the core no longer lists is removed.
        handler.handle(.update(widgets: [WidgetData(widgetId: 1031, view: stack)]))
        XCTAssertEqual(store.configuredIds(), [1031])
        XCTAssertEqual(reloader.reloads, 2)
    }

    func testWithoutAnAppGroupNothingIsWritten() throws {
        let reloader = CountingReloader()
        WidgetsHandler(store: nil, reloader: reloader).handle(.update(widgets: []))
        XCTAssertEqual(reloader.reloads, 0)
    }

    func testSlots() {
        XCTAssertEqual(WidgetSlot.all.count, 6 * WidgetSlot.slotsPerKind)
        XCTAssertEqual(Set(WidgetSlot.all.map(\.widgetId)).count, WidgetSlot.all.count)
        XCTAssertEqual(Set(WidgetSlot.all.map(\.widgetKitKind)).count, WidgetSlot.all.count)
        for slot in WidgetSlot.all {
            XCTAssertEqual(WidgetSlot.slot(widgetId: slot.widgetId), slot)
            XCTAssertEqual(WidgetSlot.slot(widgetKitKind: slot.widgetKitKind), slot)
            XCTAssertEqual(WidgetSlot.kind(named: WidgetSlot.name(slot.kind)), slot.kind)
        }
        XCTAssertEqual(WidgetSlot(kind: .checkmark, number: 1).title, "Checkmark")
        XCTAssertEqual(WidgetSlot(kind: .score, number: 2).title, "Habit strength 2")
    }

    func testDeepLinks() throws {
        let links: [DeepLink] = [
            .openHabit(habit: "0123abcd"), .editDay(habit: "0123abcd", day: 5503),
            .configureWidget(widgetId: 1011, kind: .history),
        ]
        for link in links {
            XCTAssertEqual(DeepLink(url: link.url), link, link.url.absoluteString)
        }
        XCTAssertEqual(DeepLink.openHabit(habit: "u").event, .widget(.openHabit(habit: "u")))
        XCTAssertEqual(DeepLink.editDay(habit: "u", day: 3).event, .widget(.editToday(habit: "u", date: 3)))
        XCTAssertEqual(
            DeepLink.configureWidget(widgetId: 1011, kind: .history).event,
            .widget(.configure(widgetId: 1011, kind: .history)))
        XCTAssertNil(DeepLink(url: URL(string: "com.idanreed.habits:/oauth2redirect?code=x")!))
        XCTAssertNil(DeepLink(url: URL(string: "https://habit/x")!))
        XCTAssertNil(DeepLink(url: URL(string: "com.idanreed.habits://widget/x/configure?kind=history")!))

        // Read-only widgets: a numerical checkmark opens the day's popup,
        // everything else the habit.
        guard case .single(let numerical) = try widget("widget__checkmark__numerical"),
            case .single(let yesNo) = try widget("widget__checkmark__yes_no_checked")
        else { return XCTFail("single widgets") }
        XCTAssertEqual(numerical.tap, .editToday)
        XCTAssertEqual(DeepLink.forWidget(numerical), .editDay(habit: numerical.uuid, day: numerical.day))
        XCTAssertEqual(DeepLink.forWidget(yesNo), .openHabit(habit: yesNo.uuid))
    }
}

final class TimeTests: XCTestCase {
    func testLocalDays() {
        var utc = Calendar(identifier: .gregorian)
        utc.timeZone = TimeZone(identifier: "UTC")!
        XCTAssertEqual(LocalDay.of(Date(timeIntervalSince1970: 946_684_800), in: utc), 0, "2000-01-01")
        XCTAssertEqual(LocalDay.of(Date(timeIntervalSince1970: 946_684_799), in: utc), -1)
        XCTAssertEqual(LocalDay.of(Date(timeIntervalSince1970: 1_422_144_000), in: utc), 5503, "2015-01-25")
        var tokyo = utc
        tokyo.timeZone = TimeZone(identifier: "Asia/Tokyo")!
        XCTAssertEqual(LocalDay.of(Date(timeIntervalSince1970: 1_422_144_000 - 3600), in: tokyo), 5503)
        for day: Int32 in [-800, -1, 0, 59, 60, 5503, 36_524, 100_000] {
            let (y, m, d) = LocalDay.date(day)
            var components = DateComponents()
            components.year = y
            components.month = m
            components.day = d
            components.hour = 12
            XCTAssertEqual(LocalDay.of(utc.date(from: components)!, in: utc), day)
        }
        XCTAssertTrue(LocalDay.date(59) == (2000, 2, 29), "a leap day")
    }

    func testPlatformInfo() {
        let env = AppEnvironment(databasePath: "/d/habits.db", filesDir: "/f", cacheDir: "/c", appVersion: "0.1.0")
        var calendar = Calendar(identifier: .gregorian)
        calendar.firstWeekday = 2
        let info = env.platformInfo(systemDark: true, locale: Locale(identifier: "en_GB"), calendar: calendar)
        XCTAssertEqual(info.kind, .ios)
        XCTAssertEqual(info.localeFirstWeekday, 2)
        XCTAssertTrue(info.is24Hour)
        XCTAssertFalse(AppEnvironment.uses24HourClock(Locale(identifier: "en_US")))
        XCTAssertEqual([info.filesDir, info.cacheDir, info.appVersion], ["/f", "/c", "0.1.0"])
        XCTAssertFalse(info.debugBuild)
    }

    func testImportedFileIsCopiedIntoTheCache() throws {
        let dir = TempDir()
        defer { dir.remove() }
        let source = dir.url.appendingPathComponent("Loop Habits Backup.db")
        try Data([1, 2, 3]).write(to: source)
        let path = try ImportedFile.copy(source, toCacheDir: dir.path + "/cache")
        XCTAssertTrue(path.hasPrefix(dir.path + "/cache/Import/"))
        XCTAssertTrue(path.hasSuffix("Loop Habits Backup.db"))
        XCTAssertEqual(try Data(contentsOf: URL(fileURLWithPath: path)), Data([1, 2, 3]))
    }
}
