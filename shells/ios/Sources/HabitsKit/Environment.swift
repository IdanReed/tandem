import Foundation

/// Where the app keeps its files, and what `AppEvent.start` tells the core.
public struct AppEnvironment {
    /// The SQLite database (`DeviceStore`).
    public var databasePath: String
    /// `<files>/Backups`, CSV exports.
    public var filesDir: String
    /// Import copies, shared exports.
    public var cacheDir: String
    public var appVersion: String

    public init(databasePath: String, filesDir: String, cacheDir: String, appVersion: String) {
        self.databasePath = databasePath
        self.filesDir = filesDir
        self.cacheDir = cacheDir
        self.appVersion = appVersion
    }

    /// Application Support for the database and backups (backed up, not
    /// user-visible), Caches for the rest.
    public static func standard(appVersion: String) -> AppEnvironment {
        let fm = FileManager.default
        let support = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Habits", isDirectory: true)
        let caches = fm.urls(for: .cachesDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("Habits", isDirectory: true)
        try? fm.createDirectory(at: support, withIntermediateDirectories: true)
        try? fm.createDirectory(at: caches, withIntermediateDirectories: true)
        return AppEnvironment(
            databasePath: support.appendingPathComponent("habits.db").path,
            filesDir: support.path,
            cacheDir: caches.path,
            appVersion: appVersion)
    }

    public func platformInfo(
        systemDark: Bool, locale: Locale = .current, calendar: Calendar = .current
    ) -> PlatformInfo {
        PlatformInfo(
            kind: .ios,
            filesDir: filesDir,
            cacheDir: cacheDir,
            systemDark: systemDark,
            is24Hour: Self.uses24HourClock(locale),
            localeFirstWeekday: Int32(calendar.firstWeekday),
            appVersion: appVersion)
    }

    /// The locale's clock: its "j" skeleton has no AM/PM marker.
    public static func uses24HourClock(_ locale: Locale) -> Bool {
        let format = DateFormatter.dateFormat(fromTemplate: "j", options: 0, locale: locale) ?? ""
        return !format.contains("a")
    }
}

/// A background sync (`BGAppRefreshTask`): ask the core to sync, then wait
/// until the round ends. Finishes `true` when the core reports idle (or
/// stays signed out: nothing to do), `false` on an error, offline or the
/// timeout.
///
/// On a cold background launch the core drops `SyncRequested` until it has
/// loaded, then loads the account and, if signed in, syncs by itself; the
/// view can't tell "signed out" from "account not loaded yet", so signed out
/// counts only once it has held for `settle` seconds (docs/ios.md, "Core
/// gaps").
public final class BackgroundSync {
    private let core: Core
    private var token: ObserverToken?
    private var completion: ((Bool) -> Void)?
    private var sawSyncing = false
    private var requestedWhileLoaded = false
    private var settling = false
    private var settle: TimeInterval = 2

    public init(core: Core) {
        self.core = core
    }

    /// On the core's executor.
    public func run(
        timeout: TimeInterval = 25, settle: TimeInterval = 2, completion: @escaping (Bool) -> Void
    ) {
        self.completion = completion
        self.settle = settle
        token = core.observe { [weak self] view in self?.check(view) }
        core.refreshView()
        if !core.view.loading {
            requestedWhileLoaded = true
            core.update(.app(.syncRequested))
            core.refreshView()
        }
        check(core.view)
        core.executor.asyncAfter(milliseconds: UInt64(timeout * 1000)) { [weak self] in self?.finish(false) }
    }

    /// Ends the wait (the system's expiration handler).
    public func cancel() {
        finish(false)
    }

    private func check(_ view: ViewModel) {
        guard completion != nil, !view.loading else { return }
        switch view.sync.state {
        case .signedOut:
            guard !sawSyncing else { return finish(true) }
            guard !settling else { return }
            settling = true
            core.executor.asyncAfter(milliseconds: UInt64(settle * 1000)) { [weak self] in
                guard let self else { return }
                self.settling = false
                if !self.sawSyncing && self.core.currentView().sync.state == .signedOut { self.finish(true) }
            }
        case .syncing:
            sawSyncing = true
        case .idle:
            if sawSyncing {
                finish(true)
            } else if !requestedWhileLoaded {
                // Loaded since `run`; the request sent then was dropped. The
                // core renders the round it starts.
                requestedWhileLoaded = true
                core.executor.async { [weak self] in self?.core.update(.app(.syncRequested)) }
            }
        case .offline, .error:
            if sawSyncing { finish(false) }
        }
    }

    private func finish(_ success: Bool) {
        guard let completion else { return }
        self.completion = nil
        token?.cancel()
        token = nil
        completion(success)
    }
}
