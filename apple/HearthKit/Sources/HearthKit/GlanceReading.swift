// The widget's newest files, read from the core's store for the file the
// app leaves it (HearthGlance).

import HearthCore
import HearthGlance

extension Glance {
    /// How many of the recent list are looked through (folders are in it
    /// too).
    private static let looked = 20

    /// The newest files on the device.
    public static func newest(core: any HearthProtocol) -> Glance {
        Glance(files: RecentFile.newest(core: core, limit: looked).prefix(most).map {
            File(path: $0.path, name: $0.name, folder: $0.folder, kind: FileKindMark(mime: $0.mime))
        })
    }
}

/// Keeps what the widget shows in step with the device's lists; nil:
/// nobody is signed in.
public typealias GlanceFollower = RecentFollower<Glance?>

extension RecentFollower where Shown == Glance? {
    public convenience init(core: any HearthProtocol, settle: Duration = .seconds(2), give: @escaping (Glance?) -> Void) {
        self.init(none: nil, settle: settle, read: { Glance.newest(core: core) }, give: give)
    }
}
