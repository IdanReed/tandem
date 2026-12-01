import Foundation
import HabitsFFI
@_exported import HabitsKit

/// HabitsKit's `CoreBridge` over habits-ffi (BoltFFI's generated `CoreFfi`).
public final class FfiBridge: CoreBridge {
    private var ffi: CoreFfi?

    /// Opens (or creates) the SQLite database at `databasePath`.
    public init(databasePath: String, processEffects: @escaping ([UInt8]) -> Void) {
        ffi = CoreFfi(shell: Shell(processEffects), dbPath: databasePath)
    }

    public func update(_ event: [UInt8]) {
        ffi?.update(event: Data(event))
    }

    public func resolve(_ id: UInt32, _ output: [UInt8]) {
        ffi?.resolve(effectId: id, output: Data(output))
    }

    public func view() -> [UInt8] {
        guard let ffi else { return [] }
        return [UInt8](ffi.view())
    }

    /// Releasing `CoreFfi` drops the Rust core, which flushes the store
    /// worker's queue and joins it before returning.
    public func close() {
        ffi = nil
    }

    /// `CruxShell`, called on Rust worker threads.
    private final class Shell: CruxShell {
        let sink: ([UInt8]) -> Void

        init(_ sink: @escaping ([UInt8]) -> Void) {
            self.sink = sink
        }

        func processEffects(bytes: Data) {
            sink([UInt8](bytes))
        }
    }
}

extension Core {
    /// A core over the real FFI, persisting to `environment.databasePath`.
    /// Send `AppEvent.start` next (`start(environment:systemDark:)`).
    public static func open(
        environment: AppEnvironment, executor: Executor = QueueExecutor.main, handlers: EffectHandlers
    ) -> Core {
        Core(executor: executor, handlers: handlers) { processEffects in
            FfiBridge(databasePath: environment.databasePath, processEffects: processEffects)
        }
    }

    public func start(environment: AppEnvironment, systemDark: Bool) {
        update(.app(.start(platform: environment.platformInfo(systemDark: systemDark))))
    }
}
