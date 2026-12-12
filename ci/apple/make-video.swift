// ci/apple/make-video.swift OUT.mov - a video for the share tests
// (testShareAVideoAndAPhotoToFiles): eight seconds of 1280x720 noise in
// H.264 at 40 Mbit/s, so a film from Photos is several upload chunks
// (10 MiB each) as a phone's are. Noise, because anything plainer
// compresses to a few hundred kilobytes. Run by ci/apple/ui-tests.sh with
// `swift` on the Mac.

import AVFoundation
import Foundation

let out = URL(fileURLWithPath: CommandLine.arguments[1])
try? FileManager.default.removeItem(at: out)
let width = 1280, height = 720, fps: Int32 = 30, frames = 240
let writer = try AVAssetWriter(outputURL: out, fileType: .mov)
let input = AVAssetWriterInput(mediaType: .video, outputSettings: [
    AVVideoCodecKey: AVVideoCodecType.h264,
    AVVideoWidthKey: width,
    AVVideoHeightKey: height,
    AVVideoCompressionPropertiesKey: [AVVideoAverageBitRateKey: 40_000_000],
])
input.expectsMediaDataInRealTime = false
let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
    kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
    kCVPixelBufferWidthKey as String: width,
    kCVPixelBufferHeightKey as String: height,
])
writer.add(input)
guard writer.startWriting() else { fatalError("writer: \(String(describing: writer.error))") }
writer.startSession(atSourceTime: .zero)
for n in 0..<frames {
    while !input.isReadyForMoreMediaData { usleep(1000) }
    guard let pool = adaptor.pixelBufferPool else { fatalError("no pixel buffer pool") }
    var buffer: CVPixelBuffer?
    CVPixelBufferPoolCreatePixelBuffer(nil, pool, &buffer)
    guard let buffer else { fatalError("no pixel buffer") }
    CVPixelBufferLockBaseAddress(buffer, [])
    arc4random_buf(CVPixelBufferGetBaseAddress(buffer)!, CVPixelBufferGetBytesPerRow(buffer) * height)
    CVPixelBufferUnlockBaseAddress(buffer, [])
    adaptor.append(buffer, withPresentationTime: CMTime(value: CMTimeValue(n), timescale: fps))
}
input.markAsFinished()
let done = DispatchSemaphore(value: 0)
writer.finishWriting { done.signal() }
done.wait()
guard writer.status == .completed else { fatalError("writer: \(String(describing: writer.error))") }
let size = (try FileManager.default.attributesOfItem(atPath: out.path)[.size] as? Int) ?? 0
print("video \(out.lastPathComponent): \(size) bytes")
