// The composer's text field: a UITextView, for what SwiftUI's TextField
// cannot do. Selected words offer Format in the system's edit menu
// (Bold, Italic, Strikethrough, Monospace, Link, Quote, as Telegram's),
// which puts Markdown round them (the core's compose.rs); a paste of
// formatted text from another app comes in as Markdown; the selection
// is read in UTF-16 units, as the core counts. It grows with its lines
// up to five, then scrolls.

import HearthKit
import SwiftUI
import TalkKit
import UIKit

struct ComposerField: UIViewRepresentable {
    @Binding var text: String
    /// The format mark chosen over the selection: the new selection.
    let format: (DraftMark, Range<Int>) -> Range<Int>
    /// The keyboard goes on from the field of the app's other frame.
    var keyboard: KeyboardPlace? = nil
    var placeholder = "Message"
    /// The most lines shown before the field scrolls.
    var maxLines = 5

    func makeUIView(context: Context) -> FieldView {
        let v = FieldView()
        v.delegate = context.coordinator
        v.coordinator = context.coordinator
        v.keyboard = keyboard
        v.font = .preferredFont(forTextStyle: .body)
        v.adjustsFontForContentSizeCategory = true
        v.backgroundColor = .clear
        v.textContainerInset = UIEdgeInsets(top: 9, left: 0, bottom: 9, right: 0)
        v.textContainer.lineFragmentPadding = 0
        v.isScrollEnabled = false
        v.autocapitalizationType = .sentences
        v.accessibilityIdentifier = "composer.field"
        v.accessibilityLabel = placeholder
        v.placeholder.text = placeholder
        v.placeholder.textColor = UIColor(context.environment.colours.muted)
        v.text = text
        return v
    }

    func updateUIView(_ v: FieldView, context: Context) {
        context.coordinator.parent = self
        if v.text != text {
            v.text = text
            // Words put in from outside (an edit, a draft) leave the caret at their end.
            let end = v.endOfDocument
            v.selectedTextRange = v.textRange(from: end, to: end)
        }
        v.placeholder.isHidden = !text.isEmpty
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView v: FieldView, context: Context) -> CGSize? {
        let width = proposal.width ?? 200
        let fits = v.sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude))
        let line = v.font?.lineHeight ?? 20
        let most = line * CGFloat(maxLines) + v.textContainerInset.top + v.textContainerInset.bottom
        let scrolls = fits.height > most
        if v.isScrollEnabled != scrolls { DispatchQueue.main.async { v.isScrollEnabled = scrolls } }
        return CGSize(width: width, height: min(fits.height, most))
    }

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    @MainActor
    final class Coordinator: NSObject, UITextViewDelegate {
        var parent: ComposerField

        init(_ parent: ComposerField) { self.parent = parent }

        func textViewDidChange(_ v: UITextView) {
            parent.text = v.text
            (v as? FieldView)?.placeholder.isHidden = !v.text.isEmpty
        }

        /// Format, after the system's own items, while words are selected.
        func textView(_ v: UITextView, editMenuForTextIn range: NSRange, suggestedActions: [UIMenuElement]) -> UIMenu? {
            guard range.length > 0 else { return UIMenu(children: suggestedActions) }
            let marks = DraftMark.allCases.map { mark in
                UIAction(title: mark.title, image: UIImage(named: Self.icon(mark))) { [weak self, weak v] _ in
                    guard let self, let v else { return }
                    self.apply(mark, in: v)
                }
            }
            let format = UIMenu(title: "Format", image: UIImage(named: "ic_text_format"), children: marks)
            return UIMenu(children: suggestedActions + [format])
        }

        private static func icon(_ mark: DraftMark) -> String {
            switch mark {
            case .bold: "ic_bold"
            case .italic: "ic_italic"
            case .strikethrough: "ic_strike"
            case .monospace: "ic_code"
            case .link: "ic_link"
            case .quote: "ic_quote"
            }
        }

        /// The mark over the selection; the core says what the text and the
        /// selection become.
        func apply(_ mark: DraftMark, in v: UITextView) {
            let r = v.selectedRange
            let sel = parent.format(mark, r.location..<(r.location + r.length))
            v.text = parent.text
            v.selectedRange = NSRange(location: sel.lowerBound, length: sel.count)
            (v as? FieldView)?.placeholder.isHidden = !v.text.isEmpty
        }

        /// A paste of formatted words: written as Markdown where the
        /// clipboard's HTML (or rich text) has formatting; false leaves it
        /// to the system's paste.
        func pasteFormatted(in v: UITextView) -> Bool {
            let board = UIPasteboard.general
            guard let html = Self.html(board), let text = board.string,
                  let markdown = Drafts.pasted(text: text, html: html) else { return false }
            let r = v.selectedRange
            let ns = (v.text ?? "") as NSString
            v.text = ns.replacingCharacters(in: r, with: markdown)
            v.selectedRange = NSRange(location: r.location + (markdown as NSString).length, length: 0)
            textViewDidChange(v)
            return true
        }

        /// The clipboard's HTML: its own, else its rich text written as HTML.
        private static func html(_ board: UIPasteboard) -> String? {
            if let data = board.data(forPasteboardType: "public.html"), let s = String(data: data, encoding: .utf8) { return s }
            guard let rtf = board.data(forPasteboardType: "public.rtf"),
                  let a = try? NSAttributedString(data: rtf, options: [.documentType: NSAttributedString.DocumentType.rtf],
                                                  documentAttributes: nil),
                  let data = try? a.data(from: NSRange(location: 0, length: a.length),
                                         documentAttributes: [.documentType: NSAttributedString.DocumentType.html])
            else { return nil }
            return String(data: data, encoding: .utf8)
        }
    }

    /// The text view with its placeholder and the formatted paste.
    final class FieldView: UITextView {
        weak var coordinator: Coordinator?
        /// The open chat's, of both frames.
        var keyboard: KeyboardPlace?
        let placeholder = UILabel()

        override init(frame: CGRect, textContainer: NSTextContainer?) {
            super.init(frame: frame, textContainer: textContainer)
            placeholder.font = .preferredFont(forTextStyle: .body)
            placeholder.adjustsFontForContentSizeCategory = true
            placeholder.isAccessibilityElement = false
            // A text view scrolls. Its content can be wider than what one
            // sees, so keep the hint inside the visible field. Only the
            // hint can shrink on a very narrow screen.
            placeholder.adjustsFontSizeToFitWidth = true
            placeholder.minimumScaleFactor = 0.7
            placeholder.baselineAdjustment = .alignCenters
            placeholder.translatesAutoresizingMaskIntoConstraints = false
            addSubview(placeholder)
            NSLayoutConstraint.activate([
                placeholder.leadingAnchor.constraint(equalTo: frameLayoutGuide.leadingAnchor),
                placeholder.trailingAnchor.constraint(equalTo: frameLayoutGuide.trailingAnchor),
                placeholder.topAnchor.constraint(equalTo: frameLayoutGuide.topAnchor, constant: 9),
            ])
        }

        required init?(coder: NSCoder) { fatalError("made in code") }

        /// The keyboard goes on here when the app's other frame had it.
        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window != nil { keyboard?.comes(self) } else { keyboard?.goes(self) }
        }

        /// Taken down with the keyboard up: said here, as the field's
        /// delegate may have gone before it.
        override func willMove(toWindow newWindow: UIWindow?) {
            if newWindow == nil, isFirstResponder { keyboard?.ends(self) }
            super.willMove(toWindow: newWindow)
        }

        override func resignFirstResponder() -> Bool {
            let had = isFirstResponder
            let gone = super.resignFirstResponder()
            if had && gone { keyboard?.ends(self) }
            return gone
        }

        override func paste(_ sender: Any?) {
            if coordinator?.pasteFormatted(in: self) == true { return }
            super.paste(sender)
        }
    }
}
