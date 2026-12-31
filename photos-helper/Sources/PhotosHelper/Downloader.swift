import Foundation
import ImageCaptureCore

struct DownloadResult: Encodable {
    let id: String
    let path: String?
    /// Local path of the paired Live Photo video.
    let videoPath: String?
    let error: String?
}

enum Downloader {
    private static let perFileTimeout: TimeInterval = 300

    /// Copies each item (and its Live Photo video) to `<dir>/<folder>/<name>`.
    /// Failures are reported per item so one bad file does not sink the batch.
    /// Once `gone` says the phone was unplugged, nothing waits for it: each
    /// file left would otherwise sit out its whole timeout.
    static func download(
        ids: [String], from files: [ICCameraFile], to dir: URL, gone: () -> Bool
    ) -> [DownloadResult] {
        let index = Dictionary(files.map { (Catalog.id(of: $0), $0) }, uniquingKeysWith: { first, _ in first })
        return ids.map { id in
            guard let file = index[id] else {
                return DownloadResult(id: id, path: nil, videoPath: nil, error: "not found on device")
            }
            do {
                let path = try fetch(file, to: dir, gone: gone)
                let videoPath = try Catalog.pairedVideo(of: file).map { try fetch($0, to: dir, gone: gone) }
                return DownloadResult(id: id, path: path, videoPath: videoPath, error: nil)
            } catch {
                return DownloadResult(id: id, path: nil, videoPath: nil, error: "\(error)")
            }
        }
    }

    private static func fetch(_ file: ICCameraFile, to dir: URL, gone: () -> Bool) throws -> String {
        let folder = dir.appendingPathComponent(file.parentFolder?.name ?? "", isDirectory: true)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

        let name = file.name ?? ""
        let target = folder.appendingPathComponent(name)
        // Already here in full, from an earlier add: a clip may be playing
        // from this copy, the only one on the Mac, so it is left alone.
        if size(of: target) == file.fileSize {
            return target.path
        }
        if gone() {
            throw HelperError("\(name): the iPhone was disconnected")
        }

        // The .overwrite option is ignored for iPhones (a repeat download
        // becomes "IMG_0001 1.HEIC"), and a download can fail or come back
        // short. It lands in a folder of its own and takes the target's
        // place only once it is whole.
        let incoming = folder.appendingPathComponent(".incoming-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: incoming, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: incoming) }

        var finished = false
        var savedName: String?
        var failure: Error?
        file.requestDownload(options: [.downloadsDirectoryURL: incoming]) { name, error in
            // Hop to main so the spinning run loop sees the result.
            DispatchQueue.main.async {
                savedName = name
                failure = error
                finished = true
            }
        }
        RunLoop.main.spin(until: Date().addingTimeInterval(perFileTimeout)) { finished || gone() }

        if !finished, gone() {
            throw HelperError("\(name): the iPhone was disconnected")
        }
        if let failure {
            throw HelperError("\(name): download failed: \(failure)")
        }
        guard finished, let savedName else {
            throw HelperError("\(name): download timed out")
        }

        let url =
            savedName.hasPrefix("/")
            ? URL(fileURLWithPath: savedName)
            : incoming.appendingPathComponent(savedName)
        let got = size(of: url)
        // With "Optimize iPhone Storage" the full original may be in iCloud
        // only, and the device hands over something smaller.
        guard got == file.fileSize else {
            throw HelperError(
                "\(name): got \(got ?? -1) of \(file.fileSize) bytes; the original may be in iCloud only, open it on the iPhone first"
            )
        }
        if FileManager.default.fileExists(atPath: target.path) {
            try FileManager.default.removeItem(at: target)
        }
        try FileManager.default.moveItem(at: url, to: target)
        return target.path
    }

    /// The size of the file at `url` in bytes, if there is one.
    private static func size(of url: URL) -> Int64? {
        (try? FileManager.default.attributesOfItem(atPath: url.path)[.size] as? NSNumber)?.int64Value
    }
}
