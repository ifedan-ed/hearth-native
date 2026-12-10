// The app's plain-text editor: a .txt file's words in the system's text
// view, Done saving them back as an edit of the file (TextFileModel; the
// web's text editor saves the same way). Files' New text file opens a new
// file here; a .txt opened from a list opens here too.

import HearthKit
import SwiftUI

struct TextFileEditor: View {
    @Bindable var model: TextFileModel
    let done: () -> Void
    @FocusState private var typing: Bool

    var body: some View {
        NavigationStack {
            Group {
                if model.loaded {
                    TextEditor(text: $model.text)
                        .font(.body.monospaced())
                        .focused($typing)
                        .padding(.horizontal, 12)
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
                    Button("Done") { if model.save() { done() } }
                        .accessibilityIdentifier("text.done")
                }
            }
            .alert("Not saved", isPresented: Binding(get: { model.loaded && model.error != nil }, set: { if !$0 { model.clearError() } })) {
                Button("OK") { model.clearError() }
            } message: {
                Text(model.error ?? "")
            }
            .task {
                await model.load()
                // A new file starts with the keyboard up.
                if model.text.isEmpty { typing = true }
            }
        }
        .interactiveDismissDisabled(model.changed)
        #if os(macOS)
        .frame(minWidth: 520, minHeight: 420)
        #endif
    }
}
