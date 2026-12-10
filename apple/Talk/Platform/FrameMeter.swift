// How smoothly the chat's column scrolls, measured in test builds alone
// (HEARTH_TEST_FRAMES names the file the figures go to; TalkUITests'
// testLongChat reads them): the time between two frames of the main
// thread's display link while the column is being scrolled. A frame late
// by more than one refresh is a frame the person saw dropped. Release
// builds hold none of this.

import Foundation
import QuartzCore

@MainActor
enum FrameMeter {
    #if HEARTH_TEST_SEAMS
    private static let recorder = ProcessInfo.processInfo.environment["HEARTH_TEST_FRAMES"].map { Recorder(path: $0) }
    #endif

    /// The column scrolled just now: frames count until a quarter of a
    /// second after the last such call.
    static func scrolled() {
        #if HEARTH_TEST_SEAMS
        recorder?.scrolled()
        #endif
    }
}

#if HEARTH_TEST_SEAMS
@MainActor
private final class Recorder: NSObject {
    private let path: String
    private var link: CADisplayLink?
    private var last: CFTimeInterval = 0
    private var until: CFTimeInterval = 0
    /// Each scrolled frame's time since the frame before, ms.
    private var gaps: [Double] = []
    private var written = 0

    init(path: String) {
        self.path = path
    }

    func scrolled() {
        until = CACurrentMediaTime() + 0.25
        guard link == nil else { return }
        let link = CADisplayLink(target: self, selector: #selector(frame(_:)))
        link.add(to: .main, forMode: .common)
        self.link = link
        last = 0
    }

    @objc private func frame(_ link: CADisplayLink) {
        let now = link.timestamp
        if now > until {
            // The scroll came to rest: the figures so far are written.
            link.invalidate()
            self.link = nil
            write()
            return
        }
        if last > 0 { gaps.append((now - last) * 1000) }
        last = now
    }

    /// The figures over every scrolled frame so far, one line each.
    private func write() {
        guard gaps.count > written else { return }
        written = gaps.count
        let sorted = gaps.sorted()
        func at(_ share: Double) -> Double { sorted[min(sorted.count - 1, Int(Double(sorted.count) * share))] }
        func over(_ ms: Double) -> Int { sorted.count - (sorted.firstIndex { $0 > ms } ?? sorted.count) }
        let lines = [
            "frames \(sorted.count)",
            String(format: "median_ms %.1f", at(0.5)),
            String(format: "p95_ms %.1f", at(0.95)),
            String(format: "p99_ms %.1f", at(0.99)),
            String(format: "max_ms %.1f", sorted.last ?? 0),
            "over_25ms \(over(25))",
            "over_50ms \(over(50))",
            "over_100ms \(over(100))",
        ]
        try? lines.joined(separator: "\n").appending("\n").write(toFile: path, atomically: true, encoding: .utf8)
    }
}
#endif
