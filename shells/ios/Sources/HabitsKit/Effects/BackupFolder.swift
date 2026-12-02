import Foundation

/// Where a public backup folder's token leads (`PlatformOperation.pickFolder`
/// answers with the token; the core keeps it and hands it back). The app's
/// is `BookmarkFolders` in HabitsApp: the token is a security-scoped
/// bookmark. Tests use `PathFolderAccess`.
public protocol FolderAccess {
    /// Runs `body` with the folder's URL, readable and writable while it runs.
    func access<T>(_ token: String, _ body: (URL) throws -> T) throws -> T
}

/// A token that is the folder's path: no permission to hold (tests).
public struct PathFolderAccess: FolderAccess {
    public init() {}

    public func access<T>(_ token: String, _ body: (URL) throws -> T) throws -> T {
        try body(URL(fileURLWithPath: token, isDirectory: true))
    }
}

/// The folder requests of the `Platform` effect (`listFolder`,
/// `writeToFolder`, `deleteFromFolder`) over `FileManager`. What to keep and
/// what to write is the core's (upstream `AutoBackup.runInPublicDir`); this
/// only lists, copies and deletes.
public struct BackupFolder {
    public let access: FolderAccess

    public init(access: FolderAccess) {
        self.access = access
    }

    /// The folder's regular files with their modification times.
    public func list(_ token: String) -> PlatformResult {
        answer {
            try access.access(token) { folder in
                let manager = FileManager.default
                let files = try manager.contentsOfDirectory(atPath: folder.path).sorted().compactMap {
                    name -> FolderFile? in
                    let attributes = try manager.attributesOfItem(atPath: folder.appendingPathComponent(name).path)
                    guard attributes[.type] as? FileAttributeType == .typeRegular else { return nil }
                    let modified = attributes[.modificationDate] as? Date ?? Date(timeIntervalSince1970: 0)
                    return FolderFile(name: name, modifiedMs: Int64((modified.timeIntervalSince1970 * 1000).rounded()))
                }
                return .files(files: files)
            }
        }
    }

    /// Copies `sourcePath` into the folder as `name`, replacing a file of
    /// that name.
    public func write(_ token: String, sourcePath: String, name: String) -> PlatformResult {
        answer {
            try access.access(token) { folder in
                let target = folder.appendingPathComponent(name)
                let manager = FileManager.default
                if manager.fileExists(atPath: target.path) {
                    try manager.removeItem(at: target)
                }
                try manager.copyItem(at: URL(fileURLWithPath: sourcePath), to: target)
                return .done
            }
        }
    }

    /// Deletes the named files; a missing one is not an error.
    public func delete(_ token: String, names: [String]) -> PlatformResult {
        answer {
            try access.access(token) { folder in
                let manager = FileManager.default
                for name in names {
                    let path = folder.appendingPathComponent(name).path
                    if manager.fileExists(atPath: path) {
                        try manager.removeItem(atPath: path)
                    }
                }
                return .done
            }
        }
    }

    private func answer(_ work: () throws -> PlatformResult) -> PlatformResult {
        do {
            return try work()
        } catch {
            return .failed(message: "\(error)")
        }
    }
}
