// How sizes and dates read in the Files list.

import Foundation

/// The Files list's formatting, with the locale, calendar and "now" given
/// so tests read fixed results. The format styles are made once here, not
/// for every row drawn.
public struct Formats: Sendable {
    public let locale: Locale
    public let calendar: Calendar
    private let sizeStyle: ByteCountFormatStyle
    private let timeStyle: Date.FormatStyle
    private let dayStyle: Date.FormatStyle
    private let fullStyle: Date.FormatStyle

    public init(locale: Locale = .autoupdatingCurrent, calendar: Calendar = .autoupdatingCurrent) {
        self.locale = locale
        self.calendar = calendar
        sizeStyle = ByteCountFormatStyle(style: .file, allowedUnits: .all, spellsOutZero: true,
                                         includesActualByteCount: false, locale: locale)
        let base = Date.FormatStyle(locale: locale, calendar: calendar, timeZone: calendar.timeZone)
        timeStyle = base.hour().minute()
        dayStyle = base.day().month(.abbreviated)
        fullStyle = base.day().month(.abbreviated).year()
    }

    /// A file's size as the platform writes file sizes ("4.2 MB"), in
    /// decimal units as Finder and the Files app do.
    public func size(_ bytes: Int64) -> String {
        sizeStyle.format(bytes)
    }

    /// A change time from Unix milliseconds: the time alone today, the day
    /// and month this year, the full date before that.
    public func date(ms: Int64, now: Date = Date()) -> String {
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        if calendar.isDate(date, inSameDayAs: now) { return timeStyle.format(date) }
        if calendar.component(.year, from: date) == calendar.component(.year, from: now) {
            return dayStyle.format(date)
        }
        return fullStyle.format(date)
    }
}
