// The name a photo or video from the photo library is uploaded under.
// The library's picker hands each item over as a temporary file with a
// made-up name (a UUID, and .mp4 for a video it converted); the item's
// own name (IMG_0412) comes apart, without its extension, from the item
// provider. The extension is that of the file's own type.

import Foundation

public enum PickedName {
    /// `suggested` (the item provider's name, often without an extension)
    /// with the first of `extensions`, the file type's extensions (the
    /// preferred first; the app reads them from the type). Nil when the
    /// provider has no name.
    public static func name(suggested: String?, extensions: [String]) -> String? {
        guard let stem = suggested?.trimmingCharacters(in: .whitespacesAndNewlines), !stem.isEmpty else { return nil }
        let clean = stem.replacingOccurrences(of: "/", with: "-")
        guard let ext = extensions.first else { return clean }
        // A name that already ends in one of the type's extensions keeps it.
        let have = (clean as NSString).pathExtension.lowercased()
        if !have.isEmpty, extensions.contains(where: { $0.lowercased() == have }) {
            return clean
        }
        return "\(clean).\(ext)"
    }
}
