// For the UI tests alone (HEARTH_TEST_SEAMS): a share left in the box as
// the share extension leaves one, and a photo's worth of one colour to
// attach. The simulator's share sheet is driven once, for a link
// (testShareSheet); the files' flows start from here.

#if HEARTH_TEST_SEAMS
import ShareKit
import SwiftUI
import UIKit

enum TestShares {
    private static var environment: [String: String] { ProcessInfo.processInfo.environment }
    /// Once per process: Talk may start again over a server just typed.
    @MainActor private static var prepared = false

    /// The attach sheet's recent photos are one of ``photo()``
    /// (HEARTH_TEST_PHOTO).
    static var givesPhoto: Bool { environment["HEARTH_TEST_PHOTO"] == "1" }

    /// Empties the box for a fresh start (HEARTH_TEST_RESET), then leaves
    /// the share asked for (HEARTH_TEST_SHARE): "link", or "files", the
    /// photo and a text file with words.
    @MainActor
    static func prepare(_ box: ShareBox) {
        guard !prepared else { return }
        prepared = true
        if LaunchSettings.testReset { box.removeAll() }
        do {
            switch environment["HEARTH_TEST_SHARE"] {
            case "link": try leave("https://example.com/bread", [], in: box)
            case "files": try leave("For Saturday", [("hills.png", photo()), ("Plan.txt", Data("Bring the cool box".utf8))], in: box)
            default: break
            }
        } catch {
            fatalError("the test's share: \(error)")
        }
    }

    private static func leave(_ text: String, _ files: [(name: String, data: Data)], in box: ShareBox) throws {
        let id = try box.begin()
        let staged = try files.map { file -> StagedShare in
            let folder = box.folder(id).appendingPathComponent(UUID().uuidString, isDirectory: true)
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let url = folder.appendingPathComponent(file.name)
            try file.data.write(to: url)
            return StagedShare(file: url, name: file.name, kind: .file)
        }
        _ = try box.keep(id, text: text, files: staged)
    }

    /// An orange picture (210, 110, 40) with a grain, so that it is
    /// megabytes and takes its time to send, as a camera's does.
    static func photo() -> Data {
        let (width, height) = (2000, 1500)
        var pixels = [UInt8](repeating: 255, count: width * height * 4)
        var random: UInt64 = 1
        for i in 0..<width * height {
            random = random &* 6_364_136_223_846_793_005 &+ 1_442_695_040_888_963_407
            let grain = Int(random >> 40)
            pixels[i * 4] = UInt8(210 + (grain & 15) - 8)
            pixels[i * 4 + 1] = UInt8(110 + (grain >> 4 & 15) - 8)
            pixels[i * 4 + 2] = UInt8(40 + (grain >> 8 & 15) - 8)
        }
        let image = pixels.withUnsafeMutableBytes { bytes in
            CGContext(data: bytes.baseAddress, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                      space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)?.makeImage()
        }
        guard let image, let data = UIImage(cgImage: image).pngData() else { fatalError("no test photo") }
        return data
    }
}

/// The attach sheet's recent photos in a test: the one orange picture.
struct TestPhoto: PhotoSource {
    func recent(limit: Int) async -> [String] { ["orange"] }
    func thumbnail(_ id: String, side: CGFloat) async -> Image? { UIImage(data: TestShares.photo()).map { Image(uiImage: $0) } }
    func export(_ id: String) async -> PickedFile? { PickedFile.write(TestShares.photo(), name: "hills.png") }
}
#endif
