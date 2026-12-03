// The blocks of a note drawn inside its text: pictures, files, drawings,
// tables, rules and what is shown but not edited. Each is a paragraph of
// one attachment character; TextKit 2 asks the attachment for its size and
// for a view, which is SwiftUI hosted in the text view (so a table's cells
// are real text fields and a drawing is drawn as the web draws it).

import HearthCore
import HearthKit
import QuickLook
import SwiftUI
#if os(iOS)
import UIKit
typealias PlatformView = UIView
#else
import AppKit
typealias PlatformView = NSView
#endif

/// What the blocks need from the editor: their views, and a way to say
/// that one changed size or content.
@MainActor
protocol NoteBlockHost: AnyObject {
    /// The view of a block.
    func view(for attachment: NoteBlockAttachment) -> AnyView
    /// A block's height at a width (points).
    func height(for attachment: NoteBlockAttachment, width: CGFloat) -> CGFloat
    /// A block learnt its size (a picture loaded): lay it out again.
    func resized(_ attachment: NoteBlockAttachment)
}

/// A block's attachment. It keeps its line (a table's cells change it in
/// place) and what was learnt of its size.
final class NoteBlockAttachment: NSTextAttachment {
    /// The block's line as the page holds it now.
    var line: NoteLine
    /// A picture's or drawing's width over height, once known.
    var aspect: CGFloat?
    /// A drawing's natural width in units, once known (drawn no wider).
    var naturalWidth: CGFloat?
    weak var host: NoteBlockHost?

    init(line: NoteLine, host: NoteBlockHost?) {
        self.line = line
        self.host = host
        super.init(data: nil, ofType: nil)
        allowsTextAttachmentView = true
    }

    required init?(coder: NSCoder) {
        fatalError("not archived")
    }

    override func viewProvider(for parentView: PlatformView?, location: any NSTextLocation,
                               textContainer: NSTextContainer?) -> NSTextAttachmentViewProvider? {
        let p = NoteBlockViewProvider(textAttachment: self, parentView: parentView,
                                      textLayoutManager: textContainer?.textLayoutManager, location: location)
        p.tracksTextAttachmentViewBounds = false
        return p
    }

    override func attachmentBounds(for attributes: [NSAttributedString.Key: Any], location: any NSTextLocation,
                                   textContainer: NSTextContainer?, proposedLineFragment: CGRect,
                                   position: CGPoint) -> CGRect {
        let padding = textContainer?.lineFragmentPadding ?? 0
        let width = max(40, proposedLineFragment.width - padding * 2)
        // TextKit lays out on the main thread, where the host lives.
        nonisolated(unsafe) let attachment = self
        let height = MainActor.assumeIsolated { attachment.host?.height(for: attachment, width: width) } ?? 44
        return CGRect(x: 0, y: 0, width: width, height: height)
    }
}

/// Hosts a block's SwiftUI view in the text view.
final class NoteBlockViewProvider: NSTextAttachmentViewProvider {
    #if os(iOS)
    private var controller: UIHostingController<AnyView>?
    #endif

    override func loadView() {
        // Views are made on the main thread, where the host lives.
        nonisolated(unsafe) let provider = self
        MainActor.assumeIsolated {
            guard let attachment = provider.textAttachment as? NoteBlockAttachment, let host = attachment.host else { return }
            let root = host.view(for: attachment)
            #if os(iOS)
            let c = UIHostingController(rootView: root)
            c.view.backgroundColor = .clear
            c.sizingOptions = []
            provider.controller = c
            provider.view = c.view
            #else
            provider.view = NSHostingView(rootView: root)
            #endif
        }
    }
}

/// A Markdown chip in a line: its source as a small grey label.
final class NoteChipAttachment: NSTextAttachment {
    init(source: String, font: PlatformFont, colour: PlatformColor) {
        super.init(data: nil, ofType: nil)
        let label = source.count > 40 ? String(source.prefix(39)) + "…" : source
        let small = PlatformFont.systemFont(ofSize: font.pointSize * 0.82)
        let text = NSAttributedString(string: label, attributes: [.font: small, .foregroundColor: colour])
        let size = text.size()
        let box = CGSize(width: ceil(size.width) + 12, height: ceil(size.height) + 4)
        #if os(iOS)
        image = UIGraphicsImageRenderer(size: box).image { _ in
            colour.withAlphaComponent(0.14).setFill()
            UIBezierPath(roundedRect: CGRect(origin: .zero, size: box), cornerRadius: box.height / 2).fill()
            text.draw(at: CGPoint(x: 6, y: 2))
        }
        #else
        image = NSImage(size: box, flipped: true) { _ in
            colour.withAlphaComponent(0.14).setFill()
            NSBezierPath(roundedRect: CGRect(origin: .zero, size: box), xRadius: box.height / 2, yRadius: box.height / 2).fill()
            text.draw(at: CGPoint(x: 6, y: 2))
            return true
        }
        #endif
        bounds = CGRect(x: 0, y: font.descender, width: box.width, height: box.height)
    }

    required init?(coder: NSCoder) {
        fatalError("not archived")
    }
}

// MARK: The blocks' views

/// A picture of the page, from the device's copy (fetched once if not
/// kept), as wide as the column allows, its corners rounded as Apple
/// Notes rounds them.
struct NoteImageBlock: View {
    let src: String
    let session: NoteSession
    let loaded: (CGFloat) -> Void
    @State private var image: PlatformImage?
    @Environment(\.colours) private var colours

    var body: some View {
        Group {
            if let image {
                #if os(iOS)
                Image(uiImage: image).resizable().scaledToFit()
                #else
                Image(nsImage: image).resizable().scaledToFit()
                #endif
            } else {
                RoundedRectangle(cornerRadius: 12, style: .continuous).fill(Color(colours.fill))
                    .overlay { HearthIcon(name: "ic_image", size: 28).foregroundStyle(.secondary) }
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .accessibilityElement()
        .accessibilityLabel("Picture")
        .accessibilityIdentifier("note.block.image")
        .task(id: src) {
            guard let path = try? await session.file(src), let img = PlatformImage(contentsOfFile: path) else { return }
            image = img
            if img.size.height > 0 { loaded(img.size.width / img.size.height) }
        }
    }
}

/// A file of the page: its kind's icon and its name; a tap shows it in
/// the system's preview (from the device's copy, fetched once).
struct NoteFileBlock: View {
    let line: NoteLine
    let session: NoteSession
    @Environment(\.colours) private var colours
    @State private var preview: URL?

    var body: some View {
        Button {
            Task {
                if let path = try? await session.file(line.src) { preview = URL(fileURLWithPath: path) }
            }
        } label: {
            HStack(spacing: 12) {
                HearthIcon(name: icon, size: 28)
                    .foregroundStyle(Color(colours.accent))
                VStack(alignment: .leading, spacing: 2) {
                    Text(line.name.isEmpty ? (line.src as NSString).lastPathComponent : line.name)
                        .font(.body.weight(.medium))
                        .foregroundStyle(Color(colours.text))
                        .lineLimit(1)
                        .truncationMode(.middle)
                    Text((line.name as NSString).pathExtension.uppercased())
                        .font(.caption)
                        .foregroundStyle(Color(colours.muted))
                }
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 14)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
        }
        .buttonStyle(.plain)
        .quickLookPreview($preview)
        .accessibilityIdentifier("note.block.file")
    }

    private var icon: String {
        switch (line.name as NSString).pathExtension.lowercased() {
        case "pdf": "ic_file_pdf"
        case "png", "jpg", "jpeg", "heic", "gif", "webp": "ic_file_image"
        case "mp4", "mov", "m4v": "ic_file_video"
        case "mp3", "m4a", "wav", "aac": "ic_file_music"
        case "xlsx", "xls", "csv", "ods": "ic_file_sheet"
        case "docx", "doc", "odt", "rtf", "txt", "md": "ic_file_document"
        case "pptx", "ppt", "odp": "ic_file_slides"
        default: "ic_file"
        }
    }
}

/// A line across.
struct NoteRuleBlock: View {
    @Environment(\.colours) private var colours

    var body: some View {
        Rectangle().fill(Color(colours.edge)).frame(height: 1)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// Something of the page this editor shows but does not edit: its words,
/// muted, in a soft box.
struct NoteOtherBlock: View {
    let text: String
    @Environment(\.colours) private var colours

    var body: some View {
        Text(text.isEmpty ? "…" : text)
            .font(.callout)
            .foregroundStyle(Color(colours.muted))
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .padding(10)
            .background(Color(colours.fill), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            .accessibilityIdentifier("note.block.other")
    }
}
