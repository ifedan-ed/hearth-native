import Foundation

public extension ChatItem {
    /// A numbered bubble with half its height in view. A long message
    /// needs half of the available space between the bars instead.
    func visibleSequence(height: CGFloat, exposed: CGFloat, viewport: CGFloat) -> Int64? {
        guard case .message(let row) = self, row.message.seq > 0,
              height > 0, viewport > 0, exposed * 2 >= min(height, viewport) else { return nil }
        return row.message.seq
    }
}

/// One pending read for the visible bubble. A transient failure gets
/// two short retries, then waits for a refresh (including reconnect).
@MainActor
final class VisibleReceipt {
    private let send: @MainActor (Int64) async throws -> Void
    private let delay: Duration
    private var visible: Int64?
    private var pending = false
    private(set) var task: Task<Void, Never>?

    init(delay: Duration = .seconds(1), send: @escaping @MainActor (Int64) async throws -> Void) {
        self.delay = delay
        self.send = send
    }

    func show(_ seq: Int64?) {
        guard seq != visible else { return }
        visible = seq
        pending = seq != nil
        task?.cancel()
        task = nil
        if let seq { submit(seq) }
    }

    func refreshed() {
        guard pending, let visible else { return }
        // A failure from the old connection may still be in flight.
        task?.cancel()
        submit(visible)
    }

    private func submit(_ seq: Int64) {
        task = Task { [weak self, send, delay] in
            for attempt in 0...2 {
                if attempt > 0 { try? await Task.sleep(for: delay * attempt) }
                guard !Task.isCancelled, self != nil else { return }
                do {
                    try await send(seq)
                    if !Task.isCancelled { self?.pending = false }
                    return
                } catch {
                    guard !Task.isCancelled else { return }
                }
            }
        }
    }
}
