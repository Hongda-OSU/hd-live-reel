import Foundation
import ImageCaptureCore

// Command-line helper called by the Rust core. Writes JSON to stdout and
// human-readable errors to stderr.

struct DeviceInfo: Encodable {
    let id: String
    let name: String
    let productKind: String
    let transportType: String
    let accessRestricted: Bool

    init(_ camera: ICCameraDevice) {
        id = camera.uuidString ?? ""
        name = camera.name ?? ""
        productKind = camera.productKind ?? ""
        transportType = camera.transportType ?? ""
        accessRestricted = camera.isAccessRestrictedAppleDevice
    }
}

func printJSON<T: Encodable>(_ value: T, pretty: Bool = true) {
    let encoder = JSONEncoder()
    encoder.outputFormatting =
        pretty ? [.prettyPrinted, .sortedKeys, .withoutEscapingSlashes] : [.withoutEscapingSlashes]
    encoder.dateEncodingStrategy = .iso8601
    let data = try! encoder.encode(value)
    FileHandle.standardOutput.write(data)
    FileHandle.standardOutput.write(Data("\n".utf8))
}

func fail(_ message: String, code: Int32 = 1) -> Never {
    FileHandle.standardError.write(Data("photos-helper: \(message)\n".utf8))
    exit(code)
}

/// Opens a session on the first connected device and runs `body` with it.
/// `wait`: see `CameraSession.open`.
func withSession(wait: CameraSession.Wait, _ body: (CameraSession) -> Void) {
    let browser = DeviceBrowser()
    defer { browser.stop() }
    // Right after another helper run releases the phone, it can take ~8 s
    // to show up again. Open it the moment it does: waiting for the
    // browser to settle first made the phone list its files without
    // folders in 5 of 10 runs, against 0 of 20 without the wait.
    guard let camera = browser.discover(timeout: 15, settle: false).first else {
        fail("no device found")
    }
    let session = CameraSession(camera: camera)
    do {
        try session.open(timeout: 120, wait: wait)
    } catch {
        fail("\(error)")
    }
    defer { session.close() }
    body(session)
}

let usage = """
    usage: photos-helper list-devices
           photos-helper list
           photos-helper download <id>... --to <dir>
           photos-helper thumbnails <id>... --to <dir> [--size <pixels>]
           photos-helper score <image file>...
           photos-helper durations <id>...
    """

/// Splits "<id>... --to <dir> [--size <n>]" into its parts.
func parseBatch(_ rest: [String]) -> (ids: [String], dir: URL, size: Int?) {
    var ids = rest
    var options: [String: String] = [:]
    for flag in ["--to", "--size"] {
        if let i = ids.firstIndex(of: flag) {
            guard i + 1 < ids.count else { fail(usage, code: 64) }
            options[flag] = ids[i + 1]
            ids.removeSubrange(i...i + 1)
        }
    }
    guard let dir = options["--to"], !ids.isEmpty else {
        fail(usage, code: 64)
    }
    let size = options["--size"].map { Int($0) ?? { fail(usage, code: 64) }() }
    return (ids, URL(fileURLWithPath: dir, isDirectory: true), size)
}

let args = Array(CommandLine.arguments.dropFirst())

switch args.first {
case "list-devices":
    let browser = DeviceBrowser()
    let cameras = browser.discover(timeout: 5)
    printJSON(cameras.map(DeviceInfo.init))
    browser.stop()
case "list":
    withSession(wait: .whole) { session in
        printJSON(Catalog.items(from: session.files))
    }
case "download":
    let batch = parseBatch(Array(args.dropFirst()))
    withSession(wait: .files(Set(batch.ids))) { session in
        printJSON(
            Downloader.download(ids: batch.ids, from: session.files, to: batch.dir, gone: { session.disconnected }))
    }
case "thumbnails":
    let batch = parseBatch(Array(args.dropFirst()))
    withSession(wait: .files(Set(batch.ids))) { session in
        printJSON(
            Thumbnails.fetch(
                ids: batch.ids, from: session.files, to: batch.dir, maxPixels: batch.size ?? 320
            ))
    }
case "durations":
    let ids = Array(args.dropFirst())
    guard !ids.isEmpty else { fail(usage, code: 64) }
    withSession(wait: .files(Set(ids))) { session in
        printJSON(Durations.fetch(ids: ids, from: session.files), pretty: false)
    }
case "score":
    let paths = Array(args.dropFirst())
    guard !paths.isEmpty else { fail(usage, code: 64) }
    // Compact: each feature print is hundreds of numbers.
    printJSON(Scoring.score(paths: paths), pretty: false)
case "-h", "--help":
    print(usage)
default:
    fail(usage, code: 64)
}
