// The newest files, left for the Home Screen's widget (HearthGlance) in
// the App Group's container; the widget is then drawn again.

#if os(iOS)
import Foundation
import HearthGlance
import WidgetKit

@MainActor
enum WidgetFiles {
    /// Leaves `glance` for the widget; nil: nobody is signed in.
    static func set(_ glance: Glance?) {
        guard let group = try? LaunchSettings.value("HearthAppGroup"),
              let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) else { return }
        do {
            try Glance.write(glance, in: container)
        } catch {
            Diagnostics.record("app", "widget", detail: String(describing: error), note: true)
        }
        WidgetCenter.shared.reloadAllTimelines()
    }
}
#endif
