import Foundation

/// Filesystem locations for the Poppy app and its extensions.
public enum PoppyPaths {
    /// App-group identifier shared with the Share/Action extensions and
    /// the Today widget (`group.org.poppy.shared`, see Poppy.entitlements).
    public static let appGroupIdentifier = RecentLookupStore.appGroupIdentifier

    /// `…/Application Support/Poppy` — the app's own support directory.
    public static func supportDirectory() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Application Support", isDirectory: true)
        return base.appendingPathComponent("Poppy", isDirectory: true)
    }

    /// Shared app-group container (`…/Group Containers/group.org.poppy.shared/Poppy`),
    /// readable by the app and its extensions. Returns the app-private support
    /// directory when the group container is unavailable (unsigned host
    /// tooling, simulator builds without the entitlement, …).
    public static func sharedDirectory() -> URL {
        if let container = FileManager.default.containerURL(
            forSecurityApplicationGroupIdentifier: appGroupIdentifier
        ) {
            return container.appendingPathComponent("Poppy", isDirectory: true)
        }
        return supportDirectory()
    }

    /// `<sharedDirectory>/packs` — where extensions import packs for shared use.
    public static func sharedPacksDirectory() -> URL {
        sharedDirectory().appendingPathComponent("packs", isDirectory: true)
    }

    private static func containsPackDirectory(_ url: URL) -> Bool {
        guard let entries = try? FileManager.default.contentsOfDirectory(atPath: url.path) else {
            return false
        }
        return entries.contains { $0.hasSuffix(".pack") }
    }

    /// `…/Application Support/Poppy/packs` — where unpacked `<lang>.pack` directories live
    /// (`AGENTS.md` §3 / deliverable: packs load from disk at runtime, never bundled).
    public static func packsDirectory() -> URL {
        supportDirectory().appendingPathComponent("packs", isDirectory: true)
    }

    /// Resolves the packs directory the engine opens against on first launch, mirroring the macOS
    /// app's resolution order (`AGENTS.md` — packs load from disk, never bundled):
    ///
    ///   1. `POPPY_PACKS_DIR` environment variable (if the directory exists)
    ///   2. a `--packs <dir>` command-line argument (if the directory exists)
    ///   3. the saved `UserDefaults` value (if the directory exists)
    ///   4. the shared app-group `packs` directory (if it contains any `.pack`)
    ///   5. the on-disk `Application Support/Poppy/packs` directory (a development checkout fallback)
    public static func resolvedPacksRoot() -> URL {
        let env = ProcessInfo.processInfo.environment
        if let envDir = env["POPPY_PACKS_DIR"],
           FileManager.default.fileExists(atPath: envDir)
        {
            return URL(fileURLWithPath: envDir)
        }

        let args = CommandLine.arguments
        if let idx = args.firstIndex(of: "--packs"), idx + 1 < args.count {
            let cliDir = args[idx + 1]
            if FileManager.default.fileExists(atPath: cliDir) {
                return URL(fileURLWithPath: cliDir)
            }
        }

        if let saved = UserDefaults.standard.string(forKey: "org.poppy.ios.packsDir"),
           FileManager.default.fileExists(atPath: saved)
        {
            return URL(fileURLWithPath: saved)
        }

        // Shared app-group packs imported by extensions win over the app-private dir.
        let sharedPacks = sharedPacksDirectory()
        if containsPackDirectory(sharedPacks) {
            return sharedPacks
        }

        // Development / simulator fallback: the repo's checked-in `packs/` directory.
        return packsDirectory()
    }
}
