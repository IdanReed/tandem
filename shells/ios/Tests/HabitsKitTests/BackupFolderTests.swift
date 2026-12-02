import Foundation
import HabitsKit
import HabitsTestSupport
import XCTest

/// The public backup folder's requests (`PlatformOperation.pickFolder`,
/// `listFolder`, `writeToFolder`, `deleteFromFolder`): what the handler
/// answers, over a plain directory. On a phone the token is a
/// security-scoped bookmark (HabitsApp's `BookmarkFolders`); the file work
/// is this code.
final class BackupFolderTests: XCTestCase {
    private var dir: TempDir!
    private var folder: BackupFolder!

    override func setUp() {
        dir = TempDir()
        folder = BackupFolder(access: PathFolderAccess())
    }

    override func tearDown() {
        dir.remove()
    }

    private func write(_ name: String, _ text: String = "x", modified: Date? = nil) throws {
        let url = dir.url.appendingPathComponent(name)
        try Data(text.utf8).write(to: url)
        if let modified {
            try FileManager.default.setAttributes([.modificationDate: modified], ofItemAtPath: url.path)
        }
    }

    func testListsFilesWithTheirModificationTimes() throws {
        try write("Loop Habits Backup a.db", modified: Date(timeIntervalSince1970: 1_422_187_200))
        try write("notes.txt", modified: Date(timeIntervalSince1970: 1_000))
        try FileManager.default.createDirectory(
            at: dir.url.appendingPathComponent("sub"), withIntermediateDirectories: false)
        XCTAssertEqual(
            folder.list(dir.path),
            .files(files: [
                FolderFile(name: "Loop Habits Backup a.db", modifiedMs: 1_422_187_200_000),
                FolderFile(name: "notes.txt", modifiedMs: 1_000_000),
            ]),
            "regular files only")
    }

    func testAFolderThatIsGoneFails() {
        guard case .failed = folder.list(dir.path + "/missing") else { return XCTFail("listing fails") }
        let source = dir.url.appendingPathComponent("source.db")
        XCTAssertTrue(FileManager.default.createFile(atPath: source.path, contents: Data("db".utf8)))
        guard case .failed = folder.write(dir.path + "/missing", sourcePath: source.path, name: "a.db") else {
            return XCTFail("writing fails")
        }
    }

    func testWriteCopiesTheFileReplacingOneOfTheSameName() throws {
        let staging = TempDir()
        defer { staging.remove() }
        let source = staging.url.appendingPathComponent("Loop Habits Backup b.db")
        try Data("new".utf8).write(to: source)
        try write("Loop Habits Backup b.db", "old")
        XCTAssertEqual(folder.write(dir.path, sourcePath: source.path, name: "Loop Habits Backup b.db"), .done)
        XCTAssertEqual(
            try String(contentsOf: dir.url.appendingPathComponent("Loop Habits Backup b.db"), encoding: .utf8), "new")
        XCTAssertTrue(FileManager.default.fileExists(atPath: source.path), "the staged copy is the core's to delete")
        guard case .failed = folder.write(dir.path, sourcePath: staging.path + "/gone.db", name: "c.db") else {
            return XCTFail("a missing source fails")
        }
    }

    func testDeleteRemovesTheNamedFilesAndIgnoresMissingOnes() throws {
        try write("Loop Habits Backup 1.db")
        try write("Loop Habits Backup 2.db")
        try write("notes.txt")
        XCTAssertEqual(folder.delete(dir.path, names: ["Loop Habits Backup 1.db", "Loop Habits Backup 9.db"]), .done)
        XCTAssertEqual(
            try FileManager.default.contentsOfDirectory(atPath: dir.path).sorted(),
            ["Loop Habits Backup 2.db", "notes.txt"])
    }

    /// The handler answers the four requests (and only those) through the
    /// bridge; the picker's answer comes from the UI.
    func testTheHandlerResolvesTheFolderRequests() throws {
        let (shell, bridge) = fakeBridgeShell()
        defer { shell.close() }
        try write("Loop Habits Backup 1.db", modified: Date(timeIntervalSince1970: 86_400))
        shell.platform.folderToPick = PickedFolder(token: dir.path, label: "Backups")
        bridge.emit([
            Request(id: 1, effect: .platform(.pickFolder)),
            Request(id: 2, effect: .platform(.listFolder(folder: dir.path))),
            Request(id: 3, effect: .platform(.deleteFromFolder(folder: dir.path, names: ["Loop Habits Backup 1.db"]))),
            Request(id: 4, effect: .platform(.haptic)),
        ])
        XCTAssertTrue(shell.executor.wait { bridge.resolved.count == 3 })
        let byId = Dictionary(uniqueKeysWithValues: bridge.resolved.map { ($0.id, $0.output) })
        XCTAssertEqual(
            try PlatformResult.fromBincode(byId[1]!), .picked(folder: PickedFolder(token: dir.path, label: "Backups")))
        XCTAssertEqual(
            try PlatformResult.fromBincode(byId[2]!),
            .files(files: [FolderFile(name: "Loop Habits Backup 1.db", modifiedMs: 86_400_000)]))
        XCTAssertEqual(try PlatformResult.fromBincode(byId[3]!), .done)
        XCTAssertNil(byId[4], "fire-and-forget stays unanswered")
        XCTAssertEqual(shell.platform.calls, [.pickFolder, .haptic])
        XCTAssertEqual(try FileManager.default.contentsOfDirectory(atPath: dir.path), [])
    }

    func testACancelledPickAnswersNoFolder() throws {
        let (shell, bridge) = fakeBridgeShell()
        defer { shell.close() }
        bridge.emit([Request(id: 7, effect: .platform(.pickFolder))])
        XCTAssertTrue(shell.executor.wait { bridge.resolved.count == 1 })
        XCTAssertEqual(try PlatformResult.fromBincode(bridge.resolved[0].output), .picked(folder: nil))
    }
}
