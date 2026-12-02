import Foundation
import HabitsKit

#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// Paths of the repository the tests run in.
public enum Repo {
    /// shells/ios/Tests/HabitsTestSupport/Fakes.swift → the repository root.
    public static let root: URL = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent()

    public static let shell = root.appendingPathComponent("shells/ios")
    public static let fixtures = root.appendingPathComponent("fixtures/viewmodels")
    public static let schema = shell.appendingPathComponent("Generated/schema.json")

    public static func fixture(_ name: String) throws -> JSON {
        try JSON.parse([UInt8](Data(contentsOf: fixtures.appendingPathComponent(name + ".json"))))
    }

    public static func transcoder() throws -> Transcoder {
        Transcoder(schema: try TypeSchema.load(schema))
    }
}

/// A serial queue standing in for the main queue.
public final class TestExecutor: Executor {
    public let queue = DispatchQueue(label: "habits.test.main")
    private let key = DispatchSpecificKey<Bool>()

    public init() {
        queue.setSpecific(key: key, value: true)
    }

    public func async(_ work: @escaping () -> Void) {
        queue.async(execute: work)
    }

    public func asyncAfter(milliseconds: UInt64, _ work: @escaping () -> Void) {
        queue.asyncAfter(deadline: .now() + .milliseconds(Int(min(milliseconds, 1_000_000))), execute: work)
    }

    /// Runs `work` on the queue and returns its result.
    public func sync<T>(_ work: () throws -> T) rethrows -> T {
        if DispatchQueue.getSpecific(key: key) == true { return try work() }
        return try queue.sync(execute: work)
    }

    /// Polls `condition` on the queue until it holds or `timeout` passes.
    @discardableResult
    public func wait(timeout: TimeInterval = 10, until condition: () -> Bool) -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if sync(condition) { return true }
            Thread.sleep(forTimeInterval: 0.01)
        }
        return sync(condition)
    }
}

public struct FixedClock: Clock {
    public var date: Date
    public var offsetSeconds: Int

    public init(date: Date, offsetSeconds: Int = 0) {
        self.date = date
        self.offsetSeconds = offsetSeconds
    }

    public func now() -> Date { date }
    public func utcOffset(at date: Date) -> Int { offsetSeconds }
}

/// Records what the Platform effect asked for.
public final class RecordingPlatformUI: PlatformUI {
    public enum Call: Equatable {
        case pickFile([String])
        case shareFile(String, String)
        case openURL(URL)
        case message(String)
        case confetti(Int32)
        case haptic
        case notificationSettings
        case pickFolder
    }

    private let lock = NSLock()
    private var recorded: [Call] = []

    /// What the folder picker answers (`nil`: cancelled).
    public var folderToPick: PickedFolder?

    public init() {}

    public var calls: [Call] {
        lock.lock()
        defer { lock.unlock() }
        return recorded
    }

    private func record(_ call: Call) {
        lock.lock()
        recorded.append(call)
        lock.unlock()
    }

    public func pickFile(mimeTypes: [String]) { record(.pickFile(mimeTypes)) }
    public func shareFile(path: String, mimeType: String) { record(.shareFile(path, mimeType)) }
    public func openURL(_ url: URL) { record(.openURL(url)) }
    public func showMessage(_ text: String) { record(.message(text)) }
    public func confetti(color: Int32, x: Float, y: Float) { record(.confetti(color)) }
    public func haptic() { record(.haptic) }
    public func openNotificationSettings() { record(.notificationSettings) }
    public func pickFolder(_ done: @escaping (PickedFolder?) -> Void) {
        record(.pickFolder)
        done(folderToPick)
    }
}

/// `UNUserNotificationCenter` stand-in.
public final class FakeNotificationCenter: NotificationCenterClient {
    private let lock = NSLock()
    public private(set) var pending: [LocalNotification] = []
    public private(set) var delivered: [LocalNotification] = []
    public private(set) var categories: [NotificationCategorySpec] = []
    public private(set) var replacements = 0

    public init() {}

    public func replacePending(with notifications: [LocalNotification]) {
        lock.lock()
        defer { lock.unlock() }
        replacements += 1
        // As UNUserNotificationCenter: the newest request per identifier wins,
        // and the system holds at most 64.
        var byId: [String: LocalNotification] = [:]
        var order: [String] = []
        for n in notifications {
            if byId[n.identifier] == nil { order.append(n.identifier) }
            byId[n.identifier] = n
        }
        pending = Array(order.compactMap { byId[$0] }.prefix(64))
    }

    public func post(_ notification: LocalNotification) {
        lock.lock()
        defer { lock.unlock() }
        delivered.removeAll { $0.identifier == notification.identifier }
        delivered.append(notification)
    }

    public func removeDelivered(habit: String) {
        lock.lock()
        defer { lock.unlock() }
        delivered.removeAll { $0.userInfo[NotifyHandler.userInfoHabit] == habit }
    }

    public func setCategories(_ categories: [NotificationCategorySpec]) {
        lock.lock()
        defer { lock.unlock() }
        self.categories = categories
    }
}

public final class CountingReloader: WidgetReloader {
    private let lock = NSLock()
    private var count = 0

    public init() {}

    public var reloads: Int {
        lock.lock()
        defer { lock.unlock() }
        return count
    }

    public func reloadAll() {
        lock.lock()
        count += 1
        lock.unlock()
    }
}

/// An `HttpTransport` answering from a closure, recording every request.
public final class FakeTransport: HttpTransport {
    public typealias Responder = (URLRequest) -> Result<(HTTPURLResponse, Data), Error>

    private let lock = NSLock()
    private var recorded: [URLRequest] = []
    public var responder: Responder
    /// Called (on the sending thread) before the response, e.g. to check
    /// what was persisted by then.
    public var onSend: ((URLRequest) -> Void)?

    public init(_ responder: @escaping Responder) {
        self.responder = responder
    }

    public var requests: [URLRequest] {
        lock.lock()
        defer { lock.unlock() }
        return recorded
    }

    public func send(_ request: URLRequest, completion: @escaping (Result<(HTTPURLResponse, Data), Error>) -> Void) {
        lock.lock()
        recorded.append(request)
        lock.unlock()
        onSend?(request)
        completion(responder(request))
    }

    public static func response(_ url: URL, status: Int, json: String, headers: [String: String] = [:])
        -> Result<(HTTPURLResponse, Data), Error>
    {
        var all = headers
        all["Content-Type"] = "application/json"
        let response = HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1", headerFields: all)!
        return .success((response, Data(json.utf8)))
    }
}

/// The browser leg without a browser, as testkit's `NativeClient` does it:
/// GET the authorize URL without following redirects and hand back the
/// `Location` (dev-oidc answers a signed-in user with an immediate 302).
public final class DirectAuthorizeAuthenticator: NSObject, WebAuthenticator, URLSessionTaskDelegate {
    private lazy var session = URLSession(configuration: .ephemeral, delegate: self, delegateQueue: nil)
    public private(set) var calls = 0

    public override init() {}

    public func authenticate(
        url: URL, callbackScheme: String, ephemeral: Bool,
        completion: @escaping (Result<URL, WebAuthenticationError>) -> Void
    ) {
        calls += 1
        session.dataTask(with: url) { _, response, error in
            if let error { return completion(.failure(.failed("\(error)"))) }
            guard let http = response as? HTTPURLResponse, (300..<400).contains(http.statusCode),
                let location = http.value(forHTTPHeaderField: "Location"), let target = URL(string: location),
                target.scheme == callbackScheme
            else {
                return completion(.failure(.failed("no redirect to \(callbackScheme)")))
            }
            completion(.success(target))
        }.resume()
    }

    public func urlSession(
        _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void
    ) {
        completionHandler(nil)
    }
}

/// A unique temporary directory, removed by `remove()`.
public struct TempDir {
    public let url: URL

    public init() {
        url = FileManager.default.temporaryDirectory.appendingPathComponent("habits-ios-\(UUID().uuidString)")
        try? FileManager.default.createDirectory(at: url, withIntermediateDirectories: true)
    }

    public var path: String { url.path }

    public func remove() {
        try? FileManager.default.removeItem(at: url)
    }
}
