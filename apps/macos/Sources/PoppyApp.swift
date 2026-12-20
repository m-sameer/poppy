import AppKit
import PoppyBridge
import SwiftUI

/// Menu-bar-only macOS application controller (`LSUIElement = true`, `SPEC.md §8.1`).
public final class PoppyAppDelegate: NSObject, NSApplicationDelegate, NSMenuDelegate {
    private static let packsDirDefaultsKey = "org.poppy.packsDir"

    private var statusItem: NSStatusItem?
    private let statusMenu = NSMenu()
    private let hotkeyManager = HotkeyManager()
    private let capture = AccessibilityCapture()
    private let popupViewModel = PopupViewModel()
    private var floatingPanel: FloatingPanel?

    private var engineBridge: MorphEngineBridge?
    private var engineLoadError: String?
    private var packsDirPath: String?
    private var selectedCombo: HotkeyCombo = .defaultLookup

    public override init() {
        super.init()
    }

    public func applicationDidFinishLaunching(_ notification: Notification) {
        // Ensure menu-bar-only accessory behavior even when launched outside a .app bundle.
        NSApp.setActivationPolicy(.accessory)

        setupFloatingPanel()
        setupStatusItem()
        loadPacks(from: Self.resolveInitialPacksDirectory())
        registerHotkey(selectedCombo)

        // Prompt for Accessibility permission on first launch if not yet granted.
        if !AccessibilityCapture.isAccessibilityTrusted(prompt: false) {
            _ = AccessibilityCapture.isAccessibilityTrusted(prompt: true)
        }
    }

    public func applicationWillTerminate(_ notification: Notification) {
        hotkeyManager.unregister()
    }

    // MARK: - Setup

    private func setupFloatingPanel() {
        popupViewModel.onTogglePin = { [weak self] pinned in
            self?.floatingPanel?.isPinned = pinned
        }
        popupViewModel.onDismiss = { [weak self] in
            self?.floatingPanel?.dismiss()
        }
        popupViewModel.onOpenAccessibilitySettings = {
            _ = AccessibilityCapture.isAccessibilityTrusted(prompt: true)
            AccessibilityCapture.openAccessibilitySettings()
        }

        let hosting = NSHostingView(rootView: PopupContentView(viewModel: popupViewModel))
        floatingPanel = FloatingPanel(contentView: hosting)
    }

    private func setupStatusItem() {
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        if let button = item.button {
            if let image = NSImage(
                systemSymbolName: "character.book.closed.fill",
                accessibilityDescription: "Poppy"
            ) {
                image.isTemplate = true
                button.image = image
            } else {
                button.title = "Poppy"
            }
            button.toolTip = "Poppy — Offline Morphological Dictionary"
        }
        statusMenu.delegate = self
        item.menu = statusMenu
        self.statusItem = item
    }

    private func registerHotkey(_ combo: HotkeyCombo) {
        selectedCombo = combo
        _ = hotkeyManager.register(combo: combo) { [weak self] in
            self?.handleHotkeyTrigger()
        }
    }

    // MARK: - Packs Loading

    public static func resolveInitialPacksDirectory() -> String? {
        let env = ProcessInfo.processInfo.environment
        if let envDir = env["POPPY_PACKS_DIR"], FileManager.default.fileExists(atPath: envDir) {
            return envDir
        }

        let args = CommandLine.arguments
        if let idx = args.firstIndex(of: "--packs"), idx + 1 < args.count {
            let cliDir = args[idx + 1]
            if FileManager.default.fileExists(atPath: cliDir) {
                return cliDir
            }
        }

        if let saved = UserDefaults.standard.string(forKey: packsDirDefaultsKey),
           FileManager.default.fileExists(atPath: saved)
        {
            return saved
        }

        if let bundled = Bundle.main.resourceURL?.appendingPathComponent("packs").path,
           FileManager.default.fileExists(atPath: bundled)
        {
            return bundled
        }

        // Development checkout fallback: <repo>/packs
        let cwdPacks = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
            .appendingPathComponent("packs").path
        if FileManager.default.fileExists(atPath: cwdPacks) {
            return cwdPacks
        }

        return nil
    }

    private func loadPacks(from directory: String?) {
        packsDirPath = directory
        guard let directory else {
            engineBridge = nil
            engineLoadError = "No language packs directory found. Choose a packs folder from the menu."
            return
        }

        do {
            engineBridge = try MorphEngineBridge(packsDir: directory)
            engineLoadError = nil
        } catch {
            engineBridge = nil
            engineLoadError = "\(error)"
        }
    }

    // MARK: - NSMenuDelegate

    public func menuWillOpen(_ menu: NSMenu) {
        rebuildMenu()
    }

    private func rebuildMenu() {
        statusMenu.removeAllItems()

        let titleItem = NSMenuItem(title: "Poppy — Offline Dictionary", action: nil, keyEquivalent: "")
        titleItem.isEnabled = false
        statusMenu.addItem(titleItem)
        statusMenu.addItem(.separator())

        // Accessibility permission status
        let trusted = AccessibilityCapture.isAccessibilityTrusted(prompt: false)
        if trusted {
            let axItem = NSMenuItem(title: "✓ Accessibility Permission Granted", action: nil, keyEquivalent: "")
            axItem.isEnabled = false
            statusMenu.addItem(axItem)
        } else {
            let axItem = NSMenuItem(
                title: "⚠ Grant Accessibility Permission…",
                action: #selector(requestAccessibilityPermission),
                keyEquivalent: ""
            )
            axItem.target = self
            statusMenu.addItem(axItem)
        }

        // Hotkey configuration submenu
        let hotkeyMenu = NSMenu()
        for preset in HotkeyCombo.presets {
            let presetItem = NSMenuItem(
                title: preset.displayString,
                action: #selector(selectHotkeyPreset(_:)),
                keyEquivalent: ""
            )
            presetItem.target = self
            presetItem.representedObject = preset.displayString
            presetItem.state = (preset == selectedCombo) ? .on : .off
            hotkeyMenu.addItem(presetItem)
        }
        let hotkeyParent = NSMenuItem(
            title: "Lookup Hotkey (\(selectedCombo.displayString))",
            action: nil,
            keyEquivalent: ""
        )
        hotkeyParent.submenu = hotkeyMenu
        statusMenu.addItem(hotkeyParent)

        statusMenu.addItem(.separator())

        // Pack status section
        if let bridge = engineBridge {
            let packs = bridge.loadedPacks()
            let header = NSMenuItem(
                title: "Loaded Packs (\(packs.count))",
                action: nil,
                keyEquivalent: ""
            )
            header.isEnabled = false
            statusMenu.addItem(header)

            for pack in packs {
                let mb = Double(pack.sizeBytes) / (1024.0 * 1024.0)
                let label = String(
                    format: "  %@ (%@) — %.1f MB",
                    BiDiFormatting.languageDisplayName(pack.language),
                    BiDiFormatting.languageBadgeCode(pack.language),
                    mb
                )
                let packItem = NSMenuItem(title: label, action: nil, keyEquivalent: "")
                packItem.isEnabled = false
                packItem.toolTip = pack.licensesSummary
                statusMenu.addItem(packItem)
            }
        } else {
            let errItem = NSMenuItem(
                title: "⚠ Packs Not Loaded",
                action: nil,
                keyEquivalent: ""
            )
            errItem.isEnabled = false
            errItem.toolTip = engineLoadError
            statusMenu.addItem(errItem)
        }

        let choosePacksItem = NSMenuItem(
            title: "Choose Packs Folder…",
            action: #selector(choosePacksFolder),
            keyEquivalent: ""
        )
        choosePacksItem.target = self
        statusMenu.addItem(choosePacksItem)

        statusMenu.addItem(.separator())

        // Quick demo lookups for instant verification
        let demoDe = NSMenuItem(
            title: "Demo: Arbeitsvertragsrecht (DE)",
            action: #selector(runDemoGerman),
            keyEquivalent: ""
        )
        demoDe.target = self
        statusMenu.addItem(demoDe)

        let demoAr = NSMenuItem(
            title: "Demo: وبكتابهم (AR)",
            action: #selector(runDemoArabic),
            keyEquivalent: ""
        )
        demoAr.target = self
        statusMenu.addItem(demoAr)

        statusMenu.addItem(.separator())

        let quitItem = NSMenuItem(
            title: "Quit Poppy",
            action: #selector(quitApp),
            keyEquivalent: "q"
        )
        quitItem.target = self
        statusMenu.addItem(quitItem)
    }

    // MARK: - Actions

    @objc private func requestAccessibilityPermission() {
        _ = AccessibilityCapture.isAccessibilityTrusted(prompt: true)
        AccessibilityCapture.openAccessibilitySettings()
    }

    @objc private func selectHotkeyPreset(_ sender: NSMenuItem) {
        guard let title = sender.representedObject as? String,
              let preset = HotkeyCombo.presets.first(where: { $0.displayString == title })
        else {
            return
        }
        registerHotkey(preset)
    }

    @objc private func choosePacksFolder() {
        let panel = NSOpenPanel()
        panel.canChooseFiles = false
        panel.canChooseDirectories = true
        panel.allowsMultipleSelection = false
        panel.prompt = "Select Packs Folder"

        NSApp.activate(ignoringOtherApps: true)
        if panel.runModal() == .OK, let url = panel.url {
            UserDefaults.standard.set(url.path, forKey: Self.packsDirDefaultsKey)
            loadPacks(from: url.path)
        }
    }

    @objc private func runDemoGerman() {
        analyzeAndShow(
            surface: "Arbeitsvertragsrecht",
            contextSentence: "Das Arbeitsvertragsrecht regelt die Beziehungen zwischen Arbeitgeber und Arbeitnehmer.",
            cursorUtf16Offset: 4,
            languageHint: .de,
            anchorRect: CGRect(origin: NSEvent.mouseLocation, size: CGSize(width: 1, height: 1))
        )
    }

    @objc private func runDemoArabic() {
        analyzeAndShow(
            surface: "وبكتابهم",
            contextSentence: "قرأ الطلاب وبكتابهم الجديد.",
            cursorUtf16Offset: nil,
            languageHint: .ar,
            anchorRect: CGRect(origin: NSEvent.mouseLocation, size: CGSize(width: 1, height: 1))
        )
    }

    @objc private func quitApp() {
        NSApp.terminate(nil)
    }

    // MARK: - Capture & Analysis Pipeline

    private func handleHotkeyTrigger() {
        let captureEngine = self.capture
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let result = captureEngine.captureSelection()
            DispatchQueue.main.async {
                guard let self else { return }
                let mouseRect = CGRect(origin: NSEvent.mouseLocation, size: CGSize(width: 1, height: 1))
                switch result {
                case .success(let selection):
                    self.analyzeAndShow(
                        surface: selection.surface,
                        contextSentence: selection.contextSentence,
                        cursorUtf16Offset: selection.cursorUtf16Offset,
                        languageHint: nil,
                        anchorRect: selection.anchorRect
                    )
                case .failure(.secureFieldBlocked):
                    // Never surface or copy inside password fields.
                    return
                case .failure(.accessibilityNotTrusted):
                    self.popupViewModel.presentError(
                        title: "Accessibility Permission Needed",
                        detail: "Grant Accessibility access in System Settings so Poppy can read the selected word.",
                        showAccessibilityAction: true
                    )
                    self.floatingPanel?.show(near: mouseRect)
                case .failure(.emptySelection):
                    self.popupViewModel.presentError(
                        title: "No Text Selected",
                        detail: "Highlight a word in any application and press \(self.selectedCombo.displayString)."
                    )
                    self.floatingPanel?.show(near: mouseRect)
                }
            }
        }
    }

    private func analyzeAndShow(
        surface: String,
        contextSentence: String?,
        cursorUtf16Offset: UInt32?,
        languageHint: Language?,
        anchorRect: CGRect
    ) {
        guard let bridge = engineBridge else {
            popupViewModel.presentError(
                title: "Language Packs Not Loaded",
                detail: engineLoadError ?? "Select a valid packs directory from the Poppy menu bar icon."
            )
            floatingPanel?.show(near: anchorRect)
            return
        }

        popupViewModel.status = .loading(surface: surface)
        floatingPanel?.show(near: anchorRect)

        Task { @MainActor [weak self] in
            let analysisResult: Result<AnalysisResponse, Error> = await Task.detached(
                priority: .userInitiated
            ) {
                do {
                    let response: AnalysisResponse
                    if let contextSentence, !contextSentence.isEmpty {
                        response = try bridge.analyzeWithContext(
                            surface: surface,
                            contextSentence: contextSentence,
                            cursorUtf16Offset: cursorUtf16Offset,
                            languageHint: languageHint,
                            maxParses: 5
                        )
                    } else {
                        response = try bridge.analyze(
                            surface: surface,
                            languageHint: languageHint,
                            maxParses: 5
                        )
                    }
                    return .success(response)
                } catch {
                    return .failure(error)
                }
            }.value

            guard let self else { return }
            switch analysisResult {
            case .success(let response):
                self.popupViewModel.present(response)
                self.floatingPanel?.show(near: anchorRect)
            case .failure(let error):
                self.popupViewModel.presentError(
                    title: "Analysis Error",
                    detail: "\(error)"
                )
                self.floatingPanel?.show(near: anchorRect)
            }
        }
    }
}
