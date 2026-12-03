// How Talk writes times, lengths and names: the list's time column, the
// chat's day separators, a voice note's length, a call's clock, initials
// and their tone. Plain functions over a calendar and "now", so the
// tests pin both.

import Foundation

/// A length as a clock: 0:42, 12:48, 1:02:03.
public enum Durations {
    public static func clock(ms: Int64) -> String {
        clock(seconds: Int(ms / 1000))
    }

    public static func clock(seconds: Int) -> String {
        let s = max(0, seconds)
        let h = s / 3600, m = (s % 3600) / 60, sec = s % 60
        return h > 0 ? String(format: "%d:%02d:%02d", h, m, sec) : String(format: "%d:%02d", m, sec)
    }
}

/// Times and days, as the list and the chat show them. The formatters are
/// made once (a formatter costs far more to make than to use: a chat's
/// page formats a hundred times); formatting with them is thread-safe.
public struct ChatTime: @unchecked Sendable {
    public let calendar: Calendar
    public let locale: Locale
    private let clock: DateFormatter
    private let weekdayName: DateFormatter
    private let dayMonth: DateFormatter
    private let longDate: DateFormatter
    private let longDateYear: DateFormatter

    public init(calendar: Calendar = .current, locale: Locale = .current) {
        self.calendar = calendar
        self.locale = locale
        func make(_ pattern: String) -> DateFormatter {
            let f = DateFormatter()
            f.calendar = calendar
            f.timeZone = calendar.timeZone
            f.locale = locale
            f.dateFormat = pattern
            return f
        }
        clock = make("HH:mm")
        weekdayName = make("EEEE")
        dayMonth = make("dd/MM")
        longDate = make("d MMMM")
        longDateYear = make("d MMMM yyyy")
    }

    /// The list's time column: the time today, "Yesterday", the weekday
    /// within a week, else the date.
    public func listLabel(_ ms: Int64, now: Date) -> String {
        let date = Self.date(ms)
        switch daysBetween(date, now) {
        case 0: return clock.string(from: date)
        case 1: return "Yesterday"
        case 2...6: return weekdayName.string(from: date)
        default: return dayMonth.string(from: date)
        }
    }

    /// A day separator in a chat: "Today", "Yesterday", the weekday within
    /// a week, else the date written out.
    public func dayLabel(_ ms: Int64, now: Date) -> String {
        let date = Self.date(ms)
        switch daysBetween(date, now) {
        case 0: return "Today"
        case 1: return "Yesterday"
        case 2...6: return weekdayName.string(from: date)
        default:
            let thisYear = calendar.isDate(date, equalTo: now, toGranularity: .year)
            return (thisYear ? longDate : longDateYear).string(from: date)
        }
    }

    /// The time in a bubble: 24-hour, as Hearth's web shows it.
    public func time(_ ms: Int64) -> String { clock.string(from: Self.date(ms)) }

    /// Whether two moments fall on the same day.
    public func sameDay(_ a: Int64, _ b: Int64) -> Bool {
        calendar.isDate(Self.date(a), inSameDayAs: Self.date(b))
    }

    public static func date(_ ms: Int64) -> Date { Date(timeIntervalSince1970: Double(ms) / 1000) }
    public static func ms(_ date: Date) -> Int64 { Int64((date.timeIntervalSince1970 * 1000).rounded()) }

    private func daysBetween(_ date: Date, _ now: Date) -> Int {
        calendar.dateComponents([.day], from: calendar.startOfDay(for: date), to: calendar.startOfDay(for: now)).day ?? 0
    }
}

/// A name's initials and the calm tone its avatar takes (four pairs,
/// docs/design.md, Hearth Talk).
public enum Initials {
    /// Up to two initials: "Sam Adeyemi" SA, "Design team" DT; "?" for none.
    public static func of(_ name: String) -> String {
        let words = name.split(whereSeparator: { " ._@-".contains($0) })
        let letters = words.prefix(2).compactMap(\.first).map { String($0).uppercased() }.joined()
        return letters.isEmpty ? "?" : letters
    }

    /// The tone's index, 0 to 3, from the chat's id: one chat keeps one
    /// colour everywhere, on both platforms.
    public static func tone(id: Int64) -> Int {
        Int(id.magnitude % 4)
    }
}
