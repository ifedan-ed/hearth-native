// The chats' history, as the web's (History.tsx, HistoryDialogs.tsx):
// Search chats (the person's own questions and answers, the match
// marked), Pinned, the folders (each a disclosure with its chats; its
// menu: New chat, Project, Rename, Delete folder), the other chats, and
// the Archive. A chat's menu (a long press, a swipe on phones): Rename,
// Pin, Move to folder, Archive, Share link or Copy link, Stop sharing,
// Delete (with Undo).

import HearthCore
import HearthKit
import SwiftUI

struct ChatList: View {
    let model: CopilotModel
    let core: any HearthProtocol
    let open: (Int64) -> Void
    @State private var words = ""
    @State private var found: [CopilotFound]?
    @State private var archive = false
    @State private var naming: Naming?
    /// The name being typed for `naming`.
    @State private var name = ""
    @State private var project: CopilotFolder?
    @State private var expanded: Set<Int64> = []

    /// What a name is being asked for.
    private enum Naming: Identifiable {
        case chat(CopilotChat)
        case newFolder
        case folder(CopilotFolder)

        var id: String {
            switch self {
            case .chat(let c): "chat\(c.id)"
            case .newFolder: "new"
            case .folder(let f): "folder\(f.id)"
            }
        }
    }

    /// Deletes a chat. In the Archive and among the chats found, the rows
    /// are the answer of one search, not the model's lists: the chat is
    /// taken out of them here (it stayed listed after Delete, Archive and
    /// Unarchive until the list was opened again).
    private func delete(_ c: CopilotChat) {
        model.delete(c.id)
        found?.removeAll { $0.chat.id == c.id }
    }

    /// Archives a chat, or takes it out of the Archive; see `delete`.
    private func setArchived(_ c: CopilotChat) async {
        await model.archive(c.id, !archive)
        found?.removeAll { $0.chat.id == c.id }
    }

    var body: some View {
        List {
            if model.historyOffline {
                CopilotOffline(identifier: "copilot.retry.history") {
                    Task { await model.refresh() }
                }
            }
            if let found {
                Section(archive ? "Archive" : "Found") {
                    if found.isEmpty { Text(archive ? "Nothing archived" : "No chats match").foregroundStyle(.secondary) }
                    ForEach(found, id: \.chat.id) { f in
                        row(f.chat, snippet: f.snippet)
                    }
                }
            } else {
                if !model.pinned.isEmpty {
                    Section("Pinned") { ForEach(model.pinned, id: \.id) { row($0) } }
                }
                Section {
                    ForEach(model.folders, id: \.id) { f in folderRow(f) }
                } header: {
                    HStack {
                        Text("Folders")
                        Spacer()
                        Button { naming = .newFolder } label: {
                            Label { Text("New folder") } icon: { Image("ic_folder_plus") }
                        }
                        .labelStyle(.iconOnly)
                        .accessibilityIdentifier("copilot.folder.new")
                    }
                }
                Section("Chats") {
                    ForEach(model.loose, id: \.id) { row($0) }
                }
                Section {
                    Button { archive = true } label: { Label { Text("Archive") } icon: { Image("ic_archive") } }
                        .accessibilityIdentifier("copilot.archive")
                }
            }
        }
        .overlay { if model.chats.isEmpty, found == nil, model.folders.isEmpty { Text("No chats").foregroundStyle(.secondary) } }
        // Over the list, as the web's history has it.
        #if os(iOS)
        .searchable(text: $words, placement: .navigationBarDrawer(displayMode: .always), prompt: "Search chats")
        #else
        .searchable(text: $words, prompt: "Search chats")
        #endif
        .task(id: "\(words)|\(archive)") {
            let w = words.trimmingCharacters(in: .whitespaces)
            guard !w.isEmpty || archive else {
                found = nil
                return
            }
            // A pause while typing: one search for the words as they stand.
            try? await Task.sleep(for: .milliseconds(250))
            guard !Task.isCancelled else { return }
            let r = await model.search(w, archived: archive)
            if !Task.isCancelled { found = r }
        }
        .navigationTitle(archive ? "Archive" : "Chats")
        #if os(macOS)
        // Keep the way back in the sidebar. New chat stays in the chat bar.
        .safeAreaInset(edge: .top, spacing: 0) {
            if archive {
                Button("Chats") { archive = false }
                    .accessibilityIdentifier("copilot.archive.back")
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(8)
                    .background(.bar)
            }
        }
        #else
        .toolbar {
            if archive {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Chats") { archive = false }.accessibilityIdentifier("copilot.archive.back")
                }
            }
            ToolbarItem(placement: .primaryAction) {
                Button { model.newChat(); open(0) } label: { Label { Text("New chat") } icon: { Image("ic_compose") } }
                    .accessibilityIdentifier("copilot.new")
            }
        }
        #endif
        .accessibilityIdentifier("copilot.chats")
        .alert(title, isPresented: Binding(get: { naming != nil }, set: { if !$0 { naming = nil } })) {
            TextField("Name", text: $name).accessibilityIdentifier("copilot.name")
            Button("Save") { saveName() }.accessibilityIdentifier("copilot.name.save")
            Button("Cancel", role: .cancel) {}
        }
        .onChange(of: naming?.id) { name = initialName }
        .sheet(item: $project) { f in
            ProjectEditor(model: model, core: core, folder: f)
        }
        .onAppear { model.reload() }
    }

    /// Saves the name typed for what asked for it.
    private func saveName() {
        let (n, typed) = (naming, name)
        naming = nil
        Task {
            switch n {
            case .chat(let c): await model.rename(c.id, to: typed)
            case .newFolder: await model.addFolder(typed)
            case .folder(let f): await model.renameFolder(f.id, to: typed)
            case nil: break
            }
        }
    }

    private var title: String {
        switch naming {
        case .chat: "Rename chat"
        case .newFolder: "New folder"
        case .folder: "Rename folder"
        case nil: ""
        }
    }

    private var initialName: String {
        switch naming {
        case .chat(let c): c.title
        case .folder(let f): f.name
        default: ""
        }
    }

    private func folderRow(_ f: CopilotFolder) -> some View {
        DisclosureGroup(isExpanded: Binding(get: { expanded.contains(f.id) }, set: { on in
            if on { expanded.insert(f.id) } else { expanded.remove(f.id) }
        })) {
            let chats = model.chats(in: f.id)
            if chats.isEmpty { Text("Empty").foregroundStyle(.secondary) }
            ForEach(chats, id: \.id) { row($0) }
        } label: {
            // The folder's name for tools is on its label: set on the whole
            // group it named the chats inside it too, which then could not
            // be found by their own.
            Label { Text(f.name).lineLimit(1) } icon: { Image(f.instructions.isEmpty && f.files.isEmpty ? "ic_folder" : "ic_copilot") }
                .contextMenu { folderMenu(f) }
                .accessibilityIdentifier("copilot.folder.\(f.name)")
        }
    }

    @ViewBuilder private func folderMenu(_ f: CopilotFolder) -> some View {
        Button { model.newChat(in: f.id); open(0) } label: { Label { Text("New chat") } icon: { Image("ic_compose") } }
        Button { project = f } label: { Label { Text("Project") } icon: { Image("ic_settings") } }
            .accessibilityIdentifier("copilot.folder.project")
        Button { naming = .folder(f) } label: { Label { Text("Rename") } icon: { Image("ic_edit") } }
        Button(role: .destructive) { Task { await model.removeFolder(f.id) } } label: {
            Label { Text("Delete folder") } icon: { Image("ic_delete") }
        }
    }

    private func row(_ c: CopilotChat, snippet: String = "") -> some View {
        Button { open(c.id) } label: {
            VStack(alignment: .leading, spacing: 2) {
                HStack {
                    if c.pinned { Image("ic_pin").resizable().frame(width: 16, height: 16) }
                    if !c.share.isEmpty { Image("ic_link").resizable().frame(width: 16, height: 16) }
                    Text(c.title.isEmpty ? "New chat" : c.title).lineLimit(1)
                }
                if !snippet.isEmpty { Snippet(text: snippet) }
            }
        }
        .buttonStyle(.plain)
        .swipeActions {
            Button(role: .destructive) { delete(c) } label: { Label { Text("Delete") } icon: { Image("ic_delete") } }
            Button { Task { await setArchived(c) } } label: {
                Label { Text(archive ? "Unarchive" : "Archive") } icon: { Image(archive ? "ic_unarchive" : "ic_archive") }
            }
        }
        .contextMenu { chatMenu(c) }
        .accessibilityIdentifier("copilot.chat.\(c.title)")
    }

    @ViewBuilder private func chatMenu(_ c: CopilotChat) -> some View {
        Button { naming = .chat(c) } label: { Label { Text("Rename") } icon: { Image("ic_edit") } }
            .accessibilityIdentifier("copilot.chat.rename")
        if !archive {
            Button { Task { await model.pin(c.id, !c.pinned) } } label: {
                Label { Text(c.pinned ? "Unpin" : "Pin") } icon: { Image(c.pinned ? "ic_pin_off" : "ic_pin") }
            }
            .accessibilityIdentifier("copilot.chat.pin")
            Menu {
                Button("No folder") { Task { await model.move(c.id, to: 0) } }
                ForEach(model.folders, id: \.id) { f in
                    Button(f.name) { Task { await model.move(c.id, to: f.id) } }
                }
            } label: { Label { Text("Move to folder") } icon: { Image("ic_folder_move") } }
                .accessibilityIdentifier("copilot.chat.move")
        }
        Button { Task { await setArchived(c) } } label: {
            Label { Text(archive ? "Unarchive" : "Archive") } icon: { Image(archive ? "ic_unarchive" : "ic_archive") }
        }
        .accessibilityIdentifier("copilot.chat.archive")
        Divider()
        Button {
            Task {
                if let l = model.link(of: c) {
                    Clipboard.copy(l)
                } else if let l = await model.share(c.id) {
                    Clipboard.copy(l)
                }
            }
        } label: {
            Label { Text(c.share.isEmpty ? "Share link" : "Copy link") } icon: { Image(c.share.isEmpty ? "ic_share" : "ic_link") }
        }
        .accessibilityIdentifier("copilot.chat.share")
        if !c.share.isEmpty {
            Button { Task { await model.stopSharing(c.id) } } label: {
                Label { Text("Stop sharing") } icon: { Image("ic_close") }
            }
        }
        Divider()
        Button(role: .destructive) { delete(c) } label: { Label { Text("Delete") } icon: { Image("ic_delete") } }
            .accessibilityIdentifier("copilot.chat.delete")
    }
}

/// A search's snippet, the match in bold.
private struct Snippet: View {
    let text: String

    private var marked: AttributedString {
        var out = AttributedString()
        for r in CopilotSnippet.runs(text) {
            var part = AttributedString(r.text)
            if r.marked { part.inlinePresentationIntent = .stronglyEmphasized }
            out += part
        }
        return out
    }

    var body: some View {
        Text(marked)
            .font(.footnote)
        .foregroundStyle(.secondary)
        .lineLimit(2)
    }
}

/// A folder as a project: instructions every chat in it is given, and
/// files the Copilot reads when a question needs them.
private struct ProjectEditor: View {
    let model: CopilotModel
    let core: any HearthProtocol
    let folder: CopilotFolder
    @State private var instructions = ""
    @State private var files: [CopilotProjectFile] = []
    @State private var picking = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Section("Instructions") {
                    TextField("Instructions", text: $instructions, axis: .vertical)
                        .lineLimit(4...12)
                        .accessibilityIdentifier("copilot.project.instructions")
                }
                Section("Files") {
                    ForEach(files, id: \.id) { f in
                        Label { Text(f.name).lineLimit(1) } icon: { Image("ic_file") }
                            .swipeActions {
                                Button(role: .destructive) { files.removeAll { $0.id == f.id } } label: {
                                    Label { Text("Remove") } icon: { Image("ic_delete") }
                                }
                            }
                    }
                    Button { picking = true } label: { Label { Text("Add files") } icon: { Image("ic_add") } }
                        .disabled(files.count >= 50)
                        .accessibilityIdentifier("copilot.project.add")
                }
            }
            .navigationTitle(folder.name)
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") {
                        Task {
                            if await model.setProject(folder.id, instructions: instructions, files: files.map(\.id)) { dismiss() }
                        }
                    }
                    .accessibilityIdentifier("copilot.project.save")
                }
            }
            .sheet(isPresented: $picking) {
                FilesPicker(core: core) { f in
                    picking = false
                    if !files.contains(where: { $0.id == f.id }) {
                        files.append(CopilotProjectFile(id: f.id, name: f.name, path: f.path))
                    }
                }
            }
        }
        .onAppear {
            instructions = folder.instructions
            files = folder.files
        }
        #if os(macOS)
        .frame(minWidth: 480, minHeight: 480)
        #endif
    }
}

/// A folder is shown by its id (the project's sheet).
extension CopilotFolder: @retroactive Identifiable {}
