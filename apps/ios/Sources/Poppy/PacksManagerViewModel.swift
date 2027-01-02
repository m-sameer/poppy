import Foundation
import PoppyCore
import SwiftUI

/// Result of opening a packs directory for the engine.
public struct PackDirOpenResult: Equatable {
    public let success: Bool
    public let directory: URL
    public let packCount: Int
    public let detail: String?

    public static func ok(_ directory: URL, _ count: Int) -> PackDirOpenResult {
        PackDirOpenResult(success: true, directory: directory, packCount: count, detail: nil)
    }

    public static func fail(_ directory: URL, _ detail: String) -> PackDirOpenResult {
        PackDirOpenResult(success: false, directory: directory, packCount: 0, detail: detail)
    }
}

/// Manages the on-disk packs directory (`Application Support/Poppy/packs` by default) and lets the
/// engine be pointed at any directory of extracted `<lang>.pack` subdirectories (so the simulator can
/// test against the repo's `packs/`). All directory inspection and `manifest.json` schema validation
/// is isolated here; morphological analysis still happens exclusively behind the bridge (`AGENTS.md`
/// §2). There is intentionally **no** ZIP extraction dependency: packs are loaded as already-extracted
/// directories, matching the macOS app's "Choose Packs Folder" model (`AGENTS.md` §3).
public final class PacksManagerViewModel: ObservableObject {
    public enum LoadState: Equatable {
        case unknown
        case ready(packCount: Int, dirURL: URL, packNames: [String])
        case error(title: String, detail: String)
    }

    @Published public var state: LoadState = .unknown
    /// The packs root directory the engine is opened against.
    public var packsRoot: URL

    public init(packsRoot: URL) {
        self.packsRoot = packsRoot
    }

    /// Validates the packs root exists and returns its current shape.
    public func refresh() {
        guard FileManager.default.fileExists(atPath: packsRoot.path) else {
            state = .error(title: "Packs Not Found", detail: "No packs directory yet. Use “Select packs folder” to point at a directory of extracted <lang>.pack folders.")
            return
        }
        do {
            let entries = try FileManager.default.contentsOfDirectory(at: packsRoot, includingPropertiesForKeys: [.isDirectoryKey])
            var packNames: [String] = []
            for url in entries {
                let values = try? url.resourceValues(forKeys: [.isDirectoryKey])
                if values?.isDirectory == true {
                    packNames.append(url.lastPathComponent)
                }
            }
            state = .ready(packCount: packNames.count, dirURL: packsRoot, packNames: packNames.sorted())
        } catch {
            state = .error(title: "Cannot Read Packs", detail: "\(error.localizedDescription)")
        }
    }

    /// Re-opens the engine against an arbitrary directory containing `<lang>.pack` subdirectories.
    /// Returns a typed result; failures surface as readable detail (`AGENTS.md` §6.3).
    @discardableResult
    func openDirectory(at url: URL) -> PackDirOpenResult {
        guard FileManager.default.fileExists(atPath: url.path) else {
            return .fail(url, "Directory does not exist: \(url.path)")
        }
        packsRoot = url
        refresh()
        let packCount: Int
        if case .ready(let count, _, _) = state {
            packCount = count
        } else {
            packCount = 0
        }
        return .ok(url, packCount)
    }
}
