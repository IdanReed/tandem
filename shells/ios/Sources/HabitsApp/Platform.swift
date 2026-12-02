// iOS implementations of HabitsKit's handler protocols. Each is a thin
// adapter: the decisions (what to schedule, when to refresh, what a
// response means) are made in the core or in Linux-tested HabitsKit code.
#if os(iOS)
import AuthenticationServices
import BackgroundTasks
import HabitsCore
import HabitsKit
import Security
import UIKit
import UserNotifications
import WidgetKit

// MARK: Keychain

/// The session in the Keychain, readable after the first unlock so a
/// background refresh can sync.
final class KeychainStore: SecureStore {
    private let service = "com.idanreed.tandem.auth"
    private let account = "session"

    private var query: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: account]
    }

    func read() throws -> Data? {
        var q = query
        q[kSecReturnData as String] = true
        q[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: AnyObject?
        let status = SecItemCopyMatching(q as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess else { throw KeychainError(status: status) }
        return result as? Data
    }

    func write(_ data: Data) throws {
        let update: [String: Any] = [kSecValueData as String: data]
        let status = SecItemUpdate(query as CFDictionary, update as CFDictionary)
        if status == errSecItemNotFound {
            var add = query
            add[kSecValueData as String] = data
            add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            let added = SecItemAdd(add as CFDictionary, nil)
            guard added == errSecSuccess else { throw KeychainError(status: added) }
        } else if status != errSecSuccess {
            throw KeychainError(status: status)
        }
    }

    func delete() throws {
        let status = SecItemDelete(query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw KeychainError(status: status) }
    }
}

struct KeychainError: Error, CustomStringConvertible {
    let status: OSStatus
    var description: String { "Keychain error \(status)" }
}

// MARK: Browser sign-in

/// `ASWebAuthenticationSession`: the browser leg of Authorization Code + PKCE.
final class WebAuthenticationSessionAuthenticator: NSObject, WebAuthenticator,
    ASWebAuthenticationPresentationContextProviding
{
    private var session: ASWebAuthenticationSession?

    func authenticate(
        url: URL, callbackScheme: String, ephemeral: Bool,
        completion: @escaping (Result<URL, WebAuthenticationError>) -> Void
    ) {
        DispatchQueue.main.async {
            let session = ASWebAuthenticationSession(url: url, callbackURLScheme: callbackScheme) {
                [weak self] callback, error in
                self?.session = nil
                if let callback {
                    completion(.success(callback))
                } else if let error = error as? ASWebAuthenticationSessionError, error.code == .canceledLogin {
                    completion(.failure(.cancelled))
                } else {
                    completion(.failure(.failed(error?.localizedDescription ?? "Sign-in failed")))
                }
            }
            session.presentationContextProvider = self
            session.prefersEphemeralWebBrowserSession = ephemeral
            self.session = session
            if !session.start() {
                self.session = nil
                completion(.failure(.failed("Couldn't open the sign-in page")))
            }
        }
    }

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.flatMap(\.windows).first { $0.isKeyWindow } ?? ASPresentationAnchor()
    }
}

// MARK: Notifications

/// `UNUserNotificationCenter`, and its delegate for responses.
final class UserNotifications: NSObject, NotificationCenterClient, UNUserNotificationCenterDelegate {
    private let center = UNUserNotificationCenter.current()
    private var askedForPermission = false
    /// A response turned into events; call the closure when done.
    var onResponse: ((NotificationResponse, @escaping () -> Void) -> Void)?

    func replacePending(with notifications: [LocalNotification]) {
        if !notifications.isEmpty { askPermissionOnce() }
        center.removeAllPendingNotificationRequests()
        for notification in notifications {
            center.add(request(notification))
        }
    }

    func post(_ notification: LocalNotification) {
        askPermissionOnce()
        center.add(request(notification))
    }

    func removeDelivered(habit: String) {
        center.removePendingNotificationRequests(withIdentifiers: [NotifyHandler.shownIdentifier(habit)])
        center.getDeliveredNotifications { [center] delivered in
            let ids = delivered
                .filter { $0.request.content.userInfo[NotifyHandler.userInfoHabit] as? String == habit }
                .map(\.request.identifier)
            center.removeDeliveredNotifications(withIdentifiers: ids)
        }
    }

    func setCategories(_ categories: [NotificationCategorySpec]) {
        center.setNotificationCategories(Set(categories.map { spec in
            let actions: [UNNotificationAction] = spec.actions.map { action in
                let options: UNNotificationActionOptions = action.foreground ? [.foreground] : []
                if action.textInput {
                    return UNTextInputNotificationAction(
                        identifier: action.identifier, title: action.title, options: options,
                        textInputButtonTitle: action.title, textInputPlaceholder: "")
                }
                return UNNotificationAction(identifier: action.identifier, title: action.title, options: options)
            }
            // customDismissAction: swiping one away reaches the core (Dismissed).
            return UNNotificationCategory(
                identifier: spec.identifier, actions: actions, intentIdentifiers: [], options: [.customDismissAction])
        }))
    }

    private func askPermissionOnce() {
        guard !askedForPermission else { return }
        askedForPermission = true
        center.requestAuthorization(options: [.alert, .sound, .badge]) { _, _ in }
    }

    private func request(_ n: LocalNotification) -> UNNotificationRequest {
        let content = UNMutableNotificationContent()
        content.title = n.title
        content.body = n.body
        content.categoryIdentifier = n.categoryIdentifier
        content.threadIdentifier = n.threadIdentifier
        content.userInfo = n.userInfo
        content.sound = .default
        let trigger = n.trigger.dateComponents.map {
            UNCalendarNotificationTrigger(dateMatching: $0, repeats: n.trigger.repeats)
        }
        return UNNotificationRequest(identifier: n.identifier, content: content, trigger: trigger)
    }

    // The core planned this notification: show it in the foreground too.
    func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        completionHandler([.banner, .list, .sound])
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        let text = (response as? UNTextInputNotificationResponse)?.userText
        guard let mapped = NotificationResponse.from(
            actionIdentifier: response.actionIdentifier,
            userInfo: response.notification.request.content.userInfo,
            text: text,
            deliveredAt: response.notification.date)
        else { return completionHandler() }
        DispatchQueue.main.async {
            guard let onResponse = self.onResponse else { return completionHandler() }
            onResponse(mapped, completionHandler)
        }
    }
}

// MARK: Public backup folder

/// The public backup folder's token is a bookmark of the folder the
/// document picker returned (base64). iOS bookmarks of picker URLs carry
/// their security scope, so the app can reach the folder again after a
/// relaunch; access is held only while a request runs.
struct BookmarkFolders: FolderAccess {
    struct InvalidToken: Error {}

    /// The token and label for a folder the picker returned.
    static func picked(_ url: URL) throws -> PickedFolder {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let bookmark = try url.bookmarkData(options: [], includingResourceValuesForKeys: nil, relativeTo: nil)
        return PickedFolder(token: bookmark.base64EncodedString(), label: url.lastPathComponent)
    }

    func access<T>(_ token: String, _ body: (URL) throws -> T) throws -> T {
        guard let bookmark = Data(base64Encoded: token) else { throw InvalidToken() }
        // A stale bookmark still resolves; the next pick replaces it.
        var stale = false
        let url = try URL(resolvingBookmarkData: bookmark, options: [], relativeTo: nil, bookmarkDataIsStale: &stale)
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        return try body(url)
    }
}

// MARK: Widgets

struct WidgetCenterReloader: WidgetReloader {
    func reloadAll() {
        WidgetCenter.shared.reloadAllTimelines()
    }
}

// MARK: Background refresh

/// `BGAppRefreshTask` sync: the system wakes the app now and then; the core
/// syncs (if signed in) and the task ends when the round does.
enum BackgroundRefresh {
    static let identifier = "com.idanreed.tandem.sync"

    /// From `application(_:didFinishLaunchingWithOptions:)`.
    static func register(_ model: AppModel) {
        BGTaskScheduler.shared.register(forTaskWithIdentifier: identifier, using: .main) { task in
            guard let task = task as? BGAppRefreshTask else { return task.setTaskCompleted(success: false) }
            run(task, model)
        }
    }

    /// When the app goes to the background, and after each refresh.
    static func schedule() {
        let request = BGAppRefreshTaskRequest(identifier: identifier)
        request.earliestBeginDate = Date(timeIntervalSinceNow: 15 * 60)
        try? BGTaskScheduler.shared.submit(request)
    }

    private static func run(_ task: BGAppRefreshTask, _ model: AppModel) {
        schedule()
        let sync = BackgroundSync(core: model.core)
        task.expirationHandler = { sync.cancel() }
        sync.run { success in task.setTaskCompleted(success: success) }
    }
}

final class AppDelegate: NSObject, UIApplicationDelegate {
    func application(
        _ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil
    ) -> Bool {
        let model = AppModel.shared
        UNUserNotificationCenter.current().delegate = model.notifications
        BackgroundRefresh.register(model)
        return true
    }
}
#endif
