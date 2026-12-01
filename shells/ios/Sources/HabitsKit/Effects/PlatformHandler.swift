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
}

/// `Platform`: fire-and-forget, so nothing is resolved.
public struct PlatformHandler {
    public let ui: PlatformUI

    public init(ui: PlatformUI) {
        self.ui = ui
    }

    public func handle(_ operation: PlatformOperation) {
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
