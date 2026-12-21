// A table inside a note, edited in place as Apple Notes edits one: a grid
// of cells with hairlines, each a text field; under it, Add Row, Add
// Column and a menu to remove the row, the column or the table. Each
// change goes to the page at once (the editor's tableChanged).

import HearthCore
import HearthKit
import SwiftUI

/// The table's measures: one place, so the text view's layout and the
/// view agree on its height.
enum NoteTableMetrics {
    /// A row's height at the person's text size.
    static var row: CGFloat {
        let f = PlatformFont.preferredFont(forTextStyle: .body)
        #if os(iOS)
        let line = f.lineHeight
        #else
        let line = f.ascender - f.descender + f.leading
        #endif
        return ceil(line + 22)
    }
    /// The controls' row under an editable table.
    static let controls: CGFloat = 40
    /// A column's narrowest width (wider tables scroll sideways).
    static let minColumn: CGFloat = 96

    static func height(rows: Int, editable: Bool) -> CGFloat {
        CGFloat(max(rows, 1)) * row + 1 + (editable ? controls : 0)
    }
}

struct NoteTableBlock: View {
    let attachment: NoteBlockAttachment
    let editable: Bool
    let changed: (NoteLine, _ resized: Bool) -> Void
    let removed: () -> Void
    /// A cell took or gave up the caret (the note's Done shows meanwhile).
    let editingChanged: (Bool) -> Void
    @State private var line: NoteLine
    /// The cell last focused (where Add Row and Add Column add, and what
    /// Delete Row and Delete Column remove).
    @State private var focus: Cell?
    @FocusState private var focused: Cell?
    @Environment(\.colours) private var colours

    struct Cell: Hashable {
        let row: Int
        let column: Int
    }

    init(attachment: NoteBlockAttachment, editable: Bool, changed: @escaping (NoteLine, Bool) -> Void,
         removed: @escaping () -> Void, editingChanged: @escaping (Bool) -> Void) {
        self.attachment = attachment
        self.editable = editable
        self.changed = changed
        self.removed = removed
        self.editingChanged = editingChanged
        _line = State(initialValue: attachment.line)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            GeometryReader { geo in
                let columns = max(1, line.table.first?.count ?? 1)
                let width = max(NoteTableMetrics.minColumn, geo.size.width / CGFloat(columns))
                ScrollView(.horizontal, showsIndicators: false) {
                    grid(columnWidth: width)
                }
                .scrollDisabled(width * CGFloat(columns) <= geo.size.width + 0.5)
            }
            .frame(height: CGFloat(max(line.table.count, 1)) * NoteTableMetrics.row + 1)
            if editable { controls }
        }
        .onChange(of: focused) {
            if let f = focused { focus = f }
            editingChanged(focused != nil)
        }
        // A table just put in: its first cell takes the caret.
        .onAppear {
            guard attachment.focusOnShow, editable else { return }
            attachment.focusOnShow = false
            DispatchQueue.main.async { focused = Cell(row: 0, column: 0) }
        }
        #if os(iOS)
        .accessibilityIdentifier("note.block.table")
        #endif
    }

    private func grid(columnWidth: CGFloat) -> some View {
        VStack(spacing: 0) {
            ForEach(line.table.indices, id: \.self) { r in
                HStack(spacing: 0) {
                    ForEach(line.table[r].indices, id: \.self) { c in
                        cell(r, c)
                            .frame(width: columnWidth, height: NoteTableMetrics.row)
                            .overlay(alignment: .trailing) {
                                if c < line.table[r].count - 1 { Rectangle().fill(Color(colours.edge)).frame(width: 1) }
                            }
                    }
                }
                .overlay(alignment: .bottom) {
                    if r < line.table.count - 1 { Rectangle().fill(Color(colours.edge)).frame(height: 1) }
                }
            }
        }
        .overlay(RoundedRectangle(cornerRadius: 10, style: .continuous).stroke(Color(colours.edge), lineWidth: 1))
        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
    }

    private func cell(_ r: Int, _ c: Int) -> some View {
        let header = line.table[r][c].header
        let align = line.table[r][c].align
        let binding = Binding<String>(
            get: { line.table.indices.contains(r) && line.table[r].indices.contains(c) ? line.table[r][c].runs.map(\.text).joined() : "" },
            set: { text in
                line = NoteLines.table(line, row: r, column: c, text: text)
                changed(line, false)
            })
        return TextField("", text: binding, axis: .vertical)
            .font(header ? .body.weight(.semibold) : .body)
            // The column's alignment, as the page's file and the web draw it.
            .multilineTextAlignment(align == "center" ? .center : align == "right" ? .trailing : .leading)
            .lineLimit(1...3)
            .textFieldStyle(.plain)
            .disabled(!editable)
            .padding(.horizontal, 10)
            .focused($focused, equals: Cell(row: r, column: c))
            #if os(macOS)
            .accessibilityLabel("Row \(r + 1), column \(c + 1)")
            #endif
            .accessibilityIdentifier("note.table.\(r).\(c)")
    }

    private var controls: some View {
        HStack(spacing: 4) {
            Button { update(NoteLines.addingRow(line, after: focus?.row)) } label: {
                HearthIcon(name: "ic_note_table_row", size: 20).frame(width: 40, height: 36)
            }
            .accessibilityLabel("Add Row")
            .accessibilityIdentifier("note.table.addRow")
            Button { update(NoteLines.addingColumn(line, after: focus?.column)) } label: {
                HearthIcon(name: "ic_note_table_column", size: 20).frame(width: 40, height: 36)
            }
            .accessibilityLabel("Add Column")
            .accessibilityIdentifier("note.table.addColumn")
            Spacer(minLength: 0)
            Menu {
                Button(role: .destructive) { remove(row: true) } label: {
                    Label { Text("Delete Row") } icon: { Image("ic_note_table_delete_row") }
                }
                Button(role: .destructive) { remove(row: false) } label: {
                    Label { Text("Delete Column") } icon: { Image("ic_note_table_delete_column") }
                }
                Button(role: .destructive, action: removed) {
                    Label { Text("Delete Table") } icon: { Image("ic_delete") }
                }
            } label: {
                HearthIcon(name: "ic_note_more", size: 20).frame(width: 40, height: 36)
            }
            .accessibilityLabel("Table")
            .accessibilityIdentifier("note.table.menu")
        }
        .buttonStyle(.plain)
        .foregroundStyle(Color(colours.muted))
        .frame(height: NoteTableMetrics.controls)
    }

    private func update(_ new: NoteLine) {
        let resized = new.table.count != line.table.count
        line = new
        changed(new, resized)
    }

    /// The focused row or column goes; the last one takes the table with it.
    private func remove(row: Bool) {
        let at = row ? (focus?.row ?? line.table.count - 1) : (focus?.column ?? (line.table.first?.count ?? 1) - 1)
        guard let new = row ? NoteLines.removingRow(line, at) : NoteLines.removingColumn(line, at) else {
            removed()
            return
        }
        focus = nil
        update(new)
    }
}
