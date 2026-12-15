// Speech recognised on this device alone (Speech's SFSpeechRecognizer
// with requiresOnDeviceRecognition), for Hearth's Quick capture and
// Hearth Talk's voice notes: a file is decoded to PCM here and fed to
// the recogniser, so any file AVFoundation reads is understood (AAC, the
// web's WebM voice notes repackaged as CAF by the core, WAV). Nothing leaves the
// device. Compiled into Hearth, its share sheet and Hearth Talk.

import AVFoundation
import Speech

enum OnDeviceSpeech {
    /// The device recognises speech on the device itself.
    static var available: Bool {
        SFSpeechRecognizer()?.supportsOnDeviceRecognition == true
    }

    /// The file's words ("" where it cannot, or is not allowed to).
    static func words(of file: URL) async throws -> String {
        let allowed = await withCheckedContinuation { done in
            SFSpeechRecognizer.requestAuthorization { done.resume(returning: $0 == .authorized) }
        }
        guard allowed, let recogniser = SFSpeechRecognizer(), recogniser.supportsOnDeviceRecognition else { return "" }
        let request = SFSpeechAudioBufferRecognitionRequest()
        request.requiresOnDeviceRecognition = true
        request.shouldReportPartialResults = false
        request.addsPunctuation = true
        // The whole file as PCM, in its own processing format.
        let audio = try AVAudioFile(forReading: file)
        let chunk: AVAudioFrameCount = 16_384
        while audio.framePosition < audio.length {
            guard let buffer = AVAudioPCMBuffer(pcmFormat: audio.processingFormat, frameCapacity: chunk) else { break }
            try audio.read(into: buffer, frameCount: chunk)
            if buffer.frameLength == 0 { break }
            request.append(buffer)
        }
        request.endAudio()
        /// Answered once: the recogniser may call again after its final result.
        final class Once: @unchecked Sendable { var answered = false }
        return await withCheckedContinuation { done in
            let once = Once()
            recogniser.recognitionTask(with: request) { result, error in
                guard !once.answered else { return }
                if let result, result.isFinal {
                    once.answered = true
                    done.resume(returning: result.bestTranscription.formattedString)
                } else if error != nil {
                    once.answered = true
                    done.resume(returning: "")
                }
            }
        }
    }
}
