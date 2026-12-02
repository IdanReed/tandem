import Foundation

/// The app's UI services the `Platform` effect drives (SwiftUI state and
/// UIKit calls in `HabitsApp`; a recorder in tests).
public protocol PlatformUI: AnyObject {
    /// Show the document picker; its result comes back as
    /// `ImportEvent.filePicked` (see `ImportedFile.copy`).
    func pickFile(mimeTypes: [String])
    /// The share sheet, which also offers "Save to Files".
    func shareFile(path: String, mimeType: String)
    func openURL(_ url: URL)
    func showMessage(_ text: String)
    /// Confetti from window point (x, y) in palette colour `color`. The UI
    /// skips it when the system asks for reduced motion (upstream skips it
    /// when the animator scale is 0).
    func confetti(color: Int32, x: Float, y: Float)
    func haptic()
    func openNotificationSettings()
    /// The folder picker for the public backup folder: call `done` once,
    /// with the picked folder's token (one `FolderAccess` understands) and
    /// label, or `nil` when cancelled.
    func pickFolder(_ done: @escaping (PickedFolder?) -> Void)
}

/// `Platform`. Most operations are fire-and-forget and never resolved; the
/// public backup folder's four are requests, answered through `resolve`
/// (once, on any thread). Folder I/O runs on `queue`, in arrival order.
public struct PlatformHandler {
    public let ui: PlatformUI
    public let folders: BackupFolder
    private let queue: DispatchQueue

    public init(ui: PlatformUI, folders: FolderAccess, queue: DispatchQueue = DispatchQueue(label: "habits.folders")) {
        self.ui = ui
        self.folders = BackupFolder(access: folders)
        self.queue = queue
    }

    public func handle(_ operation: PlatformOperation, resolve: @escaping (PlatformResult) -> Void) {
        switch operation {
        case .pickFile(let mimeTypes):
            ui.pickFile(mimeTypes: mimeTypes)
        case .shareFile(let path, let mimeType):
            ui.shareFile(path: path, mimeType: mimeType)
        case .openUrl(let url):
            if let url = URL(string: url) { ui.openURL(url) }
        case .showMessage(let text):
            ui.showMessage(text)
        case .confetti(let color, let x, let y):
            ui.confetti(color: color, x: x, y: y)
        case .haptic:
            ui.haptic()
        case .openNotificationSettings:
            ui.openNotificationSettings()
        case .pickFolder:
            ui.pickFolder { resolve(.picked(folder: $0)) }
        case .listFolder(let folder):
            let folders = self.folders
            queue.async { resolve(folders.list(folder)) }
        case .writeToFolder(let folder, let sourcePath, let name, _):
            let folders = self.folders
            queue.async { resolve(folders.write(folder, sourcePath: sourcePath, name: name)) }
        case .deleteFromFolder(let folder, let names):
            let folders = self.folders
            queue.async { resolve(folders.delete(folder, names: names)) }
        }
    }
}

public enum ImportedFile {
    /// Copies a picked file (a security-scoped URL the picker hands out) into
    /// `<cacheDir>/Import/`, where the core's importer can read it; the core
    /// deletes it after the import. Returns the copy's path.
    public static func copy(_ source: URL, toCacheDir cacheDir: String) throws -> String {
        let directory = URL(fileURLWithPath: cacheDir, isDirectory: true).appendingPathComponent("Import")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        let name = source.lastPathComponent.isEmpty ? "import.db" : source.lastPathComponent
        let target = directory.appendingPathComponent(UUID().uuidString + "-" + name)
        try FileManager.default.copyItem(at: source, to: target)
        return target.path
    }
}
