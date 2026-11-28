// How sizes and dates read in the Files list.

import Foundation

/// The Files list's formatting, with the locale, calendar and "now" given
/// so tests read fixed results.
public struct Formats: Sendable {
    public var locale: Locale
    public var calendar: Calendar

    public init(locale: Locale = .autoupdatingCurrent, calendar: Calendar = .autoupdatingCurrent) {
        self.locale = locale
        self.calendar = calendar
    }

    /// A file's size as the platform writes file sizes ("4.2 MB"), in
    /// decimal units as Finder and the Files app do.
    public func size(_ bytes: Int64) -> String {
        ByteCountFormatStyle(style: .file, allowedUnits: .all, spellsOutZero: true,
                             includesActualByteCount: false, locale: locale)
            .format(bytes)
    }

    /// A change time from Unix milliseconds: the time alone today, the day
    /// and month this year, the full date before that.
    public func date(ms: Int64, now: Date = Date()) -> String {
        let date = Date(timeIntervalSince1970: Double(ms) / 1000)
        var style = Date.FormatStyle(locale: locale, calendar: calendar, timeZone: calendar.timeZone)
        if calendar.isDate(date, inSameDayAs: now) {
            style = style.hour().minute()
        } else if calendar.component(.year, from: date) == calendar.component(.year, from: now) {
            style = style.day().month(.abbreviated)
        } else {
            style = style.day().month(.abbreviated).year()
        }
        return style.format(date)
    }
}
