// Settings > Copilot, as the web's (Settings.tsx): the model, Make
// pictures and the image model, web search, Show steps, instructions,
// memory, the voice answers are read aloud in, and what the Copilot may
// use (Mail, Files, Calendar, Notes) with Draft replies. Each control
// saves when changed, on Hearth; the chat's own settings (the composer's
// model, Show steps) follow.

import Foundation
import HearthCore
import Observation

@MainActor
@Observable
public final class CopilotSettingsModel {
    /// The settings as Hearth has them (nil until read).
    public private(set) var setup: CopilotSetup?
    /// The read-aloud models and their voices.
    public private(set) var voices: [CopilotVoiceModel] = []
    /// A failure in Hearth's words, shown once.
    public var failure: String?

    @ObservationIgnored private let chat: CopilotModel

    public init(chat: CopilotModel) {
        self.chat = chat
    }

    /// Reads the settings and voices from Hearth.
    public func load() async {
        do {
            setup = try await chat.core.setup()
            voices = (try? await chat.core.voices()) ?? []
        } catch {
            failure = CoreErrors.message(error)
        }
    }

    /// Saves one change; the chat's settings follow.
    public func save(_ change: CopilotSetupChange) async {
        do {
            setup = try await chat.core.setSetup(change: change)
            chat.reloadPrefs()
        } catch {
            failure = CoreErrors.message(error)
        }
    }

    /// A change of nothing, for one field to be set on.
    public static var none: CopilotSetupChange {
        CopilotSetupChange(
            model: nil, makePictures: nil, imageModel: nil, webSearch: nil, steps: nil, instructions: nil,
            memoryOn: nil, memory: nil, voiceModel: nil, voice: nil, mail: nil, files: nil, calendar: nil,
            notes: nil, draftReplies: nil)
    }
}
