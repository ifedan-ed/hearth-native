// Voice notes' words for Hearth Talk: the device's own recognition
// (SharedUI/OnDeviceSpeech, as Hearth's Quick capture uses), offered only
// where the device recognises speech itself; the test builds' sample
// recogniser; and Unicode's names of an emoji for the picker's search.

import Foundation
import TalkKit

struct DeviceRecognizer: VoiceRecognizer {
    var available: Bool { OnDeviceSpeech.available }

    func words(of file: URL) async throws -> String {
        try await OnDeviceSpeech.words(of: file)
    }
}

/// The test builds' sample chats: fixed words, so Transcribe and its
/// setting can be seen on simulators, which recognise nothing on device.
struct SampleRecognizer: VoiceRecognizer {
    var available: Bool { true }

    func words(of file: URL) async throws -> String {
        try await Task.sleep(for: .milliseconds(400))
        return "Running ten minutes late, save me a seat on the train!"
    }
}

/// Unicode's names of an emoji, for the picker's search in words.
enum EmojiNames {
    @Sendable static func words(_ emoji: String) -> String {
        emoji.applyingTransform(.toUnicodeName, reverse: false) ?? ""
    }
}
