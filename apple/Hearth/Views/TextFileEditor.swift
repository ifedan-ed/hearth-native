// The app's plain-text editor: a .txt file's words in the system's text
// view, Done saving them back as an edit of the file (TextFileModel; the
// web's text editor saves the same way). Files' New text file opens a new
// file here; a .txt opened from a list opens here too. A Markdown file is
// shown formatted, as the Copilot's answers are, with Edit for its source
// (as on the web); a file one may not change is only shown.

import HearthCore
import HearthKit
import SwiftUI

struct TextFileEditor: View {
    @Bindable var model: TextFileModel
    let done: () -> Void
    @FocusState private var typing: Bool
    @Environment(\.openURL) private var openURL

    var body: some View {
        NavigationStack {
            Group {
                if model.loaded, !model.editing {
                    #if os(macOS)
                    // A sheet on the Mac shows no toolbar buttons but Done.
                    VStack(spacing: 0) {
                        HStack {
                            Spacer()
                            shareButton
                            editButton
                        }
                        .padding(.horizontal, 12)
                        .padding(.vertical, 8)
                        shown
                    }
                    #else
                    shown
                    #endif
                } else if model.loaded {
                    TextEditor(text: $model.text)
                        .font(.body.monospaced())
                        .focused($typing)
                        .padding(.horizontal, 12)
                        // After Edit the keyboard comes up at once.
                        .onAppear { if model.entry.isMarkdown { typing = true } }
                        .accessibilityIdentifier("text.editor")
                } else if let error = model.error {
                    ContentUnavailableView { Text(error) }
                } else {
                    ProgressView()
                }
            }
            .navigationTitle(model.entry.name)
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { Task { if await model.finish() { done() } } }
                        .accessibilityIdentifier("text.done")
                }
                #if os(iOS)
                if model.loaded, !model.editing {
                    if model.local != nil { ToolbarItem(placement: .primaryAction) { shareButton } }
                    if model.mayEdit { ToolbarItem(placement: .primaryAction) { editButton } }
                }
                #endif
            }
            .alert("Not saved", isPresented: Binding(get: { model.loaded && model.error != nil }, set: { if !$0 { model.clearError() } })) {
                Button("OK") { model.clearError() }
            } message: {
                Text(model.error ?? "")
            }
            .task {
                await model.load()
                // A new file starts with the keyboard up.
                if model.editing, model.text.isEmpty { typing = true }
            }
        }
        .interactiveDismissDisabled(model.changed)
        #if os(macOS)
        .frame(minWidth: 520, minHeight: 420)
        #endif
    }

    /// The file to another app, once it is on the device.
    @ViewBuilder private var shareButton: some View {
        if let local = model.local {
            ShareLink(item: local).accessibilityIdentifier("text.share")
        }
    }

    /// Opens the source, where the file may be changed.
    @ViewBuilder private var editButton: some View {
        if model.mayEdit {
            Button("Edit", systemImage: "pencil") { model.edit() }
                .accessibilityIdentifier("text.edit")
        }
    }

    /// The words to read: Markdown formatted, its web links opening in the
    /// browser; plain text as it is.
    private var shown: some View {
        ScrollView {
            Group {
                if model.entry.isMarkdown {
                    MdBlocksView(blocks: copilotMarkdown(text: model.text), actions: MdActions(cite: { _ in }, link: { link in
                        guard let url = URL(string: link), ["http", "https"].contains(url.scheme?.lowercased() ?? "") else { return }
                        openURL(url)
                    }), selectable: true)
                } else {
                    Text(model.text).font(.body.monospaced()).textSelection(.enabled)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(16)
        }
        .accessibilityIdentifier("text.shown")
    }
}
