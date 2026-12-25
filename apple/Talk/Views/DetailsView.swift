// A chat's details (the web's Chat details), as a sheet over the chat:
// Mute (Hearth keeps it for the person, on every device), a group's name
// and picture, its members (Add people; Remove for its owner; Leave), and
// the photos and videos, files and voice messages sent in it.

import HearthKit
import PhotosUI
import QuickLook
import SwiftUI
import TalkKit

struct DetailsView: View {
    @State var model: DetailsModel
    /// The group was left: the chat closes too.
    let left: () -> Void
    /// Scheduled messages chosen: the chat opens its list.
    var scheduled: () -> Void = {}
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colours) private var colours
    @State private var name = ""
    @State private var picture: PhotosPickerItem?
    @State private var adding = false
    /// Leave waits to be confirmed, as it does from the list and on the web.
    @State private var leaving = false
    /// Delete chat waits to be confirmed too.
    @State private var deleting = false
    @State private var preview: URL?

    var body: some View {
        NavigationStack {
            List {
                if let chat = model.chat {
                    Section {
                        VStack(spacing: 8) {
                            ChatAvatar(chat: chat, size: 88)
                            Text(chat.name).font(.title3.weight(.semibold)).accessibilityIdentifier("details.name")
                            if chat.kind == .group {
                                HStack {
                                    PhotosPicker(chat.picture > 0 ? "Change picture" : "Add picture", selection: $picture, matching: .images)
                                    if chat.picture > 0 { Button("Remove", role: .destructive) { Task { await model.setPicture(path: nil, mime: "") } } }
                                }
                                .buttonStyle(.borderless)
                            }
                        }
                        .frame(maxWidth: .infinity)
                    }
                    Section {
                        Toggle("Mute", isOn: Binding(get: { chat.muted }, set: { on in Task { await model.setMuted(on) } }))
                            .accessibilityIdentifier("details.mute")
                        if chat.scheduled > 0 {
                            Button(action: scheduled) {
                                LabeledContent("Scheduled messages", value: "\(chat.scheduled)")
                            }
                            .foregroundStyle(.primary)
                            .accessibilityIdentifier("details.scheduled")
                        }
                        if chat.kind == .group {
                            HStack {
                                TextField("Name", text: $name).accessibilityIdentifier("details.nameField")
                                Button("Save") { Task { await model.setAbout(name: name.trimmingCharacters(in: .whitespaces), description: "") } }
                                    .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty || name == chat.name)
                                    .accessibilityIdentifier("details.save")
                            }
                        }
                    }
                    if chat.kind != .own {
                        Section("Members") {
                            ForEach(model.members) { m in
                                HStack {
                                    Text(m.name)
                                    if m.owner { Text("Owner").font(.footnote).foregroundStyle(.secondary) }
                                    Spacer()
                                    if chat.kind == .group && model.owning && m.userId != model.me {
                                        Button("Remove", role: .destructive) { Task { await model.remove(m) } }
                                            .buttonStyle(.borderless)
                                            .accessibilityIdentifier("details.remove.\(m.name)")
                                    }
                                }
                                .accessibilityIdentifier("details.member.\(m.name)")
                            }
                            if chat.kind == .group {
                                Button { adding = true } label: { Label("Add people", image: "ic_people_add") }
                                    .accessibilityIdentifier("details.add")
                            }
                        }
                    }
                    Section {
                        Picker("Media", selection: Binding(get: { model.kind }, set: { k in Task { await model.show(k) } })) {
                            Text("Photos and videos").tag(ChatMediaKind.media)
                            Text("Files").tag(ChatMediaKind.file)
                            Text("Voice messages").tag(ChatMediaKind.voice)
                        }
                        .pickerStyle(.segmented)
                        .accessibilityIdentifier("details.mediaKind")
                        if model.media.isEmpty { Text("None").foregroundStyle(.secondary) }
                        ForEach(model.media) { m in
                            Button { Task { preview = try? await model.attachment(m) } } label: {
                                Label(m.summary, image: model.kind == .media ? "ic_image" : "ic_document").lineLimit(1)
                            }
                            .accessibilityIdentifier("details.media.\(m.key)")
                        }
                    }
                    if let error = model.error {
                        Text(error).foregroundStyle(Color(colours.danger))
                    }
                    if chat.kind == .group {
                        // Asked first: one tap left the group for good
                        // (an owner's too), where the list and the web ask.
                        Button("Leave", role: .destructive) { leaving = true }
                            .accessibilityIdentifier("details.leave")
                            .confirmationDialog("Leave \(chat.name)?", isPresented: $leaving, titleVisibility: .visible) {
                                Button("Leave", role: .destructive) {
                                    Task { if await model.leave() { dismiss(); left() } }
                                }
                                .accessibilityIdentifier("details.leave.confirm")
                            }
                    }
                    Button("Delete chat", role: .destructive) { deleting = true }
                        .accessibilityIdentifier("details.delete")
                        .confirmationDialog("Delete \(chat.name)?", isPresented: $deleting, titleVisibility: .visible) {
                            if chat.owner {
                                Button("Delete for everyone", role: .destructive) { delete(forEveryone: true) }
                            }
                            Button("Delete for me", role: .destructive) { delete(forEveryone: false) }
                                .accessibilityIdentifier("details.delete.me")
                        }
                }
            }
            .navigationTitle("Chat details")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .topBarTrailing) { Button("Done") { dismiss() }.accessibilityIdentifier("details.done") } }
            .task {
                name = model.chat?.name ?? ""
                await model.load()
            }
            .onChange(of: picture) { _, item in
                guard let item else { return }
                Task {
                    if let f = await PickedFile.from(item) { await model.setPicture(path: f.path, mime: f.mime) }
                    picture = nil
                }
            }
            .sheet(isPresented: $adding) { AddPeopleSheet(model: model) }
            .quickLookPreview($preview)
        }
    }

    /// Deletes the chat; it and its details close.
    private func delete(forEveryone: Bool) {
        Task { if await model.delete(forEveryone: forEveryone) { dismiss(); left() } }
    }
}

/// Add people: Hearth's people found by name, one tap adds.
struct AddPeopleSheet: View {
    let model: DetailsModel
    @Environment(\.dismiss) private var dismiss
    @State private var query = ""
    @State private var found: [Person] = []

    var body: some View {
        NavigationStack {
            List(found, id: \.userId) { p in
                Button(p.name) { Task { await model.add(p); dismiss() } }.accessibilityIdentifier("add.\(p.name)")
            }
            .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Search people")
            .task(id: query) { found = query.isEmpty ? [] : await model.people(query) }
            .navigationTitle("Add people")
            .navigationBarTitleDisplayMode(.inline)
        }
    }
}
