// The UI tests' settings, read from the launch environment in test builds
// alone (HEARTH_TEST_SEAMS, given by ci/apple/desktop-tests.sh); nil and
// false in every other build:
//   HEARTH_TEST_SYNC_PROGRAM=PATH  the service's program instead of the
//                        bundle's own (the stand-in, hearth-sync-standin,
//                        whose scene the tests set with
//                        HEARTH_STANDIN_SCENE and HEARTH_STANDIN_GRANT in
//                        the app's environment, which the service gets)
//   HEARTH_TEST_RESET=1  every account signed out and the state folder
//                        emptied at start
//   HEARTH_TEST_BROWSER=PATH  a program given the sign-in page's address in
//                        place of the system browser ("-": none)
//   HEARTH_TEST_APPEARANCE=dark  the app in dark

import AppKit

enum TestSettings {
    static var syncProgram: String? { value("HEARTH_TEST_SYNC_PROGRAM") }
    static var reset: Bool { value("HEARTH_TEST_RESET") == "1" }
    static var browser: String? { value("HEARTH_TEST_BROWSER") }

    @MainActor
    static func applyAppearance() {
        if value("HEARTH_TEST_APPEARANCE") == "dark" {
            NSApplication.shared.appearance = NSAppearance(named: .darkAqua)
        }
    }

    private static func value(_ name: String) -> String? {
        #if HEARTH_TEST_SEAMS
        ProcessInfo.processInfo.environment[name]
        #else
        nil
        #endif
    }
}
