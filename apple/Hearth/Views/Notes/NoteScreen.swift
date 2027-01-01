// A note open: a full white page as Apple Notes shows one. At the top,
// back, share and More in one capsule, and the round accent Done while
// typing; above the keyboard (at the foot when it is down) the floating
// bar: Aa (the format sheet), checklist, table, attach, drawing. On the
// Mac the bar's tools sit in the window's toolbar.

import HearthCore
import HearthKit
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

struct NoteScreen: View {
    let id: String
    let notes: NotesModel
    /// A new note: the keyboard comes up in it at once.
    var fresh = false
    /// Shows a tag's pages.
    let openTag: (String) -> Void
    /// Leaves the note (after Delete).
    let close: () -> Void
    @State private var controller: NoteEditorController?
    /// The note was opened before: come back to (from a tag's pages opened
    /// in it), a new one does not take the keyboard again.
    @State private var opened = false
    /// This screen, among those that show the note as the app's frame
    /// changes (FrameTurn).
    @State private var screen = UUID()
    @State private var failed: String?
    @State private var moveShown = false
    @State private var attach: NoteAttachKind?
    @State private var photos: [PhotosPickerItem] = []
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        // A ZStack, not a Group: with no note yet a Group holds nothing,
        // and nothing never appears (onAppear opens the note).
        ZStack {
            Color(colours.page).ignoresSafeArea()
            if let controller {
                NoteTextHost(controller: controller)
                    .ignoresSafeArea(.container, edges: .bottom)
                    .onChange(of: typeSize) { controller.textSizeChanged() }
                    .modifier(NoteAttachments(kind: $attach, photos: $photos, controller: controller, notes: notes))
                    #if os(iOS)
                    .fullScreenCover(item: drawing(controller)) { item in
                        InkEditorView(src: item.src, session: controller.session) { controller.inkSaved(item.src) }
                            .environment(\.colours, colours)
                    }
                    #else
                    .sheet(item: drawing(controller)) { item in
                        InkEditorView(src: item.src, session: controller.session) { controller.inkSaved(item.src) }
                            .environment(\.colours, colours)
                            .frame(minWidth: 720, minHeight: 520)
                    }
                    #endif
                    .sheet(isPresented: addingTag(controller)) {
                        AddTagSheet(notes: notes, note: controller.session)
                            .environment(\.colours, colours)
                    }
                    .toolbar { bar(controller) }
                    #if os(iOS)
                    .safeAreaInset(edge: .bottom) { FormatBar(controller: controller, attach: $attach) }
                    #endif
            } else if let failed {
                ContentUnavailableView {
                    Label { Text(failed) } icon: { HearthIcon(name: "ic_app_notes", size: 48) }
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(Color(colours.page))
        #if os(iOS)
        .navigationBarTitleDisplayMode(.inline)
        .toolbarVisibility(.hidden, for: .tabBar)
        #endif
        // A container: its own name, its children keeping theirs (the
        // text view is "note.text"), not the name handed down to each.
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("note.screen")
        .sheet(isPresented: $moveShown) {
            MoveNoteSheet(notes: notes) { section in
                Task { await notes.move(controller?.session.id ?? id, to: section) }
            }
            .environment(\.colours, colours)
        }
        .onAppear(perform: open)
        // The page is left only when the screen goes for good: a drawing,
        // a picker or a sheet over it also makes it disappear for a while.
        .onDisappear {
            guard let controller, !presenting(controller) else { return }
            // The other frame goes on with it.
            if FrameTurn.shared.leaves(id, screen: screen), controller.close() { notes.reload() }
            // Another screen lies over it (a tag's pages): coming back
            // opens the note anew.
            self.controller = nil
        }
    }

    private func open() {
        guard controller == nil else { return }
        if let (held, typing) = FrameTurn.shared.take(id, screen: screen) {
            held.show(tagBar: NoteTagBar(controller: held, notes: notes, open: openTag))
            controller = held
            opened = true
            // Once its text view is in the new window.
            if typing { DispatchQueue.main.async { held.focusAgain() } }
            return
        }
        do {
            let session = try notes.open(id)
            let c = NoteEditorController(session: session, colours: colours)
            c.show(tagBar: NoteTagBar(controller: c, notes: notes, open: openTag))
            c.onProblem = { [notes] in notes.failed($0) }
            controller = c
            FrameTurn.shared.shows(c, id: id, screen: screen) { [notes] in notes.reload() }
            defer { opened = true }
            if fresh && !opened {
                DispatchQueue.main.async { c.focusTitle() }
            }
            if id == LaunchSettings.testOpenNote, LaunchSettings.testTypes > 0 { typeForBudget(c, LaunchSettings.testTypes) }
        } catch {
            failed = CoreErrors.message(error)
        }
    }

    /// Test builds: letters typed one at a time at the note's end, as keys
    /// would type them (the typing budget, measured with no UI test).
    private func typeForBudget(_ c: NoteEditorController, _ n: Int) {
        Task {
            try? await Task.sleep(for: .seconds(1))
            c.focusEnd()
            for i in 0..<n {
                let key = i % 6 == 5 ? " " : "a"
                #if os(iOS)
                // UIKit's keyboard asks the delegate before it inserts a
                // key; insertText called from code skips that question,
                // so the keystroke would never begin. Asked here as the
                // keyboard asks it, then inserted: the same handling.
                let tv = c.textView
                if tv.delegate?.textView?(tv, shouldChangeTextIn: tv.selectedRange, replacementText: key) ?? true {
                    tv.insertText(key)
                }
                #else
                // AppKit's insertText asks the delegate itself.
                c.textView.insertText(key, replacementRange: NSRange(location: NSNotFound, length: 0))
                #endif
                try? await Task.sleep(for: .milliseconds(40))
            }
        }
    }

    /// Deletes the open note (to Hearth's trash) and leaves it, at once
    /// (no question: see NotesList's swipe).
    private func delete() {
        let page = controller?.session.id ?? id
        _ = FrameTurn.shared.leaves(id, screen: screen)
        _ = controller?.close()
        controller = nil
        Task { await notes.delete(page) }
        close()
    }

    /// Something is shown over the note (it comes back after).
    private func presenting(_ c: NoteEditorController) -> Bool {
        c.drawing != nil || c.addingTag || attach != nil || moveShown
    }

    /// Add tag's sheet is asked for (by the bar under the title).
    private func addingTag(_ c: NoteEditorController) -> Binding<Bool> {
        Binding(get: { c.addingTag }, set: { c.addingTag = $0 })
    }

    /// The drawing open in the drawing editor.
    private func drawing(_ c: NoteEditorController) -> Binding<DrawingItem?> {
        Binding(get: { c.drawing.map(DrawingItem.init) }, set: { c.drawing = $0?.src })
    }

    @ToolbarContentBuilder private func bar(_ c: NoteEditorController) -> some ToolbarContent {
        #if os(iOS)
        // Undo and Redo while the page is edited (or has a step to take),
        // each dimmed with nothing to take.
        if c.session.canEdit && (c.editing || c.cellEditing || c.session.canUndo || c.session.canRedo) {
            ToolbarItemGroup(placement: .topBarTrailing) {
                Button { c.undo() } label: { Image("ic_undo") }
                    .disabled(!c.session.canUndo)
                    .accessibilityLabel("Undo")
                    .accessibilityIdentifier("note.undo")
                Button { c.redo() } label: { Image("ic_redo") }
                    .disabled(!c.session.canRedo)
                    .accessibilityLabel("Redo")
                    .accessibilityIdentifier("note.redo")
            }
            ToolbarSpacer(.fixed, placement: .topBarTrailing)
        }
        ToolbarItemGroup(placement: .topBarTrailing) {
            ShareLink(item: c.plainText) { Image("ic_share") }
                .accessibilityLabel("Share")
                .accessibilityIdentifier("note.share")
            more(c)
        }
        if c.editing || c.cellEditing {
            ToolbarSpacer(.fixed, placement: .topBarTrailing)
            ToolbarItem(placement: .topBarTrailing) {
                Button(role: .confirm) { c.done() } label: { Image("ic_check") }
                    .accessibilityLabel("Done")
                    .accessibilityIdentifier("note.done")
            }
        }
        #else
        ToolbarItemGroup(placement: .primaryAction) {
            Button { c.undo() } label: { Image("ic_undo") }
                .disabled(!c.session.canUndo)
                .accessibilityLabel("Undo")
                .accessibilityIdentifier("note.undo")
            Button { c.redo() } label: { Image("ic_redo") }
                .disabled(!c.session.canRedo)
                .accessibilityLabel("Redo")
                .accessibilityIdentifier("note.redo")
            MacFormatTools(controller: c, attach: $attach)
            ShareLink(item: c.plainText) { Image("ic_share") }
                .accessibilityLabel("Share")
                .accessibilityIdentifier("note.share")
            more(c)
        }
        #endif
    }

    private func more(_ c: NoteEditorController) -> some View {
        let pinned = notes.isPinned(c.session.id)
        return Menu {
            Button { notes.pin(c.session.id, !pinned) } label: {
                Label { Text(pinned ? "Unpin" : "Pin") } icon: { Image(pinned ? "ic_note_unpin" : "ic_note_pin") }
            }
            .accessibilityIdentifier("note.pin")
            Button { moveShown = true } label: {
                Label { Text("Move to Folder") } icon: { Image("ic_note_move") }
            }
            Button { c.find() } label: {
                Label { Text("Find in Note") } icon: { Image("ic_search") }
            }
            .accessibilityIdentifier("note.find")
            Divider()
            Button(role: .destructive) { delete() } label: {
                Label { Text("Delete") } icon: { Image("ic_delete") }
            }
            .accessibilityIdentifier("note.delete")
        } label: {
            Image("ic_note_more")
        }
        .accessibilityLabel("More")
        .accessibilityIdentifier("note.more")
    }
}

/// A drawing to open, as a sheet's item.
struct DrawingItem: Identifiable {
    let src: String
    var id: String { src }
}

/// The text view in SwiftUI.
#if os(iOS)
struct NoteTextHost: UIViewRepresentable {
    let controller: NoteEditorController

    func makeUIView(context: Context) -> NoteTextFrame { NoteTextFrame(controller.textView) }
    func updateUIView(_ view: NoteTextFrame, context: Context) {}
}

/// The note's text view in a frame of the screen's own. As the app's frame
/// changes, several screens may be made for the one note, some never shown:
/// the text is with the one that came into the window last, and goes back
/// to one still there as that leaves (else the note stayed blank).
final class NoteTextFrame: UIView {
    private let text: NoteTextView

    init(_ text: NoteTextView) {
        self.text = text
        super.init(frame: .zero)
        text.frames.add(self)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not from a storyboard") }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil {
            takeText()
        } else if text.superview === self {
            text.frames.allObjects.first { $0.window != nil }?.takeText()
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        if text.superview === self { text.frame = bounds }
    }

    private func takeText() {
        guard text.superview !== self else { return }
        let typing = text.isFirstResponder
        addSubview(text)
        text.frame = bounds
        setNeedsLayout()
        if typing { text.becomeFirstResponder() }
    }
}
#else
struct NoteTextHost: NSViewRepresentable {
    let controller: NoteEditorController

    func makeNSView(context: Context) -> NSScrollView { controller.scrollView }
    func updateNSView(_ view: NSScrollView, context: Context) {}

    /// Whatever the column offers: a scroll view has no size of its own.
    func sizeThatFits(_ proposal: ProposedViewSize, nsView: NSScrollView, context: Context) -> CGSize? {
        CGSize(width: proposal.width ?? 400, height: proposal.height ?? 400)
    }
}
#endif

/// Where a note's sections are chosen to move it to: the notebooks with
/// their sections.
struct MoveNoteSheet: View {
    let notes: NotesModel
    let chosen: (Int64) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                ForEach(notes.orderedBooks, id: \.id) { book in
                    if book.diary, book.sections.count == 1, let days = book.sections.first {
                        Section { place(days.id, book.name, icon: "ic_app_calendar", enabled: book.canEdit) }
                    } else {
                        Section(book.name) {
                            ForEach(book.sections, id: \.id) { s in
                                place(s.id, s.name, icon: "ic_app_files", enabled: book.canEdit)
                            }
                        }
                    }
                }
            }
            .navigationTitle("Move to Folder")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(role: .cancel) { dismiss() } label: { Text("Cancel") }
                }
            }
        }
    }

    /// A section a note can go to.
    private func place(_ section: Int64, _ name: String, icon: String, enabled: Bool) -> some View {
        Button {
            chosen(section)
            dismiss()
        } label: {
            Label { Text(name) } icon: { Image(icon) }
        }
        .disabled(!enabled)
        .accessibilityIdentifier("move.\(name)")
    }
}
