import PoppyCore
import SwiftUI
import WidgetKit

/// Today widget showing the most recent offline lookups from the shared
/// app-group history (`RecentLookupStore`, written by the app and the
/// Share/Action extensions). Read-only: tapping the widget opens Poppy.
struct RecentLookupEntry: TimelineEntry {
    let date: Date
    let lookups: [RecentLookup]
}

struct RecentLookupProvider: TimelineProvider {
    func placeholder(in context: Context) -> RecentLookupEntry {
        RecentLookupEntry(date: Date(), lookups: Self.samples)
    }

    func getSnapshot(in context: Context, completion: @escaping (RecentLookupEntry) -> Void) {
        let stored = RecentLookupStore().recent()
        completion(RecentLookupEntry(date: Date(), lookups: stored.isEmpty ? Self.samples : stored))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<RecentLookupEntry>) -> Void) {
        let stored = RecentLookupStore().recent()
        let entry = RecentLookupEntry(date: Date(), lookups: stored.isEmpty ? Self.samples : stored)
        // The app calls reloadAllTimelines() after each recorded lookup;
        // this date-based reload is just a staleness backstop.
        let reload = Calendar.current.date(byAdding: .hour, value: 1, to: Date()) ?? Date()
        completion(Timeline(entries: [entry], policy: .after(reload)))
    }

    static let samples: [RecentLookup] = [
        RecentLookup(surface: "Arbeitsvertragsrecht", languageCode: "de", lemma: "Arbeitsvertragsrecht", timestamp: Date()),
        RecentLookup(surface: "أفإستسقيناكموها", languageCode: "ar", lemma: "اِسْتَسْقَى", timestamp: Date()),
    ]
}

struct RecentLookupWidgetView: View {
    var entry: RecentLookupEntry

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Poppy — Recent Lookups")
                .font(.caption.weight(.semibold))
                .foregroundColor(.secondary)

            if entry.lookups.isEmpty {
                Text("No lookups yet")
                    .font(.callout)
                    .foregroundColor(.secondary)
            } else {
                ForEach(entry.lookups.prefix(3)) { lookup in
                    HStack(alignment: .firstTextBaseline, spacing: 6) {
                        Text(BiDiFormatting.isolate(lookup.surface))
                            .font(.callout.weight(.semibold))
                            .lineLimit(1)
                        Spacer(minLength: 4)
                        Text(BiDiFormatting.isolate(lookup.lemma))
                            .font(.callout)
                            .foregroundColor(.secondary)
                            .lineLimit(1)
                    }
                }
            }
        }
        .padding()
    }
}

struct RecentLookupsWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "RecentLookupsWidget", provider: RecentLookupProvider()) { entry in
            RecentLookupWidgetView(entry: entry)
        }
        .configurationDisplayName("Recent Lookups")
        .description("Your latest offline morphological lookups.")
        .supportedFamilies([.systemSmall, .systemMedium])
    }
}

@main
struct PoppyWidgetBundle: WidgetBundle {
    var body: some Widget {
        RecentLookupsWidget()
    }
}
