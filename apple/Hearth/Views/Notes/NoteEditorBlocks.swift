// The editor as the blocks' host: which view each block is, how tall it
// is at a width, and laying a block out again once its size is known.

import HearthCore
import HearthKit
import SwiftUI

extension NoteEditorController: NoteBlockHost {
    func view(for attachment: NoteBlockAttachment) -> AnyView {
        let line = attachment.line
        let content: AnyView
        switch line.kind {
        case .image, .sketch:
            content = AnyView(NoteImageBlock(src: line.src, session: session) { [weak self, weak attachment] aspect in
                guard let self, let attachment, attachment.aspect != aspect else { return }
                attachment.aspect = aspect
                self.resized(attachment)
            })
        case .attachment:
            content = AnyView(NoteFileBlock(line: line, session: session))
        case .ink:
            content = AnyView(NoteInkBlockHost(controller: self, attachment: attachment))
        case .table:
            content = AnyView(NoteTableBlock(attachment: attachment, editable: session.canEdit,
                                             changed: { [weak self, weak attachment] new, resized in
                                                 guard let self, let attachment else { return }
                                                 self.tableChanged(attachment, new, resized: resized)
                                             },
                                             removed: { [weak self, weak attachment] in
                                                 guard let self, let attachment else { return }
                                                 self.removeBlock(attachment)
                                             },
                                             editingChanged: { [weak self] on in self?.cellEditing = on }))
        case .rule:
            content = AnyView(NoteRuleBlock())
        default:
            content = AnyView(NoteOtherBlock(text: line.text))
        }
        return AnyView(content.environment(\.colours, colours))
    }

    func height(for attachment: NoteBlockAttachment, width: CGFloat) -> CGFloat {
        let line = attachment.line
        switch line.kind {
        case .image, .sketch:
            guard let aspect = attachment.aspect, aspect > 0 else { return min(220, width * 0.6) }
            return ceil(width / aspect)
        case .ink:
            guard let aspect = attachment.aspect, aspect > 0 else { return 160 }
            return ceil(min(width, attachment.naturalWidth ?? width) / aspect)
        case .table:
            return NoteTableMetrics.height(rows: line.table.count, editable: session.canEdit)
        case .attachment:
            return 64
        case .rule:
            return 17
        default:
            let font = PlatformFont.preferredFont(forTextStyle: .callout)
            let box = (line.text as NSString).boundingRect(with: CGSize(width: width - 20, height: .greatestFiniteMagnitude),
                                                           options: [.usesLineFragmentOrigin], attributes: [.font: font],
                                                           context: nil)
            return ceil(box.height) + 22
        }
    }

    func resized(_ attachment: NoteBlockAttachment) {
        guard let lm = textView.textLayoutManager, let cs = lm.textContentManager as? NSTextContentStorage,
              let at = location(of: attachment) else { return }
        let origin = cs.documentRange.location
        if let a = cs.location(origin, offsetBy: at), let b = cs.location(a, offsetBy: 1),
           let r = NSTextRange(location: a, end: b) {
            lm.invalidateLayout(for: r)
            #if os(iOS)
            textView.setNeedsLayout()
            #else
            textView.needsLayout = true
            #endif
        }
    }
}

/// A drawing block that follows the editor's saves of it.
struct NoteInkBlockHost: View {
    let controller: NoteEditorController
    let attachment: NoteBlockAttachment

    var body: some View {
        let src = attachment.line.src
        NoteInkBlock(src: src, session: controller.session, version: controller.inkVersions[src] ?? 0,
                     loaded: { [weak controller, weak attachment] width, aspect in
                         guard let controller, let attachment,
                               attachment.aspect != aspect || attachment.naturalWidth != width else { return }
                         attachment.aspect = aspect
                         attachment.naturalWidth = width
                         controller.resized(attachment)
                     },
                     open: { [weak controller] in controller?.drawing = src })
    }
}
