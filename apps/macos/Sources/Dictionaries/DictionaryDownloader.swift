import Foundation
@preconcurrency import PoppyBridge

/// Downloads catalogue dictionary files on demand (only when the user presses Download)
/// with no identifying headers, into a temporary folder cleaned up by the caller after import.
public final class DictionaryDownloader: Sendable {
    public static let shared = DictionaryDownloader()
    private init() {}

    public func download(
        _ item: CatalogueItem,
        progress: @escaping @Sendable (Double) -> Void
    ) async throws -> URL {
        let tmp = FileManager.default.temporaryDirectory
            .appendingPathComponent("poppy-dict-dl-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: tmp, withIntermediateDirectories: true)

        let totalBytes = max(1, item.files.reduce(UInt64(0)) { $0 + $1.sizeBytes })
        var completedBytes: UInt64 = 0

        let config = URLSessionConfiguration.ephemeral
        config.httpAdditionalHeaders = [:]
        let session = URLSession(configuration: config)

        do {
            for file in item.files {
                try Task.checkCancellation()
                guard let url = URL(string: file.url) else {
                    throw NSError(
                        domain: "PoppyDictionaryDownload",
                        code: 400,
                        userInfo: [NSLocalizedDescriptionKey: "Invalid download URL for \(item.meta.title)."]
                    )
                }
                let (tempLocation, response) = try await session.download(from: url)
                if let http = response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
                    throw NSError(
                        domain: "PoppyDictionaryDownload",
                        code: http.statusCode,
                        userInfo: [NSLocalizedDescriptionKey: "Download failed for \(item.meta.title) (HTTP \(http.statusCode))."]
                    )
                }
                let fname = url.lastPathComponent
                let dest = tmp.appendingPathComponent(fname)
                if FileManager.default.fileExists(atPath: dest.path) {
                    try FileManager.default.removeItem(at: dest)
                }
                try FileManager.default.moveItem(at: tempLocation, to: dest)
                completedBytes += file.sizeBytes
                progress(min(1.0, Double(completedBytes) / Double(totalBytes)))
            }
            return tmp
        } catch {
            try? FileManager.default.removeItem(at: tmp)
            throw error
        }
    }
}
