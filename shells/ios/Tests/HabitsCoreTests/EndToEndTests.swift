import Foundation
import HabitsCore
import HabitsTestSupport
import XCTest

/// The real core (habits-ffi, SQLite) over BoltFFI's Swift bindings, driven
/// the way the app drives it, with the platform services faked.
final class EndToEndTests: XCTestCase {
    private var dir: TempDir!
    private var environment: AppEnvironment!

    override func setUp() {
        dir = TempDir()
        environment = AppEnvironment(
            databasePath: dir.path + "/data/habits.db", filesDir: dir.path + "/files", cacheDir: dir.path + "/cache",
            appVersion: "0.1.0")
    }

    override func tearDown() {
        dir.remove()
    }

    private func launch(clock: Clock = SystemClock()) -> TestShell {
        let environment = environment!
        let shell = TestShell(clock: clock) { processEffects in
            FfiBridge(databasePath: environment.databasePath, processEffects: processEffects)
        }
        shell.executor.sync { shell.core.start(environment: environment, systemDark: false) }
        XCTAssertTrue(shell.wait { !$0.loading }, "the core loads")
        return shell
    }

    /// Today at noon, local time: reminders at 23:59 are still ahead.
    private var noon: FixedClock {
        let date = Calendar.current.date(bySettingHour: 12, minute: 0, second: 0, of: Date())!
        return FixedClock(date: date, offsetSeconds: TimeZone.current.secondsFromGMT(for: date))
    }

    private func createHabit(
        _ shell: TestShell, name: String, numerical: Bool = false, unit: String = "", target: String = "",
        reminderAt: (Int32, Int32)? = nil
    ) -> HabitRowVm? {
        shell.send(.list(.createHabit))
        guard shell.wait(until: { if case .habitType? = $0.dialog { return true } else { return false } }) else {
            XCTFail("habit type dialog")
            return nil
        }
        shell.send(.dialog(.habitTypePicked(numerical: numerical)))
        XCTAssertTrue(shell.wait { $0.stack.last == .edit && $0.edit != nil })
        if let (hour, minute) = reminderAt {
            shell.send(.edit(.pickReminderTime))
            XCTAssertTrue(shell.wait { if case .time? = $0.dialog { return true } else { return false } })
            shell.send(.dialog(.timeSet(hour: hour, minute: minute)))
            XCTAssertTrue(shell.wait { $0.dialog == nil && $0.edit?.reminderDays != nil })
        }
        shell.send(.edit(.save(name: name, question: "", notes: "", category: "", unit: unit, target: target)))
        XCTAssertTrue(shell.wait { $0.stack == [.list] && $0.row(named: name) != nil }, "\(name) is listed")
        return shell.view.row(named: name)
    }

    func testCreateToggleAndRelaunch() throws {
        let shell = launch()
        XCTAssertEqual(shell.view.stack.last, .intro, "first run shows the intro")
        XCTAssertEqual(shell.view.intro?.pages.count, 3)
        shell.send(.intro(.done))
        XCTAssertTrue(shell.wait { $0.stack == [.list] })
        XCTAssertNotNil(shell.view.list.empty, "no habits yet")

        let row = try XCTUnwrap(createHabit(shell, name: "Meditate"))
        XCTAssertEqual(row.cells.count, shell.view.list.days.count)
        let today = shell.view.list.days[0].date
        XCTAssertNotEqual(row.cells[0].content, .glyph(glyph: .check, stroked: false))

        // Short toggle is off: a long press toggles (upstream).
        shell.send(.list(.cellLongPressed(uuid: row.uuid, date: today, x: 0, y: 0)))
        XCTAssertTrue(shell.wait { $0.row(named: "Meditate")?.cells[0].content == .glyph(glyph: .check, stroked: false) })
        // A tap opens the checkmark popup instead.
        shell.send(.list(.cellTapped(uuid: row.uuid, date: today - 1, x: 0, y: 0)))
        XCTAssertTrue(shell.wait { if case .checkmark? = $0.dialog { return true } else { return false } })
        shell.send(.dialog(.checkmarkPicked(choice: .yes, notes: "felt good")))
        XCTAssertTrue(shell.wait { v in
            guard let cell = v.row(named: "Meditate")?.cells[1] else { return false }
            return v.dialog == nil && cell.content == .glyph(glyph: .check, stroked: false) && cell.hasNotes
        })
        shell.close()

        // A new core on the same database: the habit and both days are there.
        let again = launch()
        defer { again.close() }
        XCTAssertEqual(again.view.stack, [.list], "no intro the second time")
        let reloaded = try XCTUnwrap(again.view.row(named: "Meditate"))
        XCTAssertEqual(reloaded.uuid, row.uuid)
        XCTAssertEqual(reloaded.cells[0].content, .glyph(glyph: .check, stroked: false))
        XCTAssertTrue(reloaded.cells[1].hasNotes)

        // The detail screen renders every card from the real core.
        again.send(.list(.habitClicked(uuid: row.uuid)))
        XCTAssertTrue(again.wait { $0.stack.last == .detail && $0.detail != nil })
        let detail = try XCTUnwrap(again.view.detail)
        XCTAssertEqual(detail.title, "Meditate")
        XCTAssertNotNil(detail.overview)
        XCTAssertFalse(detail.history.chart.columns.isEmpty)
        again.send(.app(.back))
        XCTAssertTrue(again.wait { $0.stack == [.list] })
    }

    func testRemindersAreScheduledAndAnswered() throws {
        let shell = launch(clock: noon)
        defer { shell.close() }
        shell.send(.intro(.done))
        let row = try XCTUnwrap(createHabit(shell, name: "Stretch", reminderAt: (23, 59)))

        // Every day selected: one repeating daily request (B4's plan), with
        // the yes/no category registered.
        XCTAssertTrue(shell.executor.wait { shell.notifications.pending.contains { $0.userInfo["habit"] == row.uuid } })
        let pending = shell.notifications.pending.filter { $0.userInfo["habit"] == row.uuid }
        XCTAssertEqual(pending.map(\.trigger), [.daily(hour: 23, minute: 59)])
        XCTAssertEqual(pending.first?.title, "Stretch")
        XCTAssertEqual(shell.notifications.categories.map(\.identifier), ["YesNo"])
        XCTAssertLessThanOrEqual(shell.notifications.pending.count, NotifyHandler.pendingLimit)

        // "Yes" on the notification checks the day it was for.
        let today = shell.view.list.days[0].date
        let response = NotificationResponse(
            events: [.notification(.yes(habit: row.uuid, date: today))], needsForeground: false)
        shell.executor.sync { shell.core.handle(response) }
        XCTAssertTrue(shell.wait { $0.row(named: "Stretch")?.cells[0].content == .glyph(glyph: .check, stroked: false) })
        // Done today: tonight's reminder is skipped, so the daily trigger
        // becomes one-shots from tomorrow (B4: a repeating trigger can't skip).
        XCTAssertTrue(shell.executor.wait {
            let mine = shell.notifications.pending.filter { $0.userInfo["habit"] == row.uuid }
            return !mine.isEmpty && !mine.contains { $0.trigger == .daily(hour: 23, minute: 59) }
        })
    }

    /// Enter's text field on a numerical reminder: the typed value is saved
    /// without opening the app (`NotificationEvent.enterValue`).
    func testValueTypedIntoANotificationIsSaved() throws {
        let shell = launch(clock: noon)
        defer { shell.close() }
        shell.send(.intro(.done))
        let row = try XCTUnwrap(createHabit(shell, name: "Run", numerical: true, unit: "km", target: "5"))
        XCTAssertTrue(row.isNumerical)
        let today = shell.view.list.days[0].date
        let response = try XCTUnwrap(NotificationResponse.from(
            actionIdentifier: "Enter", userInfo: ["habit": row.uuid, "day": String(today), "repeats": "0"],
            text: "3.5", deliveredAt: noon.date))
        shell.executor.sync { shell.core.handle(response) }
        XCTAssertTrue(shell.wait { v in
            v.dialog == nil && v.row(named: "Run")?.cells[0].content == .number(text: "3.5")
        }, "\(String(describing: shell.view.row(named: "Run")?.cells.first))")
    }

    func testWidgetSlotIsConfiguredAndWritten() throws {
        let shell = launch()
        defer { shell.close() }
        shell.send(.intro(.done))
        let row = try XCTUnwrap(createHabit(shell, name: "Read"))
        let slot = WidgetSlot(kind: .checkmark, number: 1)

        // Tapping an unconfigured slot opens the app's picker for it.
        shell.send(DeepLink.configureWidget(widgetId: slot.widgetId, kind: slot.kind).event)
        XCTAssertTrue(shell.wait { $0.widgetConfig != nil })
        XCTAssertEqual(shell.view.stack, [.list], "the picker isn't a screen of the app")
        let picker = try XCTUnwrap(shell.view.widgetConfig)
        XCTAssertEqual(picker.widgetId, slot.widgetId)
        XCTAssertEqual(picker.picker.items.map(\.uuid), [row.uuid])
        shell.send(.widget(.picked(widgetId: slot.widgetId, habits: [row.uuid])))

        XCTAssertTrue(shell.executor.wait { shell.widgetStore.read(widgetId: slot.widgetId) != nil })
        guard case .single(let widget)? = shell.widgetStore.read(widgetId: slot.widgetId),
            case .checkmark(let content) = widget.content
        else { return XCTFail("a single checkmark widget") }
        XCTAssertEqual(widget.title, "Read")
        XCTAssertFalse(content.checked)
        XCTAssertGreaterThan(shell.reloader.reloads, 0)

        // A check in the app reaches the widget's payload.
        shell.send(.list(.cellLongPressed(uuid: row.uuid, date: widget.day, x: 0, y: 0)))
        XCTAssertTrue(shell.executor.wait {
            guard case .single(let w)? = shell.widgetStore.read(widgetId: slot.widgetId),
                case .checkmark(let c) = w.content
            else { return false }
            return c.checked
        })
        // And the widget's tap opens the habit.
        shell.send(DeepLink.forWidget(widget).event)
        XCTAssertTrue(shell.wait { $0.stack.last == .detail && $0.detail?.uuid == row.uuid })
    }

    func testExportSharesAFile() throws {
        let shell = launch()
        defer { shell.close() }
        shell.send(.intro(.done))
        _ = createHabit(shell, name: "Walk")
        shell.send(.settings(.tapped(key: .exportCsv)))
        XCTAssertTrue(shell.executor.wait {
            shell.platform.calls.contains { if case .shareFile = $0 { return true } else { return false } }
        })
        guard case .shareFile(let path, _)? = shell.platform.calls.first(where: {
            if case .shareFile = $0 { return true } else { return false }
        }) else { return XCTFail("shared") }
        XCTAssertTrue(FileManager.default.fileExists(atPath: path), path)
    }

    /// Settings → "Select public backup folder", then "Export full backup":
    /// the backup lands in the picked folder and is shared (upstream
    /// `BackupTest.shouldExportBackupToPublicFolder`).
    func testBackupsGoToThePickedFolder() throws {
        let picked = TempDir()
        defer { picked.remove() }
        let shell = launch()
        defer { shell.close() }
        shell.send(.intro(.done))
        _ = createHabit(shell, name: "Walk")
        shell.send(.list(.openSettings))
        shell.platform.folderToPick = PickedFolder(token: picked.path, label: "Backups")
        shell.send(.settings(.tapped(key: .publicBackupFolder)))
        XCTAssertTrue(shell.wait { vm in
            vm.settings?.sections.flatMap(\.items).contains { $0.key == .publicBackupFolder && $0.summary == "Backups" }
                ?? false
        }, "the row shows the folder")

        shell.send(.settings(.tapped(key: .exportDb)))
        XCTAssertTrue(shell.executor.wait {
            shell.platform.calls.contains { if case .shareFile = $0 { return true } else { return false } }
        })
        let names = try FileManager.default.contentsOfDirectory(atPath: picked.path)
        XCTAssertEqual(names.count, 1)
        XCTAssertTrue(names[0].hasPrefix("Loop Habits Backup ") && names[0].hasSuffix(".db"), names[0])
        let backup = try Data(contentsOf: picked.url.appendingPathComponent(names[0]))
        XCTAssertEqual(Array(backup.prefix(15)), Array("SQLite format 3".utf8))
    }
}
