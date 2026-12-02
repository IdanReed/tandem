import Foundation
import HabitsKit

#if canImport(FoundationNetworking)
import FoundationNetworking
#endif

/// A `CoreBridge` that records what the shell sends and lets a test play
/// the core: `emit` hands the shell an effect batch, from any thread.
public final class FakeBridge: CoreBridge {
    private let lock = NSLock()
    private var sentEvents: [Event] = []
    private var resolutions: [(UInt32, [UInt8])] = []
    private var currentView: ViewModel
    public private(set) var closed = false
    var processEffects: (([UInt8]) -> Void)?

    public init(view: ViewModel = .placeholder) {
        currentView = view
    }

    /// What `view()` returns; the shell re-reads it on Render.
    public var viewModel: ViewModel {
        get {
            lock.lock()
            defer { lock.unlock() }
            return currentView
        }
        set {
            lock.lock()
            currentView = newValue
            lock.unlock()
        }
    }

    public var events: [Event] {
        lock.lock()
        defer { lock.unlock() }
        return sentEvents
    }

    public var resolved: [(id: UInt32, output: [UInt8])] {
        lock.lock()
        defer { lock.unlock() }
        return resolutions.map { (id: $0.0, output: $0.1) }
    }

    /// Plays the core sending effects (the `CruxShell` callback).
    public func emit(_ requests: [Request]) {
        processEffects?(Requests(value: requests).bincode())
    }

    public func update(_ event: [UInt8]) {
        lock.lock()
        sentEvents.append(try! Event.fromBincode(event))
        lock.unlock()
    }

    public func resolve(_ id: UInt32, _ output: [UInt8]) {
        lock.lock()
        resolutions.append((id, output))
        lock.unlock()
    }

    public func view() -> [UInt8] {
        viewModel.bincode()
    }

    public func close() {
        closed = true
    }
}

/// A shell with every handler faked, around any bridge.
public final class TestShell {
    public let executor = TestExecutor()
    public let platform = RecordingPlatformUI()
    public let notifications = FakeNotificationCenter()
    public let reloader = CountingReloader()
    public let secureStore: InMemorySecureStore
    public let widgetsDir = TempDir()
    public let transport: HttpTransport
    public let browser: WebAuthenticator
    public let auth: AuthHandler
    public let clock: Clock
    public private(set) var core: Core!

    public init(
        transport: HttpTransport = URLSessionTransport(),
        browser: WebAuthenticator = DirectAuthorizeAuthenticator(),
        authConfig: AuthConfig = AuthConfig(),
        allowInsecureHttp: Bool = false,
        secureStore: InMemorySecureStore = InMemorySecureStore(),
        clock: Clock = SystemClock(),
        makeBridge: (@escaping ([UInt8]) -> Void) -> CoreBridge
    ) {
        self.transport = transport
        self.browser = browser
        self.secureStore = secureStore
        self.clock = clock
        auth = AuthHandler(store: secureStore, browser: browser, transport: transport, clock: clock, config: authConfig)
        let handlers = EffectHandlers(
            time: TimeHandler(clock: clock),
            http: HttpHandler(transport: transport, allowInsecure: allowInsecureHttp),
            auth: auth,
            notify: NotifyHandler(center: notifications),
            platform: PlatformHandler(ui: platform, folders: PathFolderAccess()),
            widgets: WidgetsHandler(store: WidgetStore(directory: widgetsDir.url), reloader: reloader))
        let executor = self.executor
        core = executor.sync { Core(executor: executor, handlers: handlers, makeBridge: makeBridge) }
    }

    public var widgetStore: WidgetStore { WidgetStore(directory: widgetsDir.url) }

    /// Sends an event on the executor.
    public func send(_ event: Event) {
        executor.sync { core.update(event) }
    }

    public var view: ViewModel {
        executor.sync { core.view }
    }

    @discardableResult
    public func wait(timeout: TimeInterval = 10, until condition: (ViewModel) -> Bool) -> Bool {
        executor.wait(timeout: timeout) { condition(core.view) }
    }

    public func close() {
        executor.sync { core.close() }
        widgetsDir.remove()
    }
}

extension ViewModel {
    /// The habit rows, in list order.
    public var habitRows: [HabitRowVm] {
        list.rows.compactMap { row in
            if case .habit(let habit) = row { return habit }
            return nil
        }
    }

    public func row(named name: String) -> HabitRowVm? {
        habitRows.first { $0.name == name }
    }
}

public func fakeBridgeShell(
    view: ViewModel = .placeholder, transport: HttpTransport = FakeTransport { _ in .failure(URLError(.notConnectedToInternet)) },
    browser: WebAuthenticator = DirectAuthorizeAuthenticator(), clock: Clock = SystemClock(),
    secureStore: InMemorySecureStore = InMemorySecureStore()
) -> (TestShell, FakeBridge) {
    let bridge = FakeBridge(view: view)
    let shell = TestShell(transport: transport, browser: browser, secureStore: secureStore, clock: clock) {
        processEffects in
        bridge.processEffects = processEffects
        return bridge
    }
    return (shell, bridge)
}
