import SwiftUI
import PoppyCore
import PoppyBridge

/// The entry point for the Poppy iOS / iPadOS app. The coordinator is created once by
/// `@main` and injected into its pages so the lookup engine and the pack manager share one engine
/// (`AGENTS.md` §2: all analysis goes through morph-core over UniFFI).
struct PoppyRootView: View {
    @ObservedObject private var coordinator: AppCoordinator

    init(coordinator: AppCoordinator) {
        _coordinator = ObservedObject(wrappedValue: coordinator)
    }

    var body: some View {
        TabView {
            LookupView(coordinator: coordinator)
                .tabItem { Label("Read", systemImage: "book") }

            NavigationStack {
                PacksManagerView(coordinator: coordinator)
            }
            .tabItem { Label("Languages", systemImage: "globe") }

            ScrollView {
                ReadingGuide(steps: [
                    "In any app, select a word or a sentence.",
                    "Tap Share and choose Poppy.",
                    "Or type or paste it on the Read page.",
                ])
            }
            .background(ReadingColor.page)
            .tabItem { Label("Guide", systemImage: "questionmark.circle") }
        }
        .tint(ReadingColor.link)
    }
}
