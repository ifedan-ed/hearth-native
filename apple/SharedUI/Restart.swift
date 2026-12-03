// Starting an app again over another server: the sign-in's Server field
// keeps the address typed, then asks the app to make a new core over it
// (its own data folder). Each app supplies the run.

import SwiftUI

/// Starts the app again (the sign-in's Server field, once another server
/// is kept).
struct Restart {
    let run: @MainActor () -> Void
}

extension EnvironmentValues {
    @Entry var restart = Restart {}
}
