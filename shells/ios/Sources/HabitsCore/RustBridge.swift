import CHabitsFFI

/// Swift face of the Rust staticlib's C ABI (S3 spike). Pure glue with no UI,
/// so it builds and is tested on Linux (`nix run .#swift-linux-test`).
public enum RustBridge {
    public static func answer() -> Int32 {
        habits_spike_answer()
    }

    public static func add(_ a: Int32, _ b: Int32) -> Int32 {
        habits_spike_add(a, b)
    }

    /// 42 when the staticlib was built with bundled SQLite, -1 without it.
    public static func sqliteAnswer() -> Int32 {
        habits_spike_sqlite_answer()
    }

    public static func greeting() -> String {
        let length = habits_spike_greeting(nil, 0)
        var buffer = [CChar](repeating: 0, count: length + 1)
        _ = buffer.withUnsafeMutableBufferPointer { habits_spike_greeting($0.baseAddress, $0.count) }
        return String(decoding: buffer.prefix(length).map { UInt8(bitPattern: $0) }, as: UTF8.self)
    }
}
