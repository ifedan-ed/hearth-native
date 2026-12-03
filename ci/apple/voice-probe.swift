// The Talk app's voice messages on an iPhone (ci/apple/voice-probe.sh):
// a recording the web made in WebM, repackaged as CAF by the core
// (.work/apple-core/web-voice.caf, made by ci/apple/build-core.sh), must
// open in AVAudioPlayer and decode whole through AVAudioFile, on iOS
// itself (run in the simulator with simctl spawn). Prints what it found; exits 1 on any failure.
import AVFoundation
import Foundation

let path = CommandLine.arguments[1]
let url = URL(fileURLWithPath: path)
do {
    // Playback as the app does it: the player opens it and knows its length.
    let player = try AVAudioPlayer(contentsOf: url)
    guard player.prepareToPlay(), player.duration > 2.0, player.duration < 3.0 else {
        print("voice probe: the player read \(player.duration) s")
        exit(1)
    }
    // Every sample decodes: the codec takes the packets as the core wrote them.
    let file = try AVAudioFile(forReading: url)
    guard let buffer = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: AVAudioFrameCount(file.length)) else {
        print("voice probe: no buffer for \(file.length) frames")
        exit(1)
    }
    try file.read(into: buffer)
    let samples = UnsafeBufferPointer(start: buffer.floatChannelData![0], count: Int(buffer.frameLength))
    let loudest = samples.map { abs($0) }.max() ?? 0
    print("voice probe: \(player.duration) s, \(buffer.frameLength) frames at \(file.processingFormat.sampleRate) Hz, loudest \(loudest)")
    // The fake microphone's tone, not silence.
    exit(buffer.frameLength > 96_000 && loudest > 0.01 ? 0 : 1)
} catch {
    print("voice probe: \(error)")
    exit(1)
}
