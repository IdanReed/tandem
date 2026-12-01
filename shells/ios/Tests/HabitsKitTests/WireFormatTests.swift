import Foundation
import HabitsKit
import HabitsTestSupport
import XCTest

/// The generated Swift types speak the core's bincode. The byte fixtures are
/// the ones crates/ffi/tests/bridge.rs (`wire_format_fixtures`) and the
/// Android `WireFormatTest` pin, so a drift on any side fails a test.
final class WireFormatTests: XCTestCase {
    func testEventsEncodeAsNestedVariantIndices() {
        // Event::App = 0, AppEvent::Foreground = 1
        XCTAssertEqual(Event.app(.foreground).bincode(), [0, 0, 0, 0, 1, 0, 0, 0])
        // Event::List = 1, ListEvent::CreateHabit = 6
        XCTAssertEqual(Event.list(.createHabit).bincode(), [1, 0, 0, 0, 6, 0, 0, 0])
    }

    func testEffectOutputsEncode() {
        // TimeResult::Now = 0, epoch_ms i64, utc_offset_ms i32
        XCTAssertEqual(
            TimeResult.now(epochMs: 1, utcOffsetMs: 2).bincode(),
            [0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0])
        // AuthResult::Session = 0, Option::None = 0
        XCTAssertEqual(AuthResult.session(session: nil).bincode(), [0, 0, 0, 0, 0])
    }

    func testTimeRequestBatchDecodes() throws {
        // Vec len 1 (u64), id 7 (u32), Effect variant 2 = Time, TimeOperation::Now = 0
        let wire: [UInt8] = [1, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0]
        XCTAssertEqual(try Requests.fromBincode(wire).value, [Request(id: 7, effect: .time(.now))])
        XCTAssertThrowsError(try Requests.fromBincode(wire + [0]), "trailing bytes")
    }

    /// One event per variant of every shell-sent enum: encode, decode, and
    /// check the bytes name the same variant as the core's serde JSON would.
    func testEveryEventRoundTrips() throws {
        let transcoder = try Repo.transcoder()
        let platform = PlatformInfo(
            kind: .ios, filesDir: "/files", cacheDir: "/cache", systemDark: true, is24Hour: false,
            localeFirstWeekday: 1, appVersion: "0.1.0", debugBuild: true)
        let events: [(Event, String)] = [
            (.app(.start(platform: platform)), #"{"App":{"Start":{"platform":{"kind":"Ios","files_dir":"/files","cache_dir":"/cache","system_dark":true,"is_24_hour":false,"locale_first_weekday":1,"app_version":"0.1.0","debug_build":true}}}}"#),
            (.app(.foreground), #"{"App":"Foreground"}"#),
            (.app(.systemThemeChanged(dark: false)), #"{"App":{"SystemThemeChanged":{"dark":false}}}"#),
            (.app(.back), #"{"App":"Back"}"#),
            (.app(.syncRequested), #"{"App":"SyncRequested"}"#),
            (.list(.habitClicked(uuid: "u")), #"{"List":{"HabitClicked":{"uuid":"u"}}}"#),
            (.list(.habitLongPressed(uuid: "u")), #"{"List":{"HabitLongPressed":{"uuid":"u"}}}"#),
            (.list(.categoryLongPressed(name: "c")), #"{"List":{"CategoryLongPressed":{"name":"c"}}}"#),
            (.list(.cellTapped(uuid: "u", date: 5503, x: 1.5, y: -2)), #"{"List":{"CellTapped":{"uuid":"u","date":5503,"x":1.5,"y":-2.0}}}"#),
            (.list(.cellLongPressed(uuid: "u", date: -1, x: 0, y: 0)), #"{"List":{"CellLongPressed":{"uuid":"u","date":-1,"x":0.0,"y":0.0}}}"#),
            (.list(.reorder(from: 3, to: 0)), #"{"List":{"Reorder":{"from":3,"to":0}}}"#),
            (.list(.searchChanged(query: "méd")), #"{"List":{"SearchChanged":{"query":"méd"}}}"#),
            (.list(.hintDismissed), #"{"List":"HintDismissed"}"#),
            (.dialog(.dismissed(notes: nil)), #"{"Dialog":{"Dismissed":{"notes":null}}}"#),
            (.dialog(.dismissed(notes: "n")), #"{"Dialog":{"Dismissed":{"notes":"n"}}}"#),
            (.dialog(.habitTypePicked(numerical: true)), #"{"Dialog":{"HabitTypePicked":{"numerical":true}}}"#),
            (.dialog(.checkmarkPicked(choice: .keepValue, notes: "")), #"{"Dialog":{"CheckmarkPicked":{"choice":"KeepValue","notes":""}}}"#),
            (.dialog(.numberSaved(text: "1.5", notes: "x")), #"{"Dialog":{"NumberSaved":{"text":"1.5","notes":"x"}}}"#),
            (.dialog(.frequencySaved(choice: .xTimesPerYDays, everyXDays: "2", xTimesPerWeek: "3", xTimesPerMonth: "4", xTimes: "5", yDays: "6")),
             #"{"Dialog":{"FrequencySaved":{"choice":"XTimesPerYDays","every_x_days":"2","x_times_per_week":"3","x_times_per_month":"4","x_times":"5","y_days":"6"}}}"#),
            (.dialog(.optionPicked(index: 2)), #"{"Dialog":{"OptionPicked":{"index":2}}}"#),
            (.dialog(.timeSet(hour: 8, minute: 30)), #"{"Dialog":{"TimeSet":{"hour":8,"minute":30}}}"#),
            (.dialog(.weekdaysPicked(days: [true, false, true, false, true, false, true])), #"{"Dialog":{"WeekdaysPicked":{"days":[true,false,true,false,true,false,true]}}}"#),
            (.dialog(.snoozePicked(minutes: -1)), #"{"Dialog":{"SnoozePicked":{"minutes":-1}}}"#),
            (.dialog(.authServerSaved(issuer: "http://i/", clientId: "c")), #"{"Dialog":{"AuthServerSaved":{"issuer":"http://i/","client_id":"c"}}}"#),
            (.edit(.save(name: "Run", question: "q", notes: "n", category: "c", unit: "km", target: "5")),
             #"{"Edit":{"Save":{"name":"Run","question":"q","notes":"n","category":"c","unit":"km","target":"5"}}}"#),
            (.edit(.pickReminderDays), #"{"Edit":"PickReminderDays"}"#),
            (.detail(.menu(action: .unarchive)), #"{"Detail":{"Menu":{"action":"Unarchive"}}}"#),
            (.detail(.historyLongPressed(date: 5000)), #"{"Detail":{"HistoryLongPressed":{"date":5000}}}"#),
            (.detail(.barSpinnerChanged(position: 3)), #"{"Detail":{"BarSpinnerChanged":{"position":3}}}"#),
            (.settings(.tapped(key: .syncNow)), #"{"Settings":{"Tapped":{"key":"SyncNow"}}}"#),
            (.importData(.filePicked(path: nil)), #"{"ImportData":{"FilePicked":{"path":null}}}"#),
            (.notification(.enter(habit: "h", date: 7)), #"{"Notification":{"Enter":{"habit":"h","date":7}}}"#),
            (.notification(.enterValue(habit: "h", date: 7, text: "1.5")), #"{"Notification":{"EnterValue":{"habit":"h","date":7,"text":"1.5"}}}"#),
            (.notification(.dismissed(habit: "h")), #"{"Notification":{"Dismissed":{"habit":"h"}}}"#),
            (.widget(.configure(widgetId: 1011, kind: .target)), #"{"Widget":{"Configure":{"widget_id":1011,"kind":"Target"}}}"#),
            (.widget(.picked(widgetId: 1001, habits: ["a", "b"])), #"{"Widget":{"Picked":{"widget_id":1001,"habits":["a","b"]}}}"#),
            (.widget(.configureCancelled(widgetId: 1001)), #"{"Widget":{"ConfigureCancelled":{"widget_id":1001}}}"#),
            (.widget(.refresh), #"{"Widget":"Refresh"}"#),
            (.intro(.done), #"{"Intro":"Done"}"#),
        ]
        for (event, expected) in events {
            let bytes = event.bincode()
            XCTAssertEqual(try Event.fromBincode(bytes), event)
            let json = try transcoder.json(event)
            XCTAssertTrue(json.matches(try JSON.parse(expected)), "\(event): \(json.text)")
            // And back: the core's JSON encodes to the same bytes.
            XCTAssertEqual(try transcoder.bincode(JSON.parse(expected), as: .typeName("Event")), bytes)
        }
    }

    func testEveryEffectOutputRoundTrips() throws {
        let session = AuthSession(
            accessToken: "a", refreshToken: "r", expiresAtMs: 1_700_000_000_000, tokenEndpoint: "https://t/",
            username: "alice", email: "alice@example.com")
        let outputs: [any WireType] = [
            TimeResult.now(epochMs: -1, utcOffsetMs: -18_000_000), TimeResult.elapsed,
            AuthResult.session(session: session), AuthResult.cancelled, AuthResult.failed(message: "x"), AuthResult.done,
            HttpResult.ok(HttpResponse(status: 401, headers: [HttpHeader(name: "WWW-Authenticate", value: "Bearer")], body: [1, 2])),
            HttpResult.err(.timeout), HttpResult.err(.io("offline")), HttpResult.err(.url("bad")),
        ]
        for output in outputs {
            XCTAssertTrue(roundTrips(output), "\(output)")
        }
    }

    private func roundTrips<T: WireType>(_ value: T) -> Bool {
        (try? T.fromBincode(value.bincode())) == value
    }
}
