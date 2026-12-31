import Foundation
import ImageCaptureCore

struct HelperError: Error, CustomStringConvertible {
    let description: String
    init(_ description: String) { self.description = description }
}

/// An open session on one camera device. Use `open` before reading files.
final class CameraSession: NSObject, ICCameraDeviceDelegate {
    let camera: ICCameraDevice
    private var ready = false
    private var openError: Error?
    /// The device went away after the session opened.
    private(set) var disconnected = false

    init(camera: ICCameraDevice) {
        self.camera = camera
    }

    /// What `open` waits for once the device reports its catalog complete.
    enum Wait {
        /// Every file the phone sends, late batch included, for listing.
        case whole
        /// These ids, or every file if one is missing, for lookups.
        case files(Set<String>)
    }

    /// Opens the session and waits until the device has sent its full
    /// catalog, then for a late batch (see `awaitLateFiles`) as `wait` says.
    func open(timeout: TimeInterval, wait: Wait) throws {
        camera.delegate = self
        let deadline = Date().addingTimeInterval(timeout)

        // An unlocked iPhone still reports "passcode locked" on the first
        // request; that request is what makes it lift the restriction, so
        // wait for the restriction to clear and try once more.
        for attempt in 1...2 {
            openError = nil
            camera.requestOpenSession()
            // The phone sometimes stops sending its catalog part way (seen as
            // "0 Preflighted" in ptpcamerad's log) and never recovers until
            // it is plugged in again, so give up once it stops progressing.
            var progress = catalogProgress
            var lastProgress = Date()
            RunLoop.main.spin(until: deadline) {
                if self.catalogProgress != progress {
                    progress = self.catalogProgress
                    lastProgress = Date()
                }
                return self.catalogComplete || self.openError != nil
                    || Date().timeIntervalSince(lastProgress) > Self.stallTimeout
            }
            // Stuck before ready is an error; stuck after it, short of 100%,
            // means what arrived is all the phone will send.
            if !ready && openError == nil && Date() < deadline {
                throw HelperError(
                    "iPhone stopped sending its photo list; unlock it or plug it in again, then try again")
            }
            guard let error = openError else { break }

            if attempt == 1 && Self.isPasscodeLocked(error) {
                RunLoop.main.spin(until: min(deadline, Date().addingTimeInterval(3))) {
                    !self.camera.isAccessRestrictedAppleDevice
                }
                if !camera.isAccessRestrictedAppleDevice { continue }
            }
            if Self.isPasscodeLocked(error) {
                throw HelperError("iPhone is locked; unlock it and try again")
            }
            throw HelperError("could not open session: \(error)")
        }
        guard ready else {
            throw HelperError("timed out waiting for the device catalog")
        }
        switch wait {
        case .whole:
            awaitLateFiles(until: deadline)
        case .files(let ids):
            awaitLateFiles(until: deadline) { ids.isSubset(of: self.files.map(Catalog.id(of:))) }
        }
        if let error = openError { throw HelperError("could not read the photo list: \(error)") }
        // A session opened late lists every file without its folder (see
        // `withSession`), so ids match nothing; the caller tries again.
        if !files.isEmpty && files.allSatisfy({ $0.parentFolder == nil }) {
            throw HelperError("iPhone listed its photos without folders")
        }
    }

    /// On the first session after the phone is plugged in, it reports a
    /// complete catalog at 100% with only part of the files (0 to ~800 of
    /// 2,387 seen) and sends the rest about 2 s later (1.9 and 2.5 s seen).
    /// Nothing tells that apart from a whole catalog at "ready", so a
    /// listing waits until files have stopped arriving for `settleTime`,
    /// and a lookup until then or until `found` says its files are in.
    private func awaitLateFiles(until deadline: Date, found: () -> Bool = { false }) {
        RunLoop.main.spin(until: deadline) {
            found() || self.openError != nil
                || Date().timeIntervalSince(self.lastArrival) > Self.settleTime
        }
    }

    private static let settleTime: TimeInterval = 4

    /// When files last arrived, or the catalog was reported ready.
    private var lastArrival = Date.distantPast

    /// How long the catalog may go without progress before the phone counts
    /// as stuck.
    private static let stallTimeout: TimeInterval = 15

    /// "Ready" can come long before the catalog does: with Apple's group
    /// enumeration the phone reports ready at 0%, a few dozen files in,
    /// and reading then lists only the newest. Wait for 100%.
    private var catalogComplete: Bool {
        ready && camera.contentCatalogPercentCompleted >= 100
    }

    /// Changes whenever the device sends more of its catalog.
    private var catalogProgress: [Int] {
        [camera.contentCatalogPercentCompleted, camera.mediaFiles?.count ?? 0]
    }

    private static func isPasscodeLocked(_ error: Error) -> Bool {
        let error = error as NSError
        // ICReturnDeviceIsPasscodeLocked in ImageCaptureConstants.h
        return error.domain == ICErrorDomain && error.code == -9943
    }

    func close() {
        camera.requestCloseSession()
    }

    var files: [ICCameraFile] {
        (camera.mediaFiles ?? []).compactMap { $0 as? ICCameraFile }
    }

    // MARK: ICDeviceDelegate

    func device(_ device: ICDevice, didOpenSessionWithError error: Error?) {
        if let error { openError = error }
    }

    func device(_ device: ICDevice, didCloseSessionWithError error: Error?) {}

    func didRemove(_ device: ICDevice) {
        openError = HelperError("device was disconnected")
        disconnected = true
    }

    // MARK: ICCameraDeviceDelegate

    func deviceDidBecomeReady(withCompleteContentCatalog device: ICCameraDevice) {
        ready = true
        lastArrival = Date()
    }

    func cameraDevice(_ camera: ICCameraDevice, didAdd items: [ICCameraItem]) {
        lastArrival = Date()
    }
    func cameraDevice(_ camera: ICCameraDevice, didRemove items: [ICCameraItem]) {}
    func cameraDevice(
        _ camera: ICCameraDevice, didReceiveThumbnail thumbnail: CGImage?, for item: ICCameraItem, error: Error?
    ) {}
    func cameraDevice(
        _ camera: ICCameraDevice, didReceiveMetadata metadata: [AnyHashable: Any]?, for item: ICCameraItem,
        error: Error?
    ) {}
    func cameraDevice(_ camera: ICCameraDevice, didRenameItems items: [ICCameraItem]) {}
    func cameraDeviceDidChangeCapability(_ camera: ICCameraDevice) {}
    func cameraDevice(_ camera: ICCameraDevice, didReceivePTPEvent eventData: Data) {}
    func cameraDeviceDidRemoveAccessRestriction(_ device: ICDevice) {}
    func cameraDeviceDidEnableAccessRestriction(_ device: ICDevice) {}
}
