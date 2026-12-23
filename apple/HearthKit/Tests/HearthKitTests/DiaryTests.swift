// The diary's days, its list and its page's heading, over a fake core.

import Foundation
import HearthCore
import Testing
@testable import HearthKit

/// A page of the diary's section, for a day when `words` or `date` name one.
private func dayRow(_ id: String, _ title: String, _ day: NoteDay?) -> NoteRow {
    NoteRow(id: id, title: title, snippet: "", updatedMs: 0, createdMs: 0, sectionId: 71,
            section: "Days", notebookId: 7, notebook: "Diary", pinned: false, group: .today, stamp: .date, day: day)
}

@Suite struct DiaryDaysTests {
    private let us = DiaryCalendar(locale: Locale(identifier: "en_US"))
    private let uk = DiaryCalendar(locale: Locale(identifier: "en_GB"))
    private let december = DiaryMonth(year: 2026, month: 12)

    @Test func todayIsTheAccountsDay() throws {
        let tokyo = try #require(TimeZone(identifier: "Asia/Tokyo"))
        let at = try #require(ISO8601DateFormatter().date(from: "2026-12-24T23:30:00Z"))
        #expect(DiaryCalendar.today(at, in: DiaryCalendar.zone("Africa/Lagos", device: tokyo)).description == "2026-12-25")
        #expect(DiaryCalendar.today(at, in: DiaryCalendar.zone("America/New_York", device: tokyo)).description == "2026-12-24")
        // None, and one the device does not know: the device's.
        #expect(DiaryCalendar.zone("", device: tokyo) == tokyo)
        #expect(DiaryCalendar.zone("Mars/Olympus", device: tokyo) == tokyo)
        #expect(DiaryCalendar.toTomorrow(at, in: try #require(TimeZone(identifier: "UTC"))) == 30 * 60)
    }

    @Test func aDayIsWrittenInTheDevicesLanguage() throws {
        let day = NoteDay(date: "2026-12-24", words: "")
        let english = NoteFormat(locale: Locale(identifier: "en_US"))
        #expect(english.label(day) == "Thursday, December 24, 2026")
        #expect(NoteFormat(locale: Locale(identifier: "fr_FR")).label(day) == "jeudi 24 décembre 2026")
        #expect(english.label(NoteDay(date: "2026-12-24", words: "Trip")) == "Thursday, December 24, 2026 · Trip")
        // A subpage, or a date written out long ago: its own title.
        #expect(english.label(NoteDay(date: "2026-12-24", words: nil)) == nil)
        #expect(english.name(dayRow("a", "Trip", nil)) == "Trip")
        #expect(english.name(dayRow("a", "", nil)) == "New Note")
        #expect(us.name(december) == "December 2026")
    }

    @Test func aMonthsWeeksBeginOnTheRegionsFirstDay() {
        #expect(us.weekdays.first?.full == "Sunday")
        #expect(uk.weekdays.first?.full == "Monday")
        // December 2026 begins on a Tuesday.
        #expect(us.weeks(december).first?.map { $0?.day } == [nil, nil, 1, 2, 3, 4, 5])
        #expect(us.weeks(december).last?.map { $0?.day } == [27, 28, 29, 30, 31, nil, nil])
        #expect(uk.weeks(december).first?.map { $0?.day } == [nil, 1, 2, 3, 4, 5, 6])
        // A February that fills four weeks.
        #expect(uk.weeks(DiaryMonth(year: 2027, month: 2)).count == 4)
    }

    @Test func monthsTurnOverTheYear() {
        #expect(december.moved(by: 1).description == "2027-01")
        #expect(DiaryMonth(year: 2027, month: 1).moved(by: -1) == december)
        #expect(DiaryMonth("2026-13") == nil)
        #expect(DiaryDay("2026-12-04")?.description == "2026-12-04")
    }

    @Test func otherYearsFoldTheirMonths() {
        let months = ["2026-12", "2026-11", "2025-03", "2025-01", "2024-07"].map { NoteMonth(month: $0, days: [1]) }
        #expect(DiaryCalendar.folds(months, year: 2026) == [
            .month(months[0]), .month(months[1]), .year(2025, [months[2], months[3]]), .year(2024, [months[4]]),
        ])
    }
}

@MainActor
@Suite struct DiaryModelTests {
    /// Half past eleven at night in London: the next day in Lagos.
    private let late = Date(timeIntervalSince1970: 1_798_155_000)

    /// A diary of one's own (`own`) or shared to read, after a notebook.
    private func model(own: Bool = true) -> (NotesModel, FakeCore) {
        let core = FakeCore()
        core.noteBooks = [
            NoteBookInfo(id: 1, name: "Personal", color: "", shared: false, canEdit: true,
                         sections: [NoteSectionInfo(id: 11, name: "Notes", color: "")]),
            NoteBookInfo(id: 7, name: "Diary", color: "", shared: !own, canEdit: own,
                         sections: [NoteSectionInfo(id: 71, name: "Days", color: "")], diary: true),
        ]
        core.noteZone = "Africa/Lagos"
        core.diaryPages = [
            "2026-12": [dayRow("d24", "2026-12-24", NoteDay(date: "2026-12-24", words: ""))],
            "2025-03": [dayRow("m2", "2025-03-02 Trip", NoteDay(date: "2025-03-02", words: "Trip"))],
        ]
        core.diaryOthers = [dayRow("crew", "Crew", nil)]
        let format = NoteFormat(locale: Locale(identifier: "en_US"), timeZone: TimeZone(identifier: "UTC")!)
        return (NotesModel(core: core, format: format, now: { [late] in late }), core)
    }

    @Test func aDiaryIsReadFoldedAndMarked() {
        let (m, _) = model()
        m.show(.section(71))
        #expect(m.showsDiary)
        #expect(m.title(of: .section(71)) == "Diary")
        #expect(m.diary.today.description == "2026-12-25")
        #expect(m.diary.months.map(\.month) == ["2026-12", "2025-03"])
        #expect(m.diary.written(m.diary.shown) == [24])
        #expect(m.diary.pages.keys.sorted() == ["2026-12"])
        #expect(m.diary.others.map(\.id) == ["crew"])
        #expect(m.diary.day(of: "d24")?.description == "2026-12-24")
        // What the person folds and unfolds stays when the list is read
        // again.
        m.diary.toggle(year: 2025)
        m.diary.toggle(month: "2025-03")
        m.diary.toggle(month: "2026-12")
        m.reload()
        #expect(m.diary.years == [2025])
        #expect(m.diary.pages.keys.sorted() == ["2025-03"])
        m.show(.section(11))
        #expect(!m.showsDiary)
    }

    @Test func aDayIsAskedOfTheCoreAndARefusalSaid() async {
        let (m, core) = model()
        m.show(.section(71))
        #expect(await m.openToday() == "day-2026-12-25")
        #expect(core.calls.contains("notes day 71 2026-12-25"))
        core.folderAnswer = .failure(.Refused(status: 409, code: "exists", message: "Something with this name is already there"))
        #expect(await m.openDay(DiaryDay(month: DiaryMonth(year: 2026, month: 12), day: 1)) == nil)
        #expect(m.notice == "Something with this name is already there")
        #expect(!m.openingDay)
    }

    @Test func aDiaryAllowsWhatHearthAllows() {
        let (m, _) = model()
        // First of the notebooks, holding only its days, never moved, and
        // no place for another.
        #expect(m.orderedBooks.map(\.id) == [7, 1])
        #expect(m.actions(notebook: 7) == FolderActions(rename: true, delete: true))
        #expect(m.places(for: NoteFolder(kind: .notebook, id: 1, name: "Personal")).map(\.after) == [0])
        #expect(!m.canMakeDiary)
        #expect(m.place(of: dayRow("d", "2026-12-24", nil)) == "Diary")

        let (shared, _) = model(own: false)
        shared.show(.section(71))
        #expect(!shared.diary.canEdit)
        #expect(shared.canMakeDiary, "one of one's own is still offered")
        #expect(shared.orderedBooks.map(\.id) == [1, 7])
        #expect(shared.actions(notebook: 7) == FolderActions(delete: true, leave: true))
    }

    @Test func aDiaryJustMadeIsShown() async {
        let core = FakeCore()
        let m = NotesModel(core: core)
        core.noteBooks = [NoteBookInfo(id: 50, name: "Diary", color: "", shared: false, canEdit: true,
                                       sections: [NoteSectionInfo(id: 71, name: "Days", color: "")], diary: true)]
        #expect(await m.createNotebook("Diary", diary: true) == .section(71))
        #expect(core.calls == ["diary new Diary"])
        #expect(m.toShow == .section(71))
    }

    /// A day's page is headed by its written date, and its title is not
    /// typed over; any other page keeps its title.
    @Test func aDaysPageIsHeadedByItsDate() throws {
        let (m, core) = model()
        core.noteRows[.section(71)] = core.diaryPages.values.flatMap { $0 } + core.diaryOthers
        core.noteEditors = ["d24": FakeNoteEditor(id: "d24", title: "2026-12-24", lines: []), "crew": FakeNoteEditor(id: "crew", title: "Crew", lines: [])]
        let day = try m.open("d24")
        #expect(day.firstLine == "Thursday, December 24, 2026")
        day.setTitle("Something else")
        #expect(day.title == "2026-12-24")
        let crew = try m.open("crew")
        #expect(crew.heading == nil)
        #expect(crew.firstLine == "Crew")
    }
}
