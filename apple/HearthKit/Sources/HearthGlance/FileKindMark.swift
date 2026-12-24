// A file's kind as its icon and colour show it, in the app's lists and in
// the widget: OneDrive's way, documents blue, sheets green, slides orange,
// PDFs red, pictures and videos purple, the rest muted. Android's FileKind
// is the same table.

/// A kind of file with a mark of its own.
public enum FileKindMark: String, Codable, Equatable, Sendable {
    case pdf, image, video, music, sheet, slides, document, archive, other

    /// The kind of a file of type `mime`.
    public init(mime m: String) {
        self = if m == "application/pdf" { .pdf }
            else if m.hasPrefix("image/") { .image }
            else if m.hasPrefix("video/") { .video }
            else if m.hasPrefix("audio/") { .music }
            else if m.contains("spreadsheet") || m.contains("excel") || m == "text/csv" { .sheet }
            else if m.contains("presentation") || m.contains("powerpoint") { .slides }
            else if m.contains("wordprocessing") || m.contains("msword") || m.contains("opendocument.text") { .document }
            else if m == "application/zip" || m.contains("compressed") || m.contains("tar") { .archive }
            else { .other }
    }

    /// Its icon in the app's own set.
    public var icon: String { self == .other ? "ic_file" : "ic_file_\(rawValue)" }

    /// Its colour in the light and the dark theme (0xRRGGBB), or nil for
    /// the muted text colour.
    public var colour: (light: UInt32, dark: UInt32)? {
        switch self {
        case .pdf: (0xc50f1f, 0xe37d80)
        case .document: (0x185abd, 0x6ca0f0)
        case .sheet: (0x107c41, 0x54b054)
        case .slides: (0xc43e1c, 0xf0906c)
        case .image, .video: (0x8764b8, 0xb9a3dc)
        case .music, .archive, .other: nil
        }
    }
}
