// The app's composition root: the Core over the real FFI, the iOS
// implementations of HabitsKit's handler protocols, and the UI state the
// Platform effect drives (toast, share sheet, file picker, confetti).
// SwiftUI/UIKit code: compiles only against the Darwin SDK (empty on Linux).
#if os(iOS)
import Combine
import HabitsCore
import HabitsKit
import SwiftUI
import UIKit

final class AppModel: ObservableObject, PlatformUI {
    /// One per process: the SwiftUI app and the app delegate (background
    /// refresh, notification responses) share it.
    static let shared = AppModel()

    let environment: AppEnvironment
    let core: Core
    let notifications: UserNotifications
    private var lastSystemDark: Bool

    // Platform effect state, shown by RootView.
    @Published var toast: Toast?
    @Published var share: ShareItem?
    @Published var pickingFile = false
    @Published var pickingFolder = false
    @Published var confetti: ConfettiBurst?
    /// The folder pick's answer, while the picker is up.
    private var folderPickDone: ((PickedFolder?) -> Void)?

    private init() {
        let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "0"
        environment = AppEnvironment.standard(appVersion: version, debugBuild: AppModel.debugBuild)
        notifications = UserNotifications()
        lastSystemDark = AppModel.systemIsDark()

        let transport = URLSessionTransport()
        let platform = PlatformProxy()
        let widgetStore = FileManager.default
            .containerURL(forSecurityApplicationGroupIdentifier: AppGroup.current)
            .map(WidgetStore.init(container:))
        let handlers = EffectHandlers(
            time: TimeHandler(),
            http: HttpHandler(transport: transport, allowInsecure: AppModel.debugBuild),
            auth: AuthHandler(
                store: KeychainStore(), browser: WebAuthenticationSessionAuthenticator(), transport: transport,
                config: AppModel.authConfig),
            notify: NotifyHandler(center: notifications),
            platform: PlatformHandler(ui: platform, folders: BookmarkFolders()),
            widgets: WidgetsHandler(store: widgetStore, reloader: WidgetCenterReloader()))
        core = Core.open(environment: environment, executor: QueueExecutor.main, handlers: handlers)
        platform.target = self
        notifications.onResponse = { [weak self] response, done in
            guard let self else { return done() }
            self.core.handle(response)
            // Background actions (Yes/No/Enter) persist on Rust's store
            // worker; give it a moment before the system suspends us.
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.0, execute: done)
        }
        core.start(environment: environment, systemDark: lastSystemDark)
    }

    /// A debug build (`xtool dev build --configuration debug`): the core
    /// offers the sign-in server setting and takes an http sync server, and
    /// the handlers send plain HTTP (dev-oidc, a local habits-server; only
    /// the debug Info.plist lets ATS through, to local addresses). Release
    /// builds are https only, in the core and in every handler.
    static var debugBuild: Bool {
        #if DEBUG
        return true
        #else
        return false
        #endif
    }

    /// Debug builds may sign in to dev-oidc over plain HTTP; its issuer is
    /// set in the debug build's Settings (the core's sign-in server). Release
    /// builds accept https issuers only.
    static var authConfig: AuthConfig {
        AuthConfig(allowInsecureIssuer: debugBuild)
    }

    static func systemIsDark() -> Bool {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        let style = scene?.screen.traitCollection.userInterfaceStyle ?? UITraitCollection.current.userInterfaceStyle
        return style == .dark
    }

    // MARK: lifecycle

    /// The scene became active (upstream `onResume`).
    func foreground() {
        let dark = AppModel.systemIsDark()
        if dark != lastSystemDark {
            lastSystemDark = dark
            core.update(.app(.systemThemeChanged(dark: dark)))
        }
        core.update(.app(.foreground))
    }

    func open(_ url: URL) {
        if let link = DeepLink(url: url) { core.update(link.event) }
    }

    func send(_ event: Event) {
        core.update(event)
    }

    // MARK: PlatformUI

    func pickFile(mimeTypes: [String]) {
        pickingFile = true
    }

    /// The document picker's answer: copy the file where the core's
    /// importer can read it.
    func filePicked(_ url: URL?) {
        guard let url else { return send(.importData(.filePicked(path: nil))) }
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        do {
            send(.importData(.filePicked(path: try ImportedFile.copy(url, toCacheDir: environment.cacheDir))))
        } catch {
            send(.importData(.filePicked(path: nil)))
            showMessage(error.localizedDescription)
        }
    }

    func shareFile(path: String, mimeType: String) {
        share = ShareItem(url: URL(fileURLWithPath: path))
    }

    func pickFolder(_ done: @escaping (PickedFolder?) -> Void) {
        folderPickDone?(nil)
        folderPickDone = done
        pickingFolder = true
    }

    /// The folder picker's answer: a bookmark of the folder, kept by the
    /// core as the public backup folder.
    func folderPicked(_ url: URL?) {
        let done = folderPickDone
        folderPickDone = nil
        guard let url else { done?(nil); return }
        do {
            done?(try BookmarkFolders.picked(url))
        } catch {
            done?(nil)
            showMessage(error.localizedDescription)
        }
    }

    func openURL(_ url: URL) {
        UIApplication.shared.open(url)
    }

    func showMessage(_ text: String) {
        let toast = Toast(text: text)
        self.toast = toast
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.5) { [weak self] in
            if self?.toast?.id == toast.id { self?.toast = nil }
        }
    }

    func confetti(color: Int32, x: Float, y: Float) {
        guard !UIAccessibility.isReduceMotionEnabled else { return }
        confetti = ConfettiBurst(color: color, origin: CGPoint(x: CGFloat(x), y: CGFloat(y)))
    }

    func haptic() {
        UIImpactFeedbackGenerator(style: .light).impactOccurred()
    }

    func openNotificationSettings() {
        if let url = URL(string: UIApplication.openNotificationSettingsURLString) {
            UIApplication.shared.open(url)
        }
    }
}

/// Lets the handlers be built before `AppModel` exists.
private final class PlatformProxy: PlatformUI {
    weak var target: AppModel?

    func pickFile(mimeTypes: [String]) { target?.pickFile(mimeTypes: mimeTypes) }
    func shareFile(path: String, mimeType: String) { target?.shareFile(path: path, mimeType: mimeType) }
    func openURL(_ url: URL) { target?.openURL(url) }
    func showMessage(_ text: String) { target?.showMessage(text) }
    func confetti(color: Int32, x: Float, y: Float) { target?.confetti(color: color, x: x, y: y) }
    func haptic() { target?.haptic() }
    func openNotificationSettings() { target?.openNotificationSettings() }
    func pickFolder(_ done: @escaping (PickedFolder?) -> Void) {
        guard let target else { return done(nil) }
        target.pickFolder(done)
    }
}

struct Toast: Identifiable, Equatable {
    let id = UUID()
    let text: String
}

struct ShareItem: Identifiable {
    let id = UUID()
    let url: URL
}

struct ConfettiBurst: Identifiable, Equatable {
    let id = UUID()
    let createdAt = Date()
    let color: Int32
    let origin: CGPoint
}
#endif
