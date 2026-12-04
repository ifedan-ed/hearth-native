// The words of Notes' lists: a group's heading and a row's time, as Apple
// Notes writes them. The core decides which group a row is in and how its
// time is written (list.rs); the words are the person's language's.

import Foundation
import HearthCore

/// Writes the lists' headings and times in a locale and time zone (the
/// device's in the app, fixed ones in tests).
public struct NoteFormat: Sendable {
    public let locale: Locale
    public let timeZone: TimeZone

    public init(locale: Locale = .autoupdatingCurrent, timeZone: TimeZone = .autoupdatingCurrent) {
        self.locale = locale
        self.timeZone = timeZone
    }

    /// The minutes east of UTC at `date`, as the core's lists take them.
    public func utcOffsetMinutes(at date: Date) -> Int32 {
        Int32(timeZone.secondsFromGMT(for: date) / 60)
    }

    /// A group's heading: "Pinned", "Today", "Previous 7 Days",
    /// "Previous 30 Days", a month's name, a year.
    public func title(_ group: NoteGroup) -> String {
        switch group {
        case .pinned: "Pinned"
        case .today: "Today"
        case .previous7: "Previous 7 Days"
        case .previous30: "Previous 30 Days"
        case .month(let m):
            calendar.standaloneMonthSymbols[(Int(m) - 1).clamped(0, 11)]
        case .year(let y): String(y)
        }
    }

    /// A row's time: the time of day (9:50 PM), the weekday (Sunday) or
    /// the date (11/12/26), as the core chose.
    public func stamp(_ row: NoteRow) -> String {
        let date = Date(timeIntervalSince1970: Double(row.updatedMs) / 1000)
        let f = DateFormatter()
        f.locale = locale
        f.timeZone = timeZone
        switch row.stamp {
        case .time:
            f.dateStyle = .none
            f.timeStyle = .short
        case .weekday:
            f.setLocalizedDateFormatFromTemplate("EEEE")
        case .date:
            f.dateStyle = .short
            f.timeStyle = .none
        }
        return f.string(from: date)
    }

    /// A row's second line: its time, then its first line of words ("No
    /// additional text" when it has none, as Apple Notes says). Only the
    /// first line: the lines after it would show as a cut-off "…".
    public func detail(_ row: NoteRow) -> (stamp: String, snippet: String) {
        let first = row.snippet.split(whereSeparator: \.isNewline)
            .map { $0.trimmingCharacters(in: .whitespaces) }
            .first { !$0.isEmpty } ?? ""
        return (stamp(row), first.isEmpty ? "No additional text" : first)
    }

    /// "1 Note", "6 Notes".
    public static func count(_ n: Int) -> String {
        n == 1 ? "1 Note" : "\(n) Notes"
    }

    private var calendar: Calendar {
        var c = Calendar(identifier: .gregorian)
        c.locale = locale
        c.timeZone = timeZone
        return c
    }
}

extension Int {
    /// The value kept within `lo...hi`.
    func clamped(_ lo: Int, _ hi: Int) -> Int { Swift.min(Swift.max(self, lo), hi) }
}
