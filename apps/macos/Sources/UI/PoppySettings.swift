import PoppyBridge
import SwiftUI

/// User-configurable preferences for the macOS Poppy app, persisted in `UserDefaults`
/// (with BYOK API keys stored exclusively in the macOS Keychain).
public final class PoppySettings: ObservableObject {
    public static let minMaxParses = 1
    public static let maxMaxParses = 10

    private static let maxParsesKey = "org.poppy.maxParses"
    private static let defaultLangKey = "org.poppy.defaultLanguage"
    private static let showTagsKey = "org.poppy.showUniMorphTags"
    private static let useLeipzigKey = "org.poppy.useLeipzigLabels"
    private static let debugModeKey = "org.poppy.debugMode"
    /// Legacy key for the former standalone "Show Lookup Speed" toggle;
    /// read once as a migration fallback for `debugMode`.
    private static let showLatencyKey = "org.poppy.showLatency"
    private static let showRibbonKey = "org.poppy.showSentenceRibbon"
    private static let arabicFontKey = "org.poppy.arabicFontChoice"
    private static let tashkeelModeKey = "org.poppy.tashkeelMode"
    private static let tashkeelPaletteKey = "org.poppy.tashkeelPalette"
    private static let bayanVoiceKey = "org.poppy.bayanVoice"
    private static let byokProviderKey = "org.poppy.byokProvider"
    private static let byokModelKey = "org.poppy.byokModel"
    private static let byokEndpointKey = "org.poppy.byokCustomEndpoint"
    private static let autoByokKey = "org.poppy.autoFetchByok"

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

    @Published public var useLeipzigLabels: Bool {
        didSet {
            defaults.set(useLeipzigLabels, forKey: Self.useLeipzigKey)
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

    @Published public var arabicFontChoice: ArabicFontChoice {
        didSet {
            defaults.set(arabicFontChoice.rawValue, forKey: Self.arabicFontKey)
            BiDiFormatting.arabicFontChoice = arabicFontChoice
        }
    }

    @Published public var tashkeelMode: TashkeelMode {
        didSet {
            defaults.set(tashkeelMode.rawValue, forKey: Self.tashkeelModeKey)
            BiDiFormatting.tashkeelMode = tashkeelMode
        }
    }

    @Published public var tashkeelPalette: TashkeelPalette {
        didSet {
            defaults.set(tashkeelPalette.rawValue, forKey: Self.tashkeelPaletteKey)
            BiDiFormatting.tashkeelPalette = tashkeelPalette
        }
    }

    /// Bayan Tiny-Voca neural voice: `"pm2"` (male) or `"sm3"` (female).
    @Published public var bayanVoice: String {
        didSet {
            defaults.set(bayanVoice, forKey: Self.bayanVoiceKey)
        }
    }

    @Published public var byokProvider: ByokProvider {
        didSet {
            defaults.set(byokProvider.rawValue, forKey: Self.byokProviderKey)
            if !byokProvider.availableModels.contains(byokModel) {
                byokModel = byokProvider.defaultModel
            }
            byokApiKey = ByokKeychain.loadKey(for: byokProvider)
        }
    }

    @Published public var byokModel: String {
        didSet {
            defaults.set(byokModel, forKey: Self.byokModelKey)
        }
    }

    @Published public var byokCustomEndpoint: String {
        didSet {
            defaults.set(byokCustomEndpoint, forKey: Self.byokEndpointKey)
        }
    }

    /// Stored securely in the macOS Keychain, never in `UserDefaults`.
    @Published public var byokApiKey: String {
        didSet {
            ByokKeychain.saveKey(byokApiKey, for: byokProvider)
        }
    }

    @Published public var autoFetchByok: Bool {
        didSet {
            defaults.set(autoFetchByok, forKey: Self.autoByokKey)
        }
    }

    public init(defaults: UserDefaults = .standard) {
        self.defaults = defaults

        let storedMax = defaults.object(forKey: Self.maxParsesKey) as? Int ?? 5
        self.maxParses = min(max(storedMax, Self.minMaxParses), Self.maxMaxParses)

        self.defaultLanguage = Self.decodeLanguage(defaults.string(forKey: Self.defaultLangKey))
        self.showUniMorphTags = defaults.object(forKey: Self.showTagsKey) as? Bool ?? true
        self.useLeipzigLabels = defaults.object(forKey: Self.useLeipzigKey) as? Bool ?? false
        if let storedDebug = defaults.object(forKey: Self.debugModeKey) as? Bool {
            self.debugMode = storedDebug
        } else if let legacyLatency = defaults.object(forKey: Self.showLatencyKey) as? Bool {
            self.debugMode = legacyLatency
        } else {
            self.debugMode = false
        }
        self.showSentenceRibbon = defaults.object(forKey: Self.showRibbonKey) as? Bool ?? true

        let storedFont = ArabicFontChoice(rawValue: defaults.string(forKey: Self.arabicFontKey) ?? "") ?? .amiri
        self.arabicFontChoice = storedFont
        BiDiFormatting.arabicFontChoice = storedFont

        let storedMode = TashkeelMode(rawValue: defaults.string(forKey: Self.tashkeelModeKey) ?? "") ?? .full
        self.tashkeelMode = storedMode
        BiDiFormatting.tashkeelMode = storedMode

        let storedPaletteRaw = defaults.object(forKey: Self.tashkeelPaletteKey) as? Int ?? 0
        let storedPalette = TashkeelPalette(rawValue: storedPaletteRaw) ?? .aidBlue
        self.tashkeelPalette = storedPalette
        BiDiFormatting.tashkeelPalette = storedPalette

        self.bayanVoice = defaults.string(forKey: Self.bayanVoiceKey) ?? "pm2"

        let provider = ByokProvider(rawValue: defaults.string(forKey: Self.byokProviderKey) ?? "") ?? .openai
        self.byokProvider = provider
        self.byokModel = defaults.string(forKey: Self.byokModelKey) ?? provider.defaultModel
        self.byokCustomEndpoint = defaults.string(forKey: Self.byokEndpointKey) ?? ByokProvider.custom.defaultEndpoint
        self.byokApiKey = ByokKeychain.loadKey(for: provider)
        self.autoFetchByok = defaults.object(forKey: Self.autoByokKey) as? Bool ?? false
    }

    public func resetToDefaults() {
        maxParses = 5
        defaultLanguage = nil
        showUniMorphTags = true
        useLeipzigLabels = false
        debugMode = false
        showSentenceRibbon = true
        arabicFontChoice = .amiri
        tashkeelMode = .full
        tashkeelPalette = .aidBlue
        bayanVoice = "pm2"
        autoFetchByok = false
    }

    public static func encodeLanguage(_ lang: Language) -> String {
        switch lang {
        case .de: return "de"
        case .ar: return "ar"
        case .fa: return "fa"
        }
    }

    public static func decodeLanguage(_ code: String?) -> Language? {
        switch code?.lowercased() {
        case "de": return .de
        case "ar": return .ar
        case "fa": return .fa
        default: return nil
        }
    }
}

/// Native macOS SwiftUI settings view hosted inside a lightweight `NSWindow`.
public struct SettingsView: View {
    @ObservedObject public var settings: PoppySettings
    @ObservedObject private var modelManager = ModelDownloadManager.shared
    private let dictionaries: DictionariesModel?
    private let openDictionaries: () -> Void

    public init(
        settings: PoppySettings,
        dictionaries: DictionariesModel? = nil,
        openDictionaries: @escaping () -> Void = {}
    ) {
        self.settings = settings
        self.dictionaries = dictionaries
        self.openDictionaries = openDictionaries
    }

    public var body: some View {
        ScrollView(.vertical) {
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
                                Text("Arabic (AR)").tag(Language?.some(.ar))
                                Text("Persian (FA)").tag(Language?.some(.fa))
                            }
                            .labelsHidden()
                            .frame(width: 190)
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
                            .frame(width: 190)
                        }
                    }
                    .padding(6)
                }

                if let dictionaries {
                    DictionaryChoice(model: dictionaries, openDictionaries: openDictionaries)
                }

                GroupBox("Display & Arabic Typography") {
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

                        Divider()

                        HStack {
                            Text("Arabic Font")
                                .font(.subheadline.weight(.semibold))
                            Spacer()
                            Picker("Arabic Font", selection: $settings.arabicFontChoice) {
                                ForEach(ArabicFontChoice.allCases) { choice in
                                    Text(choice.displayName).tag(choice)
                                }
                            }
                            .labelsHidden()
                            .frame(width: 230)
                        }

                        if settings.arabicFontChoice == .tashkeelKitab {
                            HStack {
                                Text("Tashkeel Mode")
                                    .font(.subheadline)
                                Spacer()
                                Picker("Tashkeel Mode", selection: $settings.tashkeelMode) {
                                    ForEach(TashkeelMode.allCases) { mode in
                                        Text(mode.displayName).tag(mode)
                                    }
                                }
                                .labelsHidden()
                                .frame(width: 230)
                            }

                            HStack {
                                Text("Harakat Palette")
                                    .font(.subheadline)
                                Spacer()
                                Picker("Harakat Palette", selection: $settings.tashkeelPalette) {
                                    ForEach(TashkeelPalette.allCases) { pal in
                                        Text(pal.displayName).tag(pal)
                                    }
                                }
                                .labelsHidden()
                                .frame(width: 230)
                            }

                            HStack {
                                Spacer()
                                Text(BiDiFormatting.isolate("بسم الله الرحمن الرحيم — كتاب الطالب الكبير"))
                                    .font(BiDiFormatting.surfaceFont(for: .ar, size: 22))
                                    .environment(\.layoutDirection, .rightToLeft)
                                    .padding(.vertical, 6)
                                Spacer()
                            }
                            .background(Color.secondary.opacity(0.08))
                            .cornerRadius(6)
                        }

                        Divider()

                        HStack {
                            Text("Bayan Arabic Voice")
                                .font(.subheadline.weight(.semibold))
                            Spacer()
                            Picker("Bayan Arabic Voice", selection: $settings.bayanVoice) {
                                Text("PM2 (Male MSA)").tag("pm2")
                                Text("SM3 (Female MSA)").tag("sm3")
                            }
                            .pickerStyle(.segmented)
                            .labelsHidden()
                            .frame(width: 230)
                        }
                    }
                    .padding(6)
                }

                GroupBox("AI Context Meaning (BYOK)") {
                    VStack(alignment: .leading, spacing: 8) {
                        Text("Optional: bring your own API key to explain a word’s meaning in context. Keys are stored in the macOS Keychain; Poppy Core stays 100% offline.")
                            .font(.caption)
                            .foregroundColor(.secondary)

                        HStack {
                            Text("Provider")
                                .font(.subheadline.weight(.semibold))
                            Spacer()
                            Picker("Provider", selection: $settings.byokProvider) {
                                ForEach(ByokProvider.allCases) { provider in
                                    Text(provider.displayName).tag(provider)
                                }
                            }
                            .labelsHidden()
                            .frame(width: 230)
                        }

                        HStack {
                            Text("Model")
                                .font(.subheadline)
                            Spacer()
                            let presets = settings.byokProvider.availableModels
                            let isCustomModel = !presets.contains(settings.byokModel)
                            Picker(
                                "Model",
                                selection: Binding<String>(
                                    get: { isCustomModel ? "__custom__" : settings.byokModel },
                                    set: { picked in
                                        if picked == "__custom__" {
                                            if presets.contains(settings.byokModel) {
                                                settings.byokModel = ""
                                            }
                                        } else {
                                            settings.byokModel = picked
                                        }
                                    }
                                )
                            ) {
                                ForEach(presets, id: \.self) { m in
                                    Text(m).tag(m)
                                }
                                Text("Custom…").tag("__custom__")
                            }
                            .labelsHidden()
                            .frame(width: 230)
                        }

                        if !settings.byokProvider.availableModels.contains(settings.byokModel) {
                            HStack {
                                Text("Custom Model ID")
                                    .font(.subheadline)
                                Spacer()
                                TextField(settings.byokProvider.defaultModel, text: $settings.byokModel)
                                    .textFieldStyle(.roundedBorder)
                                    .frame(width: 230)
                            }
                        }

                        if settings.byokProvider == .onDeviceSlm {
                            Text("Runs 100% offline using Apple Foundation Models (macOS 26+) or Qwen2.5-1.5B GGUF. No API key needed.")
                                .font(.caption)
                                .foregroundColor(.secondary)
                        } else {
                            if settings.byokProvider == .custom {
                                HStack {
                                    Text("Endpoint URL")
                                        .font(.subheadline)
                                    Spacer()
                                    TextField(ByokProvider.custom.defaultEndpoint, text: $settings.byokCustomEndpoint)
                                        .textFieldStyle(.roundedBorder)
                                        .frame(width: 230)
                                }
                            }

                            HStack {
                                Text("API Key")
                                    .font(.subheadline)
                                Spacer()
                                SecureField("Stored in macOS Keychain", text: $settings.byokApiKey)
                                    .textFieldStyle(.roundedBorder)
                                    .frame(width: 230)
                            }
                        }

                        Toggle("Automatically explain word in context on lookup", isOn: $settings.autoFetchByok)
                    }
                    .padding(6)
                }

                GroupBox("On-Device Models (Downloaded on Demand)") {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(ModelBundleKind.allCases) { bundle in
                            let installed = modelManager.isInstalled(bundle)
                            let progress = modelManager.activeDownloads[bundle]
                            let err = modelManager.lastErrors[bundle]

                            VStack(alignment: .leading, spacing: 4) {
                                HStack(alignment: .center) {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(bundle.title)
                                            .font(.subheadline.weight(.semibold))
                                        Text(bundle.sizeDescription)
                                            .font(.caption)
                                            .foregroundColor(.secondary)
                                    }
                                    Spacer()
                                    if let progress {
                                        HStack(spacing: 6) {
                                            ProgressView().controlSize(.small)
                                            Text(progress)
                                                .font(.caption)
                                                .foregroundColor(.secondary)
                                                .lineLimit(1)
                                        }
                                    } else if installed {
                                        HStack(spacing: 8) {
                                            Text("Installed")
                                                .font(.caption.weight(.semibold))
                                                .foregroundColor(.green)
                                            Button("Remove") {
                                                modelManager.delete(bundle)
                                            }
                                            .controlSize(.small)
                                        }
                                    } else {
                                        Button("Download") {
                                            Task { await modelManager.download(bundle) }
                                        }
                                        .controlSize(.small)
                                    }
                                }
                                if let err {
                                    Text(err)
                                        .font(.caption)
                                        .foregroundColor(.red)
                                }
                            }
                            if bundle != ModelBundleKind.allCases.last {
                                Divider()
                            }
                        }
                    }
                    .padding(6)
                    .id(modelManager.installedRevision)
                }

                HStack {
                    Spacer()
                    Button("Reset settings") {
                        settings.resetToDefaults()
                    }
                }
            }
            .padding(18)
        }
        .frame(width: 500, height: 600)
        .background(ReadingColor.page)
        .tint(ReadingColor.link)
    }
}

/// Which installed dictionaries appear under a word.
struct DictionaryChoice: View {
    @ObservedObject var model: DictionariesModel
    let openDictionaries: () -> Void

    var body: some View {
        GroupBox("Dictionaries") {
            VStack(alignment: .leading, spacing: 10) {
                if model.installed.isEmpty {
                    Text("None installed yet.")
                        .foregroundColor(.secondary)
                } else {
                    Text("Only the ones you tick appear under a word. The others stay installed.")
                        .font(.caption)
                        .foregroundColor(.secondary)
                    ScrollView(.vertical) {
                        VStack(alignment: .leading, spacing: 6) {
                            ForEach([Language.ar, .de, .fa], id: \.self) { language in
                                let listed = model.installed.filter { $0.meta.language == language }
                                if !listed.isEmpty {
                                    header(language, listed)
                                    ForEach(listed, id: \.id) { dictionary in
                                        row(dictionary)
                                    }
                                }
                            }
                        }
                        .padding(8)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                    .frame(maxHeight: 260)
                    .background(ReadingColor.page)
                    .clipShape(RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(ReadingColor.rule))
                }
                if let error = model.errorMessage {
                    Text(error)
                        .font(.caption)
                        .foregroundColor(ReadingColor.warning.ink)
                }
                Button("Add, order or remove…", action: openDictionaries)
                    .controlSize(.small)
            }
            .padding(6)
        }
    }

    private func header(_ language: Language, _ listed: [DictionaryInfo]) -> some View {
        let name = BiDiFormatting.languageDisplayName(language)
        let shown = listed.filter(\.enabled).count
        return HStack {
            Text("\(name): \(shown) of \(listed.count) shown")
                .font(.subheadline.weight(.semibold))
            Spacer()
            Button("All") { model.setAll(language, on: true) }
                .disabled(shown == listed.count)
                .accessibilityLabel("Show all \(name) dictionaries")
            Button("None") { model.setAll(language, on: false) }
                .disabled(shown == 0)
                .accessibilityLabel("Hide all \(name) dictionaries")
        }
        .controlSize(.small)
        .padding(.top, 2)
    }

    private func row(_ dictionary: DictionaryInfo) -> some View {
        Toggle(isOn: Binding(
            get: { dictionary.enabled },
            set: { model.toggleEnabled(dictionary, on: $0) }
        )) {
            VStack(alignment: .leading, spacing: 1) {
                Text(dictionary.meta.title)
                if let author = dictionary.meta.author, !author.isEmpty {
                    Text(author)
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
            }
        }
        .toggleStyle(.checkbox)
    }
}
