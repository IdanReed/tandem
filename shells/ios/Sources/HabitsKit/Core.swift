import Foundation

#if canImport(Combine)
import Combine
#endif

/// What the shell's `Core` drives: habits-ffi's `CoreFfi` in the app
/// (`HabitsCore.FfiBridge`), a fake in unit tests. Bytes are bincode.
public protocol CoreBridge: AnyObject {
    /// Send an `Event`.
    func update(_ event: [UInt8])
    /// Answer the request `id` with its operation's output.
    func resolve(_ id: UInt32, _ output: [UInt8])
    /// The current `ViewModel`.
    func view() -> [UInt8]
    /// Drop the Rust core; it finishes pending writes first.
    func close()
}

/// Where the shell runs its work: the main queue in the app, a private
/// serial queue in tests. Every `Core` method must run on it.
public protocol Executor: AnyObject {
    func async(_ work: @escaping () -> Void)
    func asyncAfter(milliseconds: UInt64, _ work: @escaping () -> Void)
}

public final class QueueExecutor: Executor {
    public let queue: DispatchQueue

    public init(queue: DispatchQueue) {
        self.queue = queue
    }

    public static let main = QueueExecutor(queue: .main)

    public func async(_ work: @escaping () -> Void) {
        queue.async(execute: work)
    }

    public func asyncAfter(milliseconds: UInt64, _ work: @escaping () -> Void) {
        let delay = DispatchTimeInterval.milliseconds(Int(min(milliseconds, UInt64(Int32.max))))
        queue.asyncAfter(deadline: .now() + delay, execute: work)
    }
}

/// The effect handlers the shell performs (docs/core.md, "Effects the shell
/// performs"). `Store` and `Io` never get here: Rust handles them.
public struct EffectHandlers {
    public var time: TimeHandler
    public var http: HttpHandler
    public var auth: AuthHandler
    public var notify: NotifyHandler
    public var platform: PlatformHandler
    public var widgets: WidgetsHandler

    public init(
        time: TimeHandler, http: HttpHandler, auth: AuthHandler, notify: NotifyHandler,
        platform: PlatformHandler, widgets: WidgetsHandler
    ) {
        self.time = time
        self.http = http
        self.auth = auth
        self.notify = notify
        self.platform = platform
        self.widgets = widgets
    }
}

/// The shell's side of the Crux bridge: sends events, performs the effects
/// the core hands back and keeps the current `ViewModel`.
///
/// No behaviour lives here. Effects arrive through `CruxShell` on Rust
/// worker threads and hop to the executor; every request in a batch is
/// handled in order, and handlers that persist (Auth `Store`) do so before
/// the next request in the batch starts. Outputs are resolved on the
/// executor. Fire-and-forget operations (Render, Notify, Widgets, and
/// Platform's other than the public backup folder's) are never resolved.
public final class Core {
    public private(set) var view: ViewModel {
        willSet { willChange() }
        didSet { observers.forEach { $0.value(view) } }
    }

    public let executor: Executor
    private let handlers: EffectHandlers
    private var bridge: CoreBridge!
    private var closed = false
    private var observers: [UUID: (ViewModel) -> Void] = [:]

    /// `makeBridge` gets the callback for `CruxShell.process_effects`; it may
    /// be called on any thread.
    public init(
        executor: Executor,
        handlers: EffectHandlers,
        makeBridge: (_ processEffects: @escaping ([UInt8]) -> Void) -> CoreBridge
    ) {
        self.executor = executor
        self.handlers = handlers
        let inbox = EffectInbox(executor: executor)
        let bridge = makeBridge { bytes in inbox.receive(bytes) }
        self.view = (try? ViewModel.fromBincode(bridge.view())) ?? .placeholder
        self.bridge = bridge
        inbox.core = self
    }

    /// Send an event to the core.
    public func update(_ event: Event) {
        guard !closed else { return }
        bridge.update(event.bincode())
    }

    /// The core's view right now, without waiting for its next Render.
    public func currentView() -> ViewModel {
        (try? ViewModel.fromBincode(bridge.view())) ?? view
    }

    /// Re-read the view (as on Render).
    public func refreshView() {
        guard !closed else { return }
        view = currentView()
    }

    /// Called with every new view until the token is cancelled.
    @discardableResult
    public func observe(_ observer: @escaping (ViewModel) -> Void) -> ObserverToken {
        let id = UUID()
        observers[id] = observer
        return ObserverToken { [weak self] in self?.observers[id] = nil }
    }

    /// Frees the Rust core, which finishes pending writes before returning.
    public func close() {
        guard !closed else { return }
        closed = true
        bridge.close()
    }

    public var isClosed: Bool { closed }

    // MARK: effects

    fileprivate func handle(_ bytes: [UInt8]) {
        guard !closed else { return }
        let requests: [Request]
        do {
            requests = try Requests.fromBincode(bytes).value
        } catch {
            assertionFailure("undecodable effect batch: \(error)")
            return
        }
        var render = false
        for request in requests {
            let id = request.id
            switch request.effect {
            case .render:
                render = true
            case .time(let operation):
                handlers.time.handle(operation, executor: executor) { [weak self] in self?.resolve(id, $0) }
            case .http(let operation):
                handlers.http.perform(operation) { [weak self] in self?.resolve(id, $0) }
            case .auth(let operation):
                handlers.auth.handle(operation) { [weak self] in self?.resolve(id, $0) }
            case .notify(let operation):
                handlers.notify.handle(operation)
            case .platform(let operation):
                handlers.platform.handle(operation) { [weak self] in self?.resolve(id, $0) }
            case .widgets(let operation):
                handlers.widgets.handle(operation)
            }
        }
        if render { refreshView() }
    }

    /// Resolves on the executor, whatever thread the handler finished on.
    private func resolve<Output: WireType>(_ id: UInt32, _ output: Output) {
        let bytes = output.bincode()
        executor.async { [weak self] in
            guard let self, !self.closed else { return }
            self.bridge.resolve(id, bytes)
        }
    }
}

public final class ObserverToken {
    private let cancelAction: () -> Void

    init(_ cancel: @escaping () -> Void) {
        cancelAction = cancel
    }

    public func cancel() {
        cancelAction()
    }
}

/// Receives `process_effects` on Rust threads and hops to the executor.
private final class EffectInbox {
    weak var core: Core?
    let executor: Executor

    init(executor: Executor) {
        self.executor = executor
    }

    func receive(_ bytes: [UInt8]) {
        executor.async { [weak self] in self?.core?.handle(bytes) }
    }
}

#if canImport(Combine)
extension Core: ObservableObject {
    fileprivate func willChange() {
        objectWillChange.send()
    }
}
#else
extension Core {
    fileprivate func willChange() {}
}
#endif

extension ViewModel {
    /// Shown only if the core's first view can't be decoded (a codegen
    /// mismatch); the first Render replaces it.
    public static let placeholder = ViewModel(
        loading: true,
        theme: ThemeVm(dark: false, pureBlack: false),
        stack: [.list],
        backExitsApp: true,
        list: ListVm(
            title: "", days: [], reverseDays: false, rows: [], empty: nil, canReorder: false,
            selection: nil,
            menu: ListMenuVm(
                sort: [], hideArchived: CheckItemVm(label: "", checked: false),
                hideCompleted: CheckItemVm(label: "", checked: false),
                nightMode: CheckItemVm(label: "", checked: false), filterLabel: "", sortLabel: "", searchLabel: "",
                settingsLabel: "", helpLabel: "", aboutLabel: "", reorderLabel: "", reorderDoneLabel: ""),
            search: nil, hint: nil, addLabel: ""),
        detail: nil, historyEditor: nil, edit: nil, settings: nil, intro: nil, about: nil,
        widgetConfig: nil, dialog: nil,
        sync: SyncVm(
            state: .loading, label: "", pending: 0, pendingLabel: nil, error: nil, signedIn: false, account: nil)
    )
}
