// A diary's days as the device writes and lays them out: which day is
// today, a date in the person's language, a month's weeks, the months
// folded into years. The core says which day a page is (NoteDay).

import Foundation
import HearthCore

/// A month of the calendar, written as the core writes it ("2026-12").
public struct DiaryMonth: Hashable, Comparable, Sendable, CustomStringConvertible {
    public let year: Int
    /// 1 to 12.
    public let month: Int

    public init(year: Int, month: Int) {
        self.year = year
        self.month = month
    }

    /// From "2026-12".
    public init?(_ text: String) {
        let parts = text.split(separator: "-").map { Int($0) }
        guard parts.count == 2, let y = parts[0], let m = parts[1], (1...12).contains(m) else { return nil }
        self.init(year: y, month: m)
    }

    public var description: String { DiaryDay.padded(year, 4) + "-" + DiaryDay.padded(month, 2) }

    /// The month `n` after this one (before it, with a minus).
    public func moved(by n: Int) -> DiaryMonth {
        let at = year * 12 + month - 1 + n
        return DiaryMonth(year: at / 12, month: at % 12 + 1)
    }

    public static func < (a: DiaryMonth, b: DiaryMonth) -> Bool { (a.year, a.month) < (b.year, b.month) }
}

/// A day of the calendar, written as the core writes it ("2026-12-24").
public struct DiaryDay: Hashable, Sendable, CustomStringConvertible {
    public let month: DiaryMonth
    public let day: Int

    public init(month: DiaryMonth, day: Int) {
        self.month = month
        self.day = day
    }

    /// From "2026-12-24" (the core's: always a date).
    public init?(_ text: String) {
        guard text.count == 10, let m = DiaryMonth(String(text.prefix(7))), let d = Int(text.suffix(2)) else { return nil }
        self.init(month: m, day: d)
    }

    public var description: String { "\(month)-" + Self.padded(day, 2) }

    static func padded(_ n: Int, _ width: Int) -> String {
        let s = String(n)
        return String(repeating: "0", count: max(0, width - s.count)) + s
    }
}

/// One fold of a diary's list.
public enum DiaryFold: Equatable, Sendable {
    /// A month of this year.
    case month(NoteMonth)
    /// Another year and its months.
    case year(Int, [NoteMonth])
}

/// The calendar's sums, in a locale.
public struct DiaryCalendar: Sendable {
    let locale: Locale

    public init(locale: Locale = .autoupdatingCurrent) {
        self.locale = locale
    }

    /// Gregorian days counted in UTC: a day is a date here, not a moment.
    private static let days: Calendar = {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(secondsFromGMT: 0) ?? c.timeZone
        return c
    }()

    /// The zone that says which day it is: the account's ("Africa/Lagos"),
    /// or `device` when it has none or one this device does not know.
    public static func zone(_ name: String, device: TimeZone) -> TimeZone {
        name.isEmpty ? device : TimeZone(identifier: name) ?? device
    }

    /// Today in `zone`.
    public static func today(_ now: Date, in zone: TimeZone) -> DiaryDay {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = zone
        let p = c.dateComponents([.year, .month, .day], from: now)
        return DiaryDay(month: DiaryMonth(year: p.year ?? 1970, month: p.month ?? 1), day: p.day ?? 1)
    }

    /// How long until the next day begins in `zone`, in seconds.
    public static func toTomorrow(_ now: Date, in zone: TimeZone) -> TimeInterval {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = zone
        return (c.dateInterval(of: .day, for: now)?.end ?? now.addingTimeInterval(86_400)).timeIntervalSince(now)
    }

    /// "Thursday, December 24, 2026", as the person's language writes it.
    public func written(_ day: DiaryDay) -> String {
        let f = formatter
        f.dateStyle = .full
        f.timeStyle = .none
        return f.string(from: Self.date(day))
    }

    /// "December 2026".
    public func name(_ month: DiaryMonth) -> String {
        let f = formatter
        f.setLocalizedDateFormatFromTemplate("yMMMM")
        return f.string(from: Self.date(DiaryDay(month: month, day: 1)))
    }

    /// The days of the week, from the region's first: a letter to show and
    /// the whole word.
    public var weekdays: [(short: String, full: String)] {
        let f = formatter
        let short: [String] = f.veryShortStandaloneWeekdaySymbols
        let full: [String] = f.standaloneWeekdaySymbols
        return (0..<7).map { i in
            let at = (first - 1 + i) % 7
            return (short.indices.contains(at) ? short[at] : "", full.indices.contains(at) ? full[at] : "")
        }
    }

    /// A month's weeks: seven places each, nil outside the month.
    public func weeks(_ month: DiaryMonth) -> [[DiaryDay?]] {
        let start = Self.date(DiaryDay(month: month, day: 1))
        let lead = (Self.days.component(.weekday, from: start) - first + 7) % 7
        let length = Self.days.range(of: .day, in: .month, for: start)?.count ?? 0
        var places: [DiaryDay?] = Array(repeating: nil, count: lead)
        places += (1...max(1, length)).map { DiaryDay(month: month, day: $0) }
        while places.count % 7 != 0 { places.append(nil) }
        return stride(from: 0, to: places.count, by: 7).map { Array(places[$0..<$0 + 7]) }
    }

    /// The months as the list folds them: this year's each on its own,
    /// then every other year with its months. Newest first, as given.
    public static func folds(_ months: [NoteMonth], year: Int) -> [DiaryFold] {
        var out: [DiaryFold] = []
        var others: [(Int, [NoteMonth])] = []
        for m in months {
            guard let y = DiaryMonth(m.month)?.year else { continue }
            if y == year {
                out.append(.month(m))
            } else if others.last?.0 == y {
                others[others.count - 1].1.append(m)
            } else {
                others.append((y, [m]))
            }
        }
        return out + others.map { .year($0.0, $0.1) }
    }

    /// The region's first day of the week, 1 for Sunday.
    private var first: Int {
        switch locale.firstDayOfWeek {
        case .sunday: 1
        case .monday: 2
        case .tuesday: 3
        case .wednesday: 4
        case .thursday: 5
        case .friday: 6
        case .saturday: 7
        @unknown default: 1
        }
    }

    private var formatter: DateFormatter {
        let f = DateFormatter()
        f.locale = locale
        f.calendar = Self.days
        f.timeZone = Self.days.timeZone
        return f
    }

    private static func date(_ day: DiaryDay) -> Date {
        days.date(from: DateComponents(year: day.month.year, month: day.month.month, day: day.day)) ?? Date(timeIntervalSince1970: 0)
    }
}

extension NoteFormat {
    /// A diary's day by its written date and the words after it, or nil
    /// when the page's title is shown as it is.
    public func label(_ day: NoteDay?) -> String? {
        guard let day, let words = day.words, let d = DiaryDay(day.date) else { return nil }
        let date = DiaryCalendar(locale: locale).written(d)
        return words.isEmpty ? date : "\(date) · \(words)"
    }

    /// What a page is called wherever it is listed: a diary's day by its
    /// written date, any other by its title ("New Note" with none).
    public func name(_ row: NoteRow) -> String {
        label(row.day) ?? (row.title.isEmpty ? "New Note" : row.title)
    }
}
