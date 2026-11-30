// The bar's title over a Hearth page that moves by itself (the kept
// Office page, a web sheet: the Library opening another book, a link):
// the page's own title, which Hearth writes as "<name> - Hearth" (with
// "(3) " before it while mail is unread), read back to the name.

import Foundation

public enum PageTitle {
    /// The name in a page's title; nil when the page names nothing of its
    /// own (empty, or just "Hearth"), so the bar keeps what it showed.
    public static func shown(_ title: String?) -> String? {
        guard var t = title?.trimmingCharacters(in: .whitespacesAndNewlines) else { return nil }
        if let r = t.range(of: #"^\(\d+\+?\) "#, options: .regularExpression) { t.removeSubrange(r) }
        if t.hasSuffix(" - Hearth") { t = String(t.dropLast(" - Hearth".count)) }
        t = t.trimmingCharacters(in: .whitespaces)
        return t.isEmpty || t == "Hearth" || t == "- Hearth" ? nil : t
    }
}
