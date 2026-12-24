// Upload File: the widget's button opens Hearth on the picker of files,
// uploading into the top folder, as the Home Screen's menu of the icon
// does. Compiled into the widget too, where it is only named, never run.
// Not offered in Shortcuts, where a file would be passed in.

#if os(iOS)
import AppIntents
#if !HEARTH_WIDGET
import HearthKit
#endif

struct UploadFileIntent: AppIntent {
    static let title: LocalizedStringResource = "Upload File"
    static let openAppWhenRun = true
    static let isDiscoverable = false

    @MainActor
    func perform() async throws -> some IntentResult {
        #if !HEARTH_WIDGET
        SystemSearch.shared?.app.follow(.upload(photos: false))
        #endif
        return .result()
    }
}
#endif
