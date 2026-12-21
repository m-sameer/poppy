import Foundation

/// Filesystem locations for the Poppy app.
enum PoppyPaths {
    /// `…/Application Support/Poppy` — the app's own support directory.
    static func supportDirectory() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first
            ?? URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent("Application Support", isDirectory: true)
        return base.appendingPathComponent("Poppy", isDirectory: true)
    }

    /// `…/Application Support/Poppy/packs` — where unpacked `<lang>.pack` directories live
    /// (`AGENTS.md` §3 / deliverable: packs load from disk at runtime, never bundled).
    static func packsDirectory() -> URL {
        supportDirectory().appendingPathComponent("packs", isDirectory: true)
    }

    /// Resolves the packs directory the engine opens against on first launch, mirroring the macOS
    /// app's resolution order (`AGENTS.md` — packs load from disk, never bundled):
    ///
    ///   1. `POPPY_PACKS_DIR` environment variable (if the directory exists)
    ///   2. a `--packs <dir>` command-line argument (if the directory exists)
    ///   3. the saved `UserDefaults` value (if the directory exists)
    ///   4. the on-disk `Application Support/Poppy/packs` directory (a development checkout fallback)
    static func resolvedPacksRoot() -> URL {
        let env = ProcessInfo.processInfo.environment
        if let envDir = env["POPPY_PACKS_DIR"],
           FileManager.default.fileExists(atPath: envDir) {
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
           FileManager.default.fileExists(atPath: saved) {
            return URL(fileURLWithPath: saved)
        }

        // Development / simulator fallback: the repo's checked-in `packs/` directory.
        return packsDirectory()
    }
}
