import HabitsCore
import XCTest

/// Calls through Swift -> C module -> Rust staticlib on Linux.
final class RustBridgeTests: XCTestCase {
    func testAnswer() {
        XCTAssertEqual(RustBridge.answer(), 42)
    }

    func testAdd() {
        XCTAssertEqual(RustBridge.add(40, 2), 42)
        XCTAssertEqual(RustBridge.add(Int32.max, 1), Int32.min, "wrapping add")
    }

    func testBundledSQLiteRuns() {
        // swift-linux-test builds the staticlib with the `sqlite` feature.
        XCTAssertEqual(RustBridge.sqliteAnswer(), 42)
    }

    func testGreeting() {
        let greeting = RustBridge.greeting()
        XCTAssertTrue(greeting.hasPrefix("42 (target linux, sqlite 3."), greeting)
    }
}
