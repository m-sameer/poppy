import SwiftUI
import PoppyCore
import PoppyBridge

/// iOS / iPadOS application entry point.
///
/// All morphological analysis happens exclusively behind the `MorphEngineBridge` (morph-core over
/// UniFFI); this file only wires SwiftUI to that engine and never calls any Rust symbol directly.
/// Language packs are loaded from the on-disk packs directory at runtime (`AGENTS.md` §3) and are
/// never bundled inside the app bundle.
@main
struct PoppyApp: App {
    @StateObject private var coordinator: AppCoordinator

    init() {
        // Resolve the packs directory the same way the macOS app does: POPPY_PACKS_DIR env →
        // --packs CLI arg → UserDefaults → on-disk Application Support. Packs are never bundled
        // (`AGENTS.md` §1.2 / §3).
        _coordinator = StateObject(
            wrappedValue: AppCoordinator(packsRoot: PoppyPaths.resolvedPacksRoot())
        )
    }

    var body: some Scene {
        WindowGroup {
            PoppyRootView(coordinator: coordinator)
        }
    }
}
