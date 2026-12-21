import PoppyBridge
import SwiftUI

/// User-configurable preferences for the macOS Poppy app, persisted in `UserDefaults`.
public final class PoppySettings: ObservableObject {
    public static let minPopupDelayMs = 0
    public static let maxPopupDelayMs = 1000
    public static let minMaxParses = 1
    public static let maxMaxParses = 10

    private static let delayKey = "org.poppy.popupDelayMs"
    private static let maxParsesKey = "org.poppy.maxParses"
    private static let defaultLangKey = "org.poppy.defaultLanguage"
    private static let showTagsKey = "org.poppy.showUniMorphTags"
    private static let showLatencyKey = "org.poppy.showLatency"
    private static let showRibbonKey = "org.poppy.showSentenceRibbon"

    private let defaults: UserDefaults

    @Published public var popupDelayMs: Int {
        didSet {
            let clamped = min(max(popupDelayMs, Self.minPopupDelayMs), Self.maxPopupDelayMs)
            if clamped != popupDelayMs {
                popupDelayMs = clamped
                return
            }
            defaults.set(clamped, forKey: Self.delayKey)
        }
    }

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

    @Published public var showLatency: Bool {
        didSet {
            defaults.set(showLatency, forKey: Self.showLatencyKey)
        }
    }

    @Published public var showSentenceRibbon: Bool {
        didSet {
            defaults.set(showSentenceRibbon, forKey: Self.showRibbonKey)
        }
    }

    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults

        let storedDelay = defaults.object(forKey: Self.delayKey) as? Int ?? 0
        self.popupDelayMs = min(max(storedDelay, Self.minPopupDelayMs), Self.maxPopupDelayMs)

        let storedMax = defaults.object(forKey: Self.maxParsesKey) as? Int ?? 5
        self.maxParses = min(max(storedMax, Self.minMaxParses), Self.maxMaxParses)

        self.defaultLanguage = Self.decodeLanguage(defaults.string(forKey: Self.defaultLangKey))
        self.showUniMorphTags = defaults.object(forKey: Self.showTagsKey) as? Bool ?? true
        self.showLatency = defaults.object(forKey: Self.showLatencyKey) as? Bool ?? true
        self.showSentenceRibbon = defaults.object(forKey: Self.showRibbonKey) as? Bool ?? true
    }

    public func resetToDefaults() {
        popupDelayMs = 0
        maxParses = 5
        defaultLanguage = nil
        showUniMorphTags = true
        showLatency = true
        showSentenceRibbon = true
    }

    public static func encodeLanguage(_ lang: Language) -> String {
        switch lang {
        case .de: return "de"
        case .en: return "en"
        case .ar: return "ar"
        case .fa: return "fa"
        case .ur: return "ur"
        case .he: return "he"
        case .hi: return "hi"
        case .bn: return "bn"
        case .pa: return "pa"
        case .sd: return "sd"
        case .tr: return "tr"
        case .az: return "az"
        }
    }

    public static func decodeLanguage(_ code: String?) -> Language? {
        switch code?.lowercased() {
        case "de": return .de
        case "en": return .en
        case "ar": return .ar
        case "fa": return .fa
        case "ur": return .ur
        case "he": return .he
        case "hi": return .hi
        case "bn": return .bn
        case "pa": return .pa
        case "sd": return .sd
        case "tr": return .tr
        case "az": return .az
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

            GroupBox("Popup Timing") {
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text("Popup Appearance Delay")
                            .font(.subheadline.weight(.semibold))
                        Spacer()
                        Text(settings.popupDelayMs == 0 ? "Instant" : "\(settings.popupDelayMs) ms")
                            .font(.system(.subheadline, design: .monospaced))
                            .foregroundColor(.accentColor)
                    }

                    Slider(
                        value: Binding(
                            get: { Double(settings.popupDelayMs) },
                            set: { settings.popupDelayMs = Int(($0 / 50.0).rounded()) * 50 }
                        ),
                        in: Double(PoppySettings.minPopupDelayMs)...Double(PoppySettings.maxPopupDelayMs),
                        step: 50
                    )

                    Text("Controls how soon the floating popup appears after pressing the lookup hotkey. Analysis runs in the background while waiting.")
                        .font(.caption)
                        .foregroundColor(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
                .padding(6)
            }

            GroupBox("Analysis") {
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Text("Default Language")
                            .font(.subheadline.weight(.semibold))
                        Spacer()
                        Picker("Default Language", selection: $settings.defaultLanguage) {
                            Text("Auto-detect").tag(Language?.none)
                            Text("German (DE)").tag(Language?.some(.de))
                            Text("English (EN)").tag(Language?.some(.en))
                            Text("Arabic (AR)").tag(Language?.some(.ar))
                            Text("Persian (FA)").tag(Language?.some(.fa))
                            Text("Urdu (UR)").tag(Language?.some(.ur))
                            Text("Hebrew (HE)").tag(Language?.some(.he))
                            Text("Hindi (HI)").tag(Language?.some(.hi))
                            Text("Azerbaijani (AZ)").tag(Language?.some(.az))
                            Text("Sindhi (SD)").tag(Language?.some(.sd))
                            Text("Punjabi (PA)").tag(Language?.some(.pa))
                            Text("Bengali (BN)").tag(Language?.some(.bn))
                            Text("Turkish (TR)").tag(Language?.some(.tr))
                        }
                        .labelsHidden()
                        .frame(width: 170)
                    }

                    HStack {
                        Text("Maximum Ranked Parses")
                            .font(.subheadline.weight(.semibold))
                        Spacer()
                        Picker("Maximum Ranked Parses", selection: $settings.maxParses) {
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
                    Toggle("Show Grammar Tags (UniMorph)", isOn: $settings.showUniMorphTags)
                    Text("Turn off for a simpler view without technical tags like N;MASC;SG;GEN.")
                        .font(.caption)
                        .foregroundColor(.secondary)

                    Divider()

                    Toggle("Show Lookup Speed", isOn: $settings.showLatency)

                    Divider()

                    Toggle("Show Sentence Token Ribbon", isOn: $settings.showSentenceRibbon)
                    Text("When you look up a word inside a sentence, a ribbon of the sentence's words appears — click any word to see its breakdown. Turn off for a simpler single-word popup.")
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
                .padding(6)
            }

            HStack {
                Spacer()
                Button("Reset to Defaults") {
                    settings.resetToDefaults()
                }
            }
        }
        .padding(18)
        .frame(width: 420)
    }
}
