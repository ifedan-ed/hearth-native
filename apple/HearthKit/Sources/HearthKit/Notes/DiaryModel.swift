// The diary on screen: its months from the device, the pages of those
// unfolded, the pages that are no day's, and the month its calendar shows.
// NotesModel reads it again with the lists and opens its days.

import Foundation
import HearthCore
import Observation

@MainActor
@Observable
public final class DiaryModel {
    /// The diary's section.
    public private(set) var section: Int64 = 0
    /// The person may write in it: days without a page can be made.
    public private(set) var canEdit = false
    /// Today in the account's time zone.
    public private(set) var today = DiaryDay(month: DiaryMonth(year: 1970, month: 1), day: 1)
    /// The months that have pages, newest first.
    public private(set) var months: [NoteMonth] = []
    /// The unfolded months' pages, by month ("2026-12").
    public private(set) var pages: [String: [NoteRow]] = [:]
    /// The pages that are no day's.
    public private(set) var others: [NoteRow] = []
    /// The unfolded years.
    public private(set) var years: Set<Int> = []
    /// The month the calendar shows.
    public private(set) var shown = DiaryMonth(year: 1970, month: 1)

    @ObservationIgnored private let core: any HearthProtocol
    @ObservationIgnored private let format: NoteFormat
    @ObservationIgnored private let now: () -> Date
    /// The person has folded or unfolded something: the list stays as they
    /// left it when pages arrive.
    @ObservationIgnored private var touched = false

    init(core: any HearthProtocol, format: NoteFormat, now: @escaping () -> Date) {
        self.core = core
        self.format = format
        self.now = now
    }

    /// Reads a diary, without the pages being deleted. One not shown
    /// before starts at today, with this month unfolded, or the newest
    /// that has pages.
    func read(_ of: Int64, canEdit: Bool, without deleting: Set<String>) {
        today = todayNow()
        if of != section {
            section = of
            shown = today.month
            years = []
            pages = [:]
            touched = false
        }
        self.canEdit = canEdit
        months = (try? core.notesMonths(section: of)) ?? []
        var open = Array(pages.keys)
        if !touched {
            let here = today.month.description
            let first = months.first { $0.month == here } ?? months.first
            open = first.map { [$0.month] } ?? []
            years = Set(open.compactMap { DiaryMonth($0)?.year }.filter { $0 != today.month.year })
        }
        let kept = Set(months.map(\.month))
        pages = Dictionary(uniqueKeysWithValues: open.filter(kept.contains).map { ($0, read(month: $0, without: deleting)) })
        let date = now()
        others = ((try? core.notesOtherPages(section: of, nowMs: NotesModel.ms(date), utcOffsetMin: format.utcOffsetMinutes(at: date))) ?? [])
            .filter { !deleting.contains($0.id) }
    }

    /// The section took Hearth's id: the same diary, as it is shown.
    func follow(_ from: Int64, to: Int64) {
        if section == from { section = to }
    }

    /// Today, asked of the clock now.
    func todayNow() -> DiaryDay { DiaryCalendar.today(now(), in: zone) }

    /// How long until ``today`` is yesterday, in seconds.
    func toTomorrow() -> TimeInterval { DiaryCalendar.toTomorrow(now(), in: zone) }

    private var zone: TimeZone {
        DiaryCalendar.zone((try? core.notesTimeZone()) ?? "", device: format.timeZone)
    }

    /// Folds or unfolds a month.
    public func toggle(month: String) {
        touched = true
        pages[month] = pages[month] == nil ? read(month: month, without: []) : nil
    }

    /// Folds or unfolds a year.
    public func toggle(year: Int) {
        touched = true
        if years.remove(year) == nil { years.insert(year) }
    }

    /// Turns the calendar by months.
    public func turn(_ n: Int) { shown = shown.moved(by: n) }

    /// The calendar shows a day's month.
    public func turn(to day: DiaryDay) { shown = day.month }

    /// The days of a month that have a page.
    public func written(_ month: DiaryMonth) -> Set<Int> {
        Set(months.first { $0.month == month.description }?.days.map(Int.init) ?? [])
    }

    /// The day of a page that is listed.
    public func day(of page: String?) -> DiaryDay? {
        pages.values.joined().first { $0.id == page }?.day.flatMap { DiaryDay($0.date) }
    }

    private func read(month: String, without deleting: Set<String>) -> [NoteRow] {
        let date = now()
        let rows = try? core.notesMonthPages(section: section, month: month, nowMs: NotesModel.ms(date),
                                             utcOffsetMin: format.utcOffsetMinutes(at: date))
        return (rows ?? []).filter { !deleting.contains($0.id) }
    }
}
