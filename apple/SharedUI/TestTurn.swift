// The UI tests' way to open and close a foldable iPhone.

#if os(iOS) && HEARTH_TEST_SEAMS
import notify

/// Test builds (HEARTH_TEST_TURNS=1): the UI test's signal, at which the
/// app takes the other width, as a foldable iPhone opened or closed does
/// (no simulator lets a UI test do that). A Darwin notification: it
/// arrives whatever lies over the app.
enum TestTurn {
    static let name = "com.danvics.hearth.test.turn"

    static func signals() -> AsyncStream<Void> {
        AsyncStream { more in
            var token: Int32 = 0
            notify_register_dispatch(name, &token, .main) { _ in more.yield() }
            let kept = token
            more.onTermination = { _ in notify_cancel(kept) }
        }
    }
}
#endif
