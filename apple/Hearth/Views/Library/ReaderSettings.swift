// Settings > Reader (iPhone and iPad): read aloud's voice (the system's
// voices on this device; Automatic is the system's voice for the book's
// language) and speed (0.5 to 3 times), kept by the core on this device.

#if os(iOS)
import AVFoundation
import HearthCore
import HearthKit
import SwiftUI

struct ReaderSettingsSection: View {
    let core: any HearthProtocol
    @State private var settings: SpeechSettings
    /// The device's voices, by language then name (novelty voices left out).
    private let voices = AVSpeechSynthesisVoice.speechVoices()
        .filter { !$0.voiceTraits.contains(.isNoveltyVoice) }
        .sorted { ($0.language, $0.name) < ($1.language, $1.name) }

    init(core: any HearthProtocol) {
        self.core = core
        // The core's defaults when its settings cannot be read.
        _settings = State(initialValue: (try? core.readerSpeech()) ?? SpeechSettings(voice: "", speed: 1))
    }

    var body: some View {
        Section("Reader") {
            Picker("Voice", selection: binding(\.voice)) {
                Text("Automatic").tag("")
                ForEach(voices, id: \.identifier) { v in
                    Text("\(v.name) · \(Locale.current.localizedString(forIdentifier: v.language) ?? v.language)")
                        .tag(v.identifier)
                }
            }
            .pickerStyle(.navigationLink)
            .accessibilityIdentifier("settings.reader.voice")
            LabeledContent("Speed") {
                HStack {
                    Slider(value: binding(\.speed), in: SpeechRate.slowest...SpeechRate.fastest, step: 0.25)
                        .accessibilityIdentifier("settings.reader.speed")
                    Text(settings.speed.formatted(.number.precision(.fractionLength(0...2))) + "×")
                        .monospacedDigit()
                        .frame(minWidth: 44, alignment: .trailing)
                }
            }
        }
    }

    /// A setting's binding: a change is kept by the core at once.
    private func binding<T>(_ key: WritableKeyPath<SpeechSettings, T>) -> Binding<T> {
        Binding(get: { settings[keyPath: key] }, set: { v in
            settings[keyPath: key] = v
            try? core.readerSetSpeech(settings: settings)
        })
    }
}
#endif
