import Foundation

/// Decoded subset of a pack's `manifest.json` that the iOS app relies on for import validation.
/// Mirrors the schema documented in `SPEC.md §5` / `packs/README.md`.
public struct PoppypackManifest: Codable, Equatable, Sendable {
    public let lang: String
    public let packVersion: String?
    public let schemaVersion: String
    public let builtAt: String?
    public let totalBytes: Int?
    public let licensesSummary: String?

    enum CodingKeys: String, CodingKey {
        case lang
        case packVersion = "pack_version"
        case schemaVersion = "schema_version"
        case builtAt = "built_at"
        case totalBytes = "total_bytes"
        case licensesSummary = "licenses_summary"
    }
}

/// Errors raised while validating a `.poppypack.zip` archive or an extracted pack directory.
/// Surfaced to the user as readable text; never swallowed.
public enum PackValidationError: Error, Equatable, CustomStringConvertible {
    case notAZip
    case missingManifest
    case invalidManifestJSON(String)
    case missingSchemaVersion
    case unsupportedSchemaVersion(String)
    case missingLanguage

    public var description: String {
        switch self {
        case .notAZip:
            return "File is not a valid .poppypack.zip archive."
        case .missingManifest:
            return "The archive does not contain a manifest.json file."
        case .invalidManifestJSON(let detail):
            return "manifest.json could not be parsed: \(detail)"
        case .missingSchemaVersion:
            return "manifest.json is missing its schema_version field."
        case .unsupportedSchemaVersion(let found):
            return "Unsupported manifest schema_version \"\(found)\". Supported: \(PackValidator.supportedSchemaVersions.joined(separator: ", "))."
        case .missingLanguage:
            return "manifest.json is missing its lang field."
        }
    }
}

/// Pure validation logic for Poppy packs (`SPEC.md §5.2`). Contains **no** filesystem mutation or
/// morphological analysis — only parsing and schema checks, so it is fully unit-testable on the host.
public enum PackValidator {
    /// The two manifest schema versions Poppy's engine understands (`SPEC.md §5` / pack `manifest.json`).
    public static let supportedSchemaVersions = ["1.0.0", "1.1.0", "1.2.0"]

    /// Validates raw `manifest.json` bytes and returns the decoded manifest.
    /// Throws a typed `PackValidationError` on any problem (never returns a best-guess default).
    public static func validateManifestJSON(_ data: Data) throws -> PoppypackManifest {
        let manifest: PoppypackManifest
        do {
            manifest = try JSONDecoder().decode(PoppypackManifest.self, from: data)
        } catch {
            throw PackValidationError.invalidManifestJSON(error.localizedDescription)
        }
        guard !manifest.schemaVersion.isEmpty else { throw PackValidationError.missingSchemaVersion }
        guard supportedSchemaVersions.contains(manifest.schemaVersion) else {
            throw PackValidationError.unsupportedSchemaVersion(manifest.schemaVersion)
        }
        guard !manifest.lang.isEmpty else { throw PackValidationError.missingLanguage }
        return manifest
    }

    /// Convenience: does this already-extracted directory hold a valid pack?
    public static func isValidPackDirectory(_ directory: URL) -> Bool {
        let manifestURL = directory.appendingPathComponent("manifest.json")
        guard let data = try? Data(contentsOf: manifestURL) else { return false }
        do {
            _ = try validateManifestJSON(data)
            return true
        } catch {
            return false
        }
    }

    /// Language code declared by a pack at `directory` (used to name the installed `<lang>.pack`),
    /// or `nil` if it is not a valid pack.
    public static func language(ofPackAt directory: URL) -> String? {
        let manifestURL = directory.appendingPathComponent("manifest.json")
        guard let data = try? Data(contentsOf: manifestURL),
              let manifest = try? validateManifestJSON(data) else { return nil }
        return manifest.lang
    }

    /// A sanitized, filesystem-friendly pack directory name for a language code, e.g. `ar` -> `ar.pack`.
    /// Only ASCII letters/digits are kept; anything else (or the empty result) falls back to `unknown`.
    public static func packDirectoryName(for language: String) -> String {
        let sanitized = language.filter { $0.isASCII && ($0.isLetter || $0.isNumber) }.lowercased()
        return "\(sanitized.isEmpty ? "unknown" : sanitized).pack"
    }
}
