import SwiftUI
import PoppyCore
import PoppyBridge

/// The single-tab entry point for the Poppy iOS / iPadOS app. The coordinator is created once by
/// `@main` and injected into both tabs so the lookup engine and the pack manager share one engine
/// (`AGENTS.md` §2: all analysis goes through morph-core over UniFFI).
struct PoppyRootView: View {
    @ObservedObject private var coordinator: AppCoordinator

    init(coordinator: AppCoordinator) {
        _coordinator = ObservedObject(wrappedValue: coordinator)
    }

    var body: some View {
        TabView {
            NavigationStack {
                LookupView(coordinator: coordinator)
            }
            .tabItem { Label("Lookup", systemImage: "magnifyingglass") }

            NavigationStack {
                PacksManagerView(coordinator: coordinator)
            }
            .tabItem { Label("Packs", systemImage: "folder.fill") }
        }
    }
}
