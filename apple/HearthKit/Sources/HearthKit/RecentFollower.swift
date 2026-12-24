// What the Home Screen shows of the account (the icon's menu, the widget)
// kept in step with the device's lists.

/// Reads what is shown off the main thread once changes have settled, and
/// gives it to the system only when it is another.
@MainActor
public final class RecentFollower<Shown: Equatable & Sendable> {
    /// What is shown with nobody signed in.
    private let none: Shown
    private let settle: Duration
    private let read: @Sendable () -> Shown
    private let give: (Shown) -> Void
    private var waiting: Task<Void, Never>?
    /// What the system was last given; nil: not known (the app has just
    /// started).
    private var given: Shown?

    init(none: Shown, settle: Duration, read: @escaping @Sendable () -> Shown, give: @escaping (Shown) -> Void) {
        self.none = none
        self.settle = settle
        self.read = read
        self.give = give
    }

    /// The device's lists may have changed.
    public func changed() {
        waiting?.cancel()
        waiting = Task { [weak self, read, settle] in
            try? await Task.sleep(for: settle)
            guard !Task.isCancelled else { return }
            let shown = await Self.off(read)
            // Cleared meanwhile: what was read is the last account's.
            guard !Task.isCancelled else { return }
            self?.set(shown)
        }
    }

    /// Signed out: nothing of the account stays there.
    public func clear() {
        waiting?.cancel()
        waiting = nil
        set(none)
    }

    private func set(_ shown: Shown) {
        guard shown != given else { return }
        given = .some(shown)
        give(shown)
    }

    @concurrent nonisolated private static func off(_ read: @Sendable () -> Shown) async -> Shown {
        read()
    }
}
