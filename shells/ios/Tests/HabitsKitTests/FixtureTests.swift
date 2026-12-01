import Foundation
import HabitsKit
import HabitsTestSupport
import XCTest

/// Every ViewModel fixture the core exports (fixtures/viewmodels/, docs/core.md
/// "Fixtures") decodes into the generated Swift types, re-encodes to the same
/// bincode, and reads back as the same JSON.
final class FixtureTests: XCTestCase {
    /// The fixture's file name prefix → how to decode it.
    private func check(_ name: String, _ json: JSON, _ t: Transcoder) throws -> String {
        func roundTrip<T: WireType>(_ type: T.Type, optional: Bool = false) throws -> String {
            if optional, case .null = json { return "Option<\(T.self)>::None" }
            let bytes = try t.bincode(json, as: .typeName("\(T.self)"))
            let value = try T.fromBincode(bytes)
            XCTAssertEqual(value.bincode(), bytes, "\(name): re-encoding changed the bytes")
            let back = try t.json(value)
            XCTAssertTrue(back.matches(json), "\(name): JSON differs after the round trip:\n\(back.text.prefix(400))")
            return "\(T.self)"
        }
        switch true {
        case name.hasPrefix("app__"): return try roundTrip(ViewModel.self)
        case name.hasPrefix("list__"): return try roundTrip(ListVm.self)
        case name.hasPrefix("edit__"): return try roundTrip(EditVm.self)
        case name.hasPrefix("settings__"): return try roundTrip(SettingsVm.self)
        case name.hasPrefix("dialog__"): return try roundTrip(DialogVm.self, optional: true)
        case name.hasPrefix("intro__"): return try roundTrip(IntroVm.self, optional: true)
        case name.hasPrefix("about__"): return try roundTrip(AboutVm.self, optional: true)
        case name.hasPrefix("sync__"): return try roundTrip(SyncVm.self)
        case name.hasPrefix("show__history_editor"): return try roundTrip(HistoryEditorViewModel.self)
        case name.hasPrefix("show__"): return try roundTrip(ShowHabitViewModel.self)
        case name.hasPrefix("widget__picker__"): return try roundTrip(WidgetPickerViewModel.self)
        case name.hasPrefix("widget__"): return try roundTrip(WidgetViewModel.self)
        case name == "notification__schedule": return try roundTrip(ReminderSchedule.self)
        case name == "notification__snooze_picker": return try roundTrip(SnoozePickerViewModel.self)
        case name.hasPrefix("notification__"): return try roundTrip(ReminderNotification.self)
        default:
            XCTFail("\(name): no Swift type for this fixture prefix")
            return "?"
        }
    }

    func testEveryFixtureDecodesIntoTheGeneratedTypes() throws {
        let transcoder = try Repo.transcoder()
        let names = try FileManager.default.contentsOfDirectory(atPath: Repo.fixtures.path)
            .filter { $0.hasSuffix(".json") }
            .map { String($0.dropLast(5)) }
            .sorted()
        // 36 B1 + 29 B4 fixtures at the time of writing; new ones are picked up.
        XCTAssertGreaterThanOrEqual(names.count, 65)
        var types: [String: Int] = [:]
        for name in names {
            let json = try Repo.fixture(name)
            do {
                types[try check(name, json, transcoder), default: 0] += 1
            } catch {
                XCTFail("\(name): \(error)")
            }
        }
        print("decoded \(names.count) fixtures: \(types.sorted { $0.key < $1.key })")
    }

    /// Spot checks that decoding put values where the shell reads them.
    func testDecodedValuesAreInTheRightFields() throws {
        let t = try Repo.transcoder()
        let app = try t.decode(ViewModel.self, from: Repo.fixture("app__list"))
        XCTAssertEqual(app.stack, [.list])
        XCTAssertEqual(app.list.title, "Habits")
        XCTAssertEqual(app.list.days.first?.date, 5503)
        XCTAssertEqual(app.list.days.first?.weekday, "SUN")

        let dialog = try t.decodeOptional(DialogVm.self, from: Repo.fixture("dialog__checkmark"))
        XCTAssertEqual(
            dialog, .checkmark(color: 0, notes: "Sick", notesHint: "Notes", showSkip: false, showUnknown: false))

        let settings = try t.decode(SettingsVm.self, from: Repo.fixture("settings__signed_in"))
        let account = settings.sections.first { $0.items.contains { $0.key == .signOut } }
        XCTAssertNotNil(account)
        XCTAssertEqual(
            settings.sections.first?.items.first?.kind, .switch(checked: false), "SettingKind::Switch (a keyword)")

        let sync = try t.decode(SyncVm.self, from: Repo.fixture("sync__idle"))
        XCTAssertEqual(sync.state, .idle)
        XCTAssertEqual(sync.account, "idan")

        let schedule = try t.decode(ReminderSchedule.self, from: Repo.fixture("notification__schedule"))
        XCTAssertFalse(schedule.ios.requests.isEmpty)
        XCTAssertLessThanOrEqual(schedule.ios.requests.count, NotifyHandler.pendingLimit)

        guard case .single(let widget) = try t.decode(WidgetViewModel.self, from: Repo.fixture("widget__checkmark__yes_no_checked"))
        else { return XCTFail("a single widget") }
        guard case .checkmark(let content) = widget.content else { return XCTFail("checkmark content") }
        XCTAssertTrue(content.checked)
        XCTAssertEqual(content.label, .glyph(.check))
    }

    func testJSONParserKeepsNumbersAndOrder() throws {
        let json = try JSON.parse(#"{"b": 9007199254740993, "a": [0.1, -2e-3, "é😀\n"]}"#)
        guard case .object(let members) = json else { return XCTFail("object") }
        XCTAssertEqual(members.map(\.key), ["b", "a"])
        XCTAssertEqual(json["b"], .number("9007199254740993"))
        XCTAssertEqual(json["a"], .array([.number("0.1"), .number("-2e-3"), .string("é😀\n")]))
        XCTAssertTrue(try JSON.parse(json.text).matches(json))
        XCTAssertThrowsError(try JSON.parse("[1,]"))
        XCTAssertThrowsError(try JSON.parse("{\"a\": 1} x"))
    }

    func testTranscoderRejectsUnknownVariantsAndMissingFields() throws {
        let t = try Repo.transcoder()
        XCTAssertThrowsError(try t.decode(SyncVm.self, from: JSON.parse(#"{"state": "Nope"}"#)))
        XCTAssertThrowsError(
            try t.decode(SyncVm.self, from: JSON.parse(#"{"state": "Idle", "label": "x", "pending": 0}"#)))
    }
}
