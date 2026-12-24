// The system's own video effects in Talk's calls: Portrait (a blurred
// background), Studio Light and the others of Control Center. The system
// draws them into the camera's picture before Talk gets it, so they are in
// what is sent, and nothing here looks at the picture. An app with the
// voip background mode is offered them (Info.plist); what is left to the
// app is a camera format that can carry them. LiveKit takes the format
// nearest to 720p without looking at that, so the format is chosen here.

import AVFoundation
import LiveKit

enum CameraEffects {
    /// Calls send 720p at 30 pictures a second (LiveKit's own defaults).
    private static let width: Int32 = 1280
    private static let height: Int32 = 720
    private static let rate = 30.0

    /// How to open the camera at [wanted] (nil: a call's first camera, one
    /// plugged into an iPad before the front one, as LiveKit has it): with
    /// a format that can show Portrait where that camera has one, else as
    /// LiveKit chooses.
    static func options(_ wanted: AVCaptureDevice.Position? = nil) async -> CameraCaptureOptions {
        let devices = (try? await CameraCapturer.captureDevices()) ?? []
        let position = wanted ?? (devices.contains { $0.position == .unspecified } ? .unspecified : .front)
        // The device LiveKit takes for a position: the first of its list.
        let device = devices.first { $0.position == position }
        return CameraCaptureOptions(position: position, preferredFormat: device.flatMap(portraitFormat(of:)))
    }

    /// The format nearest to 720p, of its shape and no smaller, that shows
    /// Portrait at a call's rate.
    private static func portraitFormat(of device: AVCaptureDevice) -> AVCaptureDevice.Format? {
        func size(_ format: AVCaptureDevice.Format) -> CMVideoDimensions {
            CMVideoFormatDescriptionGetDimensions(format.formatDescription)
        }
        return device.formats
            .filter { format in
                let its = size(format)
                guard format.isPortraitEffectSupported, its.width >= width, its.width * height == its.height * width else { return false }
                guard let portrait = format.videoFrameRateRangeForPortraitEffect else { return false }
                return portrait.minFrameRate <= rate && portrait.maxFrameRate >= rate
                    && format.videoSupportedFrameRateRanges.contains { $0.minFrameRate <= rate && $0.maxFrameRate >= rate }
            }
            .min { size($0).width < size($1).width }
    }

    /// The camera now open can show Portrait.
    static func offered(on track: VideoTrack?) -> Bool {
        let capturer = (track as? LocalVideoTrack)?.capturer as? CameraCapturer
        return capturer?.device?.activeFormat.isPortraitEffectSupported ?? false
    }

    /// The system's panel, where the person turns an effect on or off (an
    /// app cannot do it itself).
    static func show() {
        AVCaptureDevice.showSystemUserInterface(.videoEffects)
    }
}
