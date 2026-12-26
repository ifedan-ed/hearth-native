// A note's tags under its title, as Hearth's web shows them: each opens
// its pages, its cross takes it off the note, Add tag puts one on. The bar
// lies in the text view (NoteEditorController.show(tagBar:)), so it moves
// with the note. A note one may only read shows its tags alone, and
// nothing without any.

import HearthCore
import HearthKit
import SwiftUI

struct NoteTagBar: View {
    let controller: NoteEditorController
    let notes: NotesModel
    /// Shows a tag's pages.
    let open: (String) -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        let note = controller.session
        WrappingRow(spacing: 8) {
            ForEach(note.tags, id: \.self) { tag in chip(tag, editable: note.canEdit) }
            if note.canEdit { add }
        }
        // Its own height whatever it is given: the editor makes room for it.
        .fixedSize(horizontal: false, vertical: true)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { controller.makeRoom(forTags: $0) }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        // The bar takes the whole width: a touch beside the tags is one in
        // the note, and puts the caret there.
        .background {
            Color.clear.contentShape(Rectangle())
                .onTapGesture { controller.focusBelowTitle() }
                .accessibilityHidden(true)
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("note.tags")
    }

    private func chip(_ tag: String, editable: Bool) -> some View {
        HStack(spacing: 0) {
            Button { open(tag) } label: {
                Text("#\(tag)")
                    .foregroundStyle(Color(colours.accent))
                    .padding(.leading, 12)
                    .padding(.trailing, editable ? 2 : 12)
                    .frame(minHeight: 32)
                    .contentShape(Rectangle())
            }
            .accessibilityIdentifier("note.tag.\(tag)")
            if editable {
                Button { takeOff(tag) } label: {
                    HearthIcon(name: "ic_close", size: 14)
                        .foregroundStyle(Color(colours.muted))
                        .frame(width: 32, height: 32)
                        .contentShape(Rectangle())
                }
                .accessibilityLabel("Remove \(tag)")
                .accessibilityIdentifier("note.tag.remove.\(tag)")
            }
        }
        .buttonStyle(.plain)
        .font(.subheadline)
        .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 16))
    }

    private var add: some View {
        Button { controller.addingTag = true } label: {
            HStack(spacing: 4) {
                HearthIcon(name: "ic_add", size: 14)
                Text("Add tag")
            }
            .foregroundStyle(Color(colours.muted))
            .padding(.horizontal, 8)
            .frame(minHeight: 32)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .font(.subheadline)
        .accessibilityIdentifier("note.tag.add")
    }

    private func takeOff(_ tag: String) {
        do {
            try controller.takeOff(tag: tag)
        } catch {
            notes.failed(CoreErrors.message(error))
            return
        }
        Task { await notes.sendTags(of: controller.session) }
    }
}

/// Views side by side, going on in a new row where the width ends.
struct WrappingRow: Layout {
    let spacing: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let places = arranged(subviews, width: proposal.width ?? .infinity)
        return CGSize(width: places.map(\.maxX).max() ?? 0, height: places.map(\.maxY).max() ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for (view, place) in zip(subviews, arranged(subviews, width: bounds.width)) {
            view.place(at: CGPoint(x: bounds.minX + place.minX, y: bounds.minY + place.minY), proposal: ProposedViewSize(place.size))
        }
    }

    /// Where each view goes; one wider than the row takes the row's width.
    private func arranged(_ subviews: Subviews, width: CGFloat) -> [CGRect] {
        var out: [CGRect] = []
        var x: CGFloat = 0, y: CGFloat = 0, row: CGFloat = 0
        for view in subviews {
            var size = view.sizeThatFits(.unspecified)
            if size.width > width { size = view.sizeThatFits(ProposedViewSize(width: width, height: nil)) }
            if x > 0, x + size.width > width {
                x = 0
                y += row + spacing
                row = 0
            }
            out.append(CGRect(origin: CGPoint(x: x, y: y), size: size))
            x += size.width + spacing
            row = max(row, size.height)
        }
        return out
    }
}

/// A tag for the open note: typed, or one of those known.
struct AddTagSheet: View {
    let notes: NotesModel
    let note: NoteSession
    @State private var typed = ""
    @FocusState private var typing: Bool
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colours) private var colours

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Tag", text: $typed)
                        .focused($typing)
                        .autocorrectionDisabled()
                        #if os(iOS)
                        .textInputAutocapitalization(.never)
                        #endif
                        .onSubmit { add(typed) }
                        .accessibilityIdentifier("note.tag.field")
                }
                let offered = note.tagsOffered(for: typed)
                if !offered.isEmpty {
                    Section {
                        ForEach(offered, id: \.self) { tag in
                            Button { add(tag) } label: {
                                Text("#\(tag)")
                                    .foregroundStyle(Color(colours.text))
                                    .frame(maxWidth: .infinity, alignment: .leading)
                                    .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                            .accessibilityIdentifier("note.tag.offer.\(tag)")
                        }
                    }
                }
            }
            .formStyle(.grouped)
            .navigationTitle("Add Tag")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #else
            .frame(minWidth: 360, minHeight: 320)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(role: .cancel) { dismiss() } label: { Text("Cancel") }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Add") { add(typed) }
                        .disabled(blank(typed))
                        .accessibilityIdentifier("note.tag.save")
                }
            }
            .onAppear { typing = true }
        }
        .presentationDetents([.medium, .large])
    }

    private func blank(_ tag: String) -> Bool { tag.trimmingCharacters(in: .whitespaces).isEmpty }

    private func add(_ tag: String) {
        guard !blank(tag) else { return }
        Task { await notes.add(tag: tag, to: note) }
        dismiss()
    }
}
