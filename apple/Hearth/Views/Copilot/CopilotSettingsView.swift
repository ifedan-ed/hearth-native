// Settings > Copilot, as the web's settings page (Settings.tsx): Model,
// Make pictures and Image model, Web search, Show steps, Instructions,
// Use memory and Memory, Read answers aloud and Voice, and Uses (Mail,
// Files, Calendar, contacts and tasks, Notes) with Draft replies to new
// mail. Each control saves when changed; the texts with Save.

import HearthCore
import HearthKit
import SwiftUI

struct CopilotSettingsView: View {
    @State private var model: CopilotSettingsModel
    @State private var instructions = ""
    @State private var memory = ""

    init(chat: CopilotModel) {
        _model = State(initialValue: CopilotSettingsModel(chat: chat))
    }

    var body: some View {
        Form {
            if let s = model.setup {
                if !s.available {
                    Text("Not available").foregroundStyle(.secondary)
                } else {
                    content(s)
                }
            } else {
                ProgressView()
            }
        }
        .navigationTitle("Copilot")
        .task {
            await model.load()
            instructions = model.setup?.instructions ?? ""
            memory = model.setup?.memory ?? ""
        }
        .alert(model.failure ?? "", isPresented: Binding(get: { model.failure != nil }, set: { if !$0 { model.failure = nil } })) {
            Button("OK") { model.failure = nil }
        }
        .accessibilityIdentifier("copilot.settings")
    }

    /// One change saved.
    private func save(_ f: (inout CopilotSetupChange) -> Void) {
        var c = CopilotSettingsModel.none
        f(&c)
        Task { await model.save(c) }
    }

    @ViewBuilder private func content(_ s: CopilotSetup) -> some View {
        Section {
            Picker("Model", selection: Binding(get: { s.model }, set: { m in save { $0.model = m } })) {
                Text("Default (\(s.defaultModel))").tag("instance")
                if s.model != "instance", !s.models.contains(s.model), s.model != s.defaultModel {
                    Text(s.model).tag(s.model)
                }
                ForEach(s.models, id: \.self) { Text($0).tag($0) }
            }
            .accessibilityIdentifier("copilot.settings.model")
            if !s.defaultImageModel.isEmpty {
                Toggle("Make pictures", isOn: Binding(get: { s.makePictures }, set: { v in save { $0.makePictures = v } }))
                if s.makePictures {
                    Picker("Image model", selection: Binding(get: { s.imageModel }, set: { m in save { $0.imageModel = m } })) {
                        Text("Default (\(s.defaultImageModel))").tag("instance")
                        ForEach(s.imageModels, id: \.self) { Text($0).tag($0) }
                    }
                }
            }
            if s.webSearchPossible {
                Toggle("Web search", isOn: Binding(get: { s.webSearch }, set: { v in save { $0.webSearch = v } }))
                    .accessibilityIdentifier("copilot.settings.web")
            }
            Picker("Show steps", selection: Binding(get: { s.steps }, set: { v in save { $0.steps = v } })) {
                Text("Summary").tag(CopilotSteps.summary)
                Text("Listed").tag(CopilotSteps.listed)
                Text("Hidden").tag(CopilotSteps.hidden)
            }
            .accessibilityIdentifier("copilot.showSteps")
        }
        Section("Instructions") {
            TextField("Instructions", text: $instructions, axis: .vertical)
                .lineLimit(3...10)
                .accessibilityIdentifier("copilot.settings.instructions")
            Button("Save") { save { $0.instructions = instructions } }
                .disabled(instructions == s.instructions)
                .accessibilityIdentifier("copilot.settings.instructions.save")
        }
        Section {
            Toggle("Use memory", isOn: Binding(get: { s.memoryOn }, set: { v in save { $0.memoryOn = v } }))
                .accessibilityIdentifier("copilot.settings.memoryOn")
            if s.memoryOn {
                TextField("Memory", text: $memory, axis: .vertical)
                    .lineLimit(3...10)
                    .accessibilityIdentifier("copilot.settings.memory")
                HStack {
                    Button("Save") { save { $0.memory = memory } }.disabled(memory == s.memory)
                    Spacer()
                    Button("Empty", role: .destructive) {
                        memory = ""
                        save { $0.memory = "" }
                    }
                    .disabled(s.memory.isEmpty)
                }
                .buttonStyle(.borderless)
            }
        }
        if !model.voices.isEmpty {
            Section {
                Picker("Read answers aloud", selection: Binding(get: { s.voiceModel == "reader" ? "instance" : s.voiceModel }, set: { m in
                    save {
                        $0.voiceModel = m == "instance" ? "reader" : m
                        $0.voice = m == "instance" ? "" : (model.voices.first { $0.name == m }?.voices.first?.id ?? "")
                    }
                })) {
                    Text("My Reader voice").tag("instance")
                    ForEach(model.voices, id: \.name) { Text($0.name).tag($0.name) }
                }
                if s.voiceModel != "reader", let voices = model.voices.first(where: { $0.name == s.voiceModel })?.voices {
                    Picker("Voice", selection: Binding(get: { s.voice }, set: { v in save { $0.voice = v } })) {
                        ForEach(voices, id: \.id) { Text($0.label).tag($0.id) }
                    }
                }
            }
        }
        Section("Uses") {
            Toggle("Mail", isOn: Binding(get: { s.mail }, set: { v in save { $0.mail = v } }))
            Toggle("Files", isOn: Binding(get: { s.files }, set: { v in save { $0.files = v } }))
            Toggle("Calendar, contacts and tasks", isOn: Binding(get: { s.calendar }, set: { v in save { $0.calendar = v } }))
            Toggle("Notes", isOn: Binding(get: { s.notes }, set: { v in save { $0.notes = v } }))
            if s.mail {
                Toggle("Draft replies to new mail", isOn: Binding(get: { s.draftReplies }, set: { v in save { $0.draftReplies = v } }))
            }
        }
    }
}
