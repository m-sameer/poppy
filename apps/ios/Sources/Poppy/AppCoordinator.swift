import Foundation
import SwiftUI
import PoppyCore
import PoppyBridge

/// App-wide coordinator: owns the single `MorphEngineBridge` (opened against the packs directory),
/// the pack manager, and re-opening logic. Keeping the engine here lets both the Lookup tab and the
/// Packs tab share one engine, and lets the Packs manager re-open it after imports or a custom-dir
/// (debug) selection.
final class AppCoordinator: ObservableObject {
    @Published private(set) var engineBridge: MorphEngineBridge?
    @Published private(set) var engineError: String?
    let packsManager: PacksManagerViewModel

    init(packsRoot: URL) {
        self.packsManager = PacksManagerViewModel(packsRoot: packsRoot)
        self.packsManager.refresh()
        reopenEngine(at: packsRoot)
    }

    /// Re-opens the engine against `url`. Returns success and surfaces any typed `MorphError` via
    /// `engineError` (never swallowed — `AGENTS.md` §6.3).
    @discardableResult
    func reopenEngine(at url: URL) -> Bool {
        do {
            let bridge = try MorphEngineBridge(packsDir: url.path)
            engineBridge = bridge
            engineError = nil
            packsManager.packsRoot = url
            packsManager.refresh()
            return true
        } catch {
            engineBridge = nil
            engineError = "\(error)"
            return false
        }
    }

    /// Called after a directory selection to re-open the engine against the chosen packs folder.
    /// Returns whether the engine is now loaded.
    @discardableResult
    func selectPacksDirectory(at url: URL) -> Bool {
        packsManager.openDirectory(at: url)
        return reopenEngine(at: url)
    }
}
