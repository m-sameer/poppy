import PoppyBridge
import SwiftUI

/// User-configurable preferences for the macOS Poppy app, persisted in `UserDefaults`.
public final class PoppySettings: ObservableObject {
    public static let minMaxParses = 1
    public static let maxMaxParses = 10

    private static let maxParsesKey = "org.poppy.maxParses"
    private static let defaultLangKey = "org.poppy.defaultLanguage"
    private static let showTagsKey = "org.poppy.showUniMorphTags"
    private static let debugModeKey = "org.poppy.debugMode"
    /// Legacy key for the former standalone "Show Lookup Speed" toggle;
    /// read once as a migration fallback for `debugMode`.
    private static let showLatencyKey = "org.poppy.showLatency"
    private static let showRibbonKey = "org.poppy.showSentenceRibbon"

    private let defaults: UserDefaults

    @Published public var maxParses: Int {
        didSet {
            let clamped = min(max(maxParses, Self.minMaxParses), Self.maxMaxParses)
            if clamped != maxParses {
                maxParses = clamped
                return
            }
            defaults.set(clamped, forKey: Self.maxParsesKey)
        }
    }

    @Published public var defaultLanguage: Language? {
        didSet {
            if let lang = defaultLanguage {
                defaults.set(Self.encodeLanguage(lang), forKey: Self.defaultLangKey)
            } else {
                defaults.removeObject(forKey: Self.defaultLangKey)
            }
        }
    }

    @Published public var showUniMorphTags: Bool {
        didSet {
            defaults.set(showUniMorphTags, forKey: Self.showTagsKey)
        }
    }

    /// Gates diagnostic numbers in the popup (parse rank, confidence
    /// percentage, lookup latency). Off by default.
    @Published public var debugMode: Bool {
        didSet {
            defaults.set(debugMode, forKey: Self.debugModeKey)
        }
    }

    @Published public var showSentenceRibbon: Bool {
        didSet {
            defaults.set(showSentenceRibbon, forKey: Self.showRibbonKey)
        }
    }

    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults

        let storedMax = defaults.object(forKey: Self.maxParsesKey) as? Int ?? 5
        self.maxParses = min(max(storedMax, Self.minMaxParses), Self.maxMaxParses)

        self.defaultLanguage = Self.decodeLanguage(defaults.string(forKey: Self.defaultLangKey))
        self.showUniMorphTags = defaults.object(forKey: Self.showTagsKey) as? Bool ?? true
        if let storedDebug = defaults.object(forKey: Self.debugModeKey) as? Bool {
            self.debugMode = storedDebug
        } else if let legacyLatency = defaults.object(forKey: Self.showLatencyKey) as? Bool {
            // Migrate an explicitly-set legacy "Show Lookup Speed" choice.
            self.debugMode = legacyLatency
        } else {
            self.debugMode = false
        }
        self.showSentenceRibbon = defaults.object(forKey: Self.showRibbonKey) as? Bool ?? true
    }

    public func resetToDefaults() {
        maxParses = 5
        defaultLanguage = nil
        showUniMorphTags = true
        debugMode = false
        showSentenceRibbon = true
    }

    public static func encodeLanguage(_ lang: Language) -> String {
        switch lang {
        case .de: return "de"
        case .en: return "en"
        case .ar: return "ar"
        case .fa: return "fa"
        case .ur: return "ur"
        }
    }

    public static func decodeLanguage(_ code: String?) -> Language? {
        switch code?.lowercased() {
        case "de": return .de
        case "en": return .en
        case "ar": return .ar
        case "fa": return .fa
        case "ur": return .ur
        default: return nil
        }
    }
}

/// Native macOS SwiftUI settings view hosted inside a lightweight `NSWindow`.
public struct SettingsView: View {
    @ObservedObject public var settings: PoppySettings

    public init(settings: PoppySettings) {
        self.settings = settings
    }

    public var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Poppy Settings")
                .font(.title2.bold())

            GroupBox("Analysis") {
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Text("Language")
                            .font(.subheadline.weight(.semibold))
                        Spacer()
                        Picker("Language", selection: $settings.defaultLanguage) {
                            Text("Auto-detect").tag(Language?.none)
                            Text("German (DE)").tag(Language?.some(.de))
                            Text("English (EN)").tag(Language?.some(.en))
                            Text("Arabic (AR)").tag(Language?.some(.ar))
                            Text("Persian (FA)").tag(Language?.some(.fa))
                            Text("Urdu (UR)").tag(Language?.some(.ur))
                        }
                        .labelsHidden()
                        .frame(width: 170)
                    }

                    HStack {
                        Text("Readings to show per word")
                            .font(.subheadline.weight(.semibold))
                        Spacer()
                        Picker("Readings to show per word", selection: $settings.maxParses) {
                            ForEach([3, 5, 8, 10], id: \.self) { count in
                                Text("\(count)").tag(count)
                            }
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                        .frame(width: 170)
                    }
                }
                .padding(6)
            }

            GroupBox("Display") {
                VStack(alignment: .leading, spacing: 8) {
                    Toggle("Show grammar codes", isOn: $settings.showUniMorphTags)
                    Text("Adds UniMorph codes such as N MASC SG GEN under Source, for citing.")
                        .font(.caption)
                        .foregroundColor(.secondary)

                    Divider()

                    Toggle("Show lookup details", isOn: $settings.debugMode)
                    Text("Adds rank, score and lookup time under Source.")
                        .font(.caption)
                        .foregroundColor(.secondary)

                    Divider()

                    Toggle("Show the sentence around a word", isOn: $settings.showSentenceRibbon)
                    Text("Lets you click its other words and see how they belong together.")
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
                .padding(6)
            }

            HStack {
                Spacer()
                Button("Reset settings") {
                    settings.resetToDefaults()
                }
            }
        }
        .padding(18)
        .frame(width: 420)
    }
}
