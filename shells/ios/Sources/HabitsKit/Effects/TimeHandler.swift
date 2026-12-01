import Foundation

/// The wall clock and the device time zone.
public protocol Clock {
    func now() -> Date
    /// The local UTC offset at `date`, in seconds.
    func utcOffset(at date: Date) -> Int
}

public struct SystemClock: Clock {
    public init() {}

    public func now() -> Date { Date() }

    public func utcOffset(at date: Date) -> Int {
        TimeZone.current.secondsFromGMT(for: date)
    }
}

/// `Time` (ADR 0005): the instant plus the UTC offset at that instant, and
/// single timers that are never cancelled (the core ignores stale ones).
public struct TimeHandler {
    public let clock: Clock

    public init(clock: Clock = SystemClock()) {
        self.clock = clock
    }

    public func now() -> TimeResult {
        let date = clock.now()
        let epochMs = Int64((date.timeIntervalSince1970 * 1000).rounded(.down))
        return .now(epochMs: epochMs, utcOffsetMs: Int32(clock.utcOffset(at: date) * 1000))
    }

    public func handle(
        _ operation: TimeOperation, executor: Executor, completion: @escaping (TimeResult) -> Void
    ) {
        switch operation {
        case .now:
            completion(now())
        case .after(let millis):
            executor.asyncAfter(milliseconds: millis) { completion(.elapsed) }
        }
    }
}

/// Local calendar days as the core counts them: days since 2000-01-01.
public enum LocalDay {
    /// The calendar date of `date` in `calendar`'s time zone (no midnight
    /// delay: that is the core's business).
    public static func of(_ date: Date, in calendar: Calendar = .current) -> Int32 {
        let c = calendar.dateComponents([.year, .month, .day], from: date)
        return Int32(daysFromCivil(year: c.year!, month: c.month!, day: c.day!) - epoch)
    }

    /// The Gregorian date of a day number.
    public static func date(_ day: Int32) -> (year: Int, month: Int, day: Int) {
        civilFromDays(Int(day) + epoch)
    }

    private static let epoch = daysFromCivil(year: 2000, month: 1, day: 1)

    // Howard Hinnant's days_from_civil / civil_from_days (proleptic Gregorian).
    static func daysFromCivil(year: Int, month: Int, day: Int) -> Int {
        let y = month <= 2 ? year - 1 : year
        let era = (y >= 0 ? y : y - 399) / 400
        let yoe = y - era * 400
        let mp = (month + 9) % 12
        let doy = (153 * mp + 2) / 5 + day - 1
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
        return era * 146_097 + doe - 719_468
    }

    static func civilFromDays(_ z0: Int) -> (year: Int, month: Int, day: Int) {
        let z = z0 + 719_468
        let era = (z >= 0 ? z : z - 146_096) / 146_097
        let doe = z - era * 146_097
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100)
        let mp = (5 * doy + 2) / 153
        let d = doy - (153 * mp + 2) / 5 + 1
        let m = mp < 10 ? mp + 3 : mp - 9
        return (yoe + era * 400 + (m <= 2 ? 1 : 0), m, d)
    }
}
