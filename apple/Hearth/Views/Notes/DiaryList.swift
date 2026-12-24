// A diary in Notes' list, as the web lays it out: a month's calendar with
// Today beside its name, the days written so far folded by month and year,
// then the pages that are no day's. Drawn inside NotesList's own List, with
// its rows.

import HearthCore
import HearthKit
import SwiftUI

/// The diary's sections of the list. `open` opens a page, `row` draws one.
struct DiaryList<Row: View>: View {
    let notes: NotesModel
    /// The open page on iPad and the Mac.
    let selected: String?
    let open: (_ id: String) -> Void
    @ViewBuilder let row: (NoteRow) -> Row
    @Environment(\.colours) private var colours

    private var diary: DiaryModel { notes.diary }
    private var calendar: DiaryCalendar { DiaryCalendar(locale: notes.format.locale) }

    var body: some View {
        Section {
            DiaryMonthView(diary: diary, calendar: calendar, selected: diary.day(of: selected), busy: notes.openingDay,
                           today: { opened { await notes.openToday() } }, open: { day in opened { await notes.openDay(day) } })
                .listRowBackground(Color(NotesLook.card(colours)))
                .listRowSeparator(.hidden)
                .task(id: diary.today) { await notes.nextDay() }
        }
        ForEach(folds, id: \.id) { fold in
            Section {
                if let month = fold.month, let pages = diary.pages[month] {
                    ForEach(pages, id: \.id) { row($0) }
                }
            } header: {
                FoldHead(fold: fold) {
                    if let month = fold.month { diary.toggle(month: month) } else { diary.toggle(year: fold.year) }
                }
            }
        }
        if !diary.others.isEmpty {
            Section {
                ForEach(diary.others, id: \.id) { row($0) }
            } header: {
                Text("Other Pages")
                    .font(.title3.bold())
                    .foregroundStyle(Color(colours.text))
                    .textCase(nil)
                    .padding(.leading, -4)
                    .accessibilityAddTraits(.isHeader)
                    .accessibilityIdentifier("diary.others")
            }
        }
    }

    private func opened(_ ask: @escaping () async -> String?) {
        Task { if let id = await ask() { open(id) } }
    }

    /// The headings in order: this year's months, then each other year
    /// with its months while it is unfolded.
    private var folds: [DiaryHead] {
        DiaryCalendar.folds(diary.months, year: diary.today.month.year).flatMap { fold -> [DiaryHead] in
            switch fold {
            case .month(let m): [head(m)]
            case .year(let y, let months):
                [DiaryHead(name: String(y), days: months.reduce(0) { $0 + $1.days.count }, open: diary.years.contains(y), year: y, month: nil)]
                    + (diary.years.contains(y) ? months.map(head) : [])
            }
        }
    }

    private func head(_ m: NoteMonth) -> DiaryHead {
        let month = DiaryMonth(m.month)
        return DiaryHead(name: month.map(calendar.name) ?? m.month, days: m.days.count, open: diary.pages[m.month] != nil,
                         year: month?.year ?? 0, month: m.month)
    }
}

/// A heading that folds: a month, or a year (no month).
private struct DiaryHead {
    let name: String
    let days: Int
    let open: Bool
    let year: Int
    let month: String?
    var id: String { month ?? String(year) }
}

/// A fold's heading: its name, how many days it holds, and which way it
/// folds.
private struct FoldHead: View {
    let fold: DiaryHead
    let toggle: () -> Void
    @Environment(\.colours) private var colours

    var body: some View {
        Button(action: toggle) {
            HStack(spacing: 8) {
                Text(fold.name).font(.title3.bold()).foregroundStyle(Color(colours.text))
                Spacer()
                Text("\(fold.days)").font(.body).foregroundStyle(Color(colours.muted))
                HearthIcon(name: fold.open ? "ic_chevron_up" : "ic_chevron_down", size: 18).foregroundStyle(Color(colours.muted))
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .textCase(nil)
        .padding(.horizontal, -4)
        .accessibilityAddTraits(.isHeader)
        .accessibilityValue(fold.open ? "Expanded" : "Collapsed")
        .accessibilityIdentifier("diary.fold.\(fold.id)")
    }
}

/// A month's days: today ringed, the open page's day filled, a mark under
/// each day that has a page. In a diary one may only read, there is no
/// Today and the days without a page do nothing.
private struct DiaryMonthView: View {
    let diary: DiaryModel
    let calendar: DiaryCalendar
    let selected: DiaryDay?
    let busy: Bool
    let today: () -> Void
    let open: (DiaryDay) -> Void
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let written = diary.written(diary.shown)
        VStack(spacing: 6) {
            head
            VStack(spacing: 6) {
                HStack(spacing: 0) {
                    ForEach(Array(calendar.weekdays.enumerated()), id: \.offset) { _, d in
                        Text(d.short)
                            .font(.caption)
                            .foregroundStyle(Color(colours.muted))
                            .lineLimit(1)
                            .minimumScaleFactor(0.5)
                            .frame(maxWidth: .infinity)
                            .accessibilityLabel(d.full)
                    }
                }
                ForEach(Array(calendar.weeks(diary.shown).enumerated()), id: \.offset) { _, week in
                    HStack(spacing: 0) {
                        ForEach(Array(week.enumerated()), id: \.offset) { _, day in
                            if let day {
                                cell(day, written: written.contains(day.day))
                            } else {
                                Color.clear.frame(maxWidth: .infinity, maxHeight: 1)
                            }
                        }
                    }
                }
            }
            // Seven days side by side: any larger, and the numbers run
            // together. Each day's own name is still read out.
            .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        }
        .padding(.vertical, 6)
        // Another page's day opened: the calendar turns to it.
        .onChange(of: selected, initial: true) { if let selected { diary.turn(to: selected) } }
        // A container: the days keep their own names.
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("diary.calendar")
    }

    /// The month's name, its arrows and Today; Today below them at the
    /// accessibility text sizes.
    private var head: some View {
        let layout = typeSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading)) : AnyLayout(HStackLayout())
        return layout {
            HStack(spacing: 4) {
                Text(calendar.name(diary.shown))
                    .font(.headline)
                    .foregroundStyle(Color(colours.text))
                    .accessibilityIdentifier("diary.month")
                Spacer(minLength: 0)
                arrow("ic_chevron_left", "Previous Month", "diary.previous", by: -1)
                arrow("ic_chevron_right", "Next Month", "diary.next", by: 1)
            }
            if diary.canEdit {
                Button(action: today) { Text("Today").lineLimit(1).fixedSize() }
                    .buttonStyle(.borderedProminent)
                    .disabled(busy)
                    .accessibilityIdentifier("diary.today")
            }
        }
    }

    private func arrow(_ icon: String, _ label: String, _ id: String, by n: Int) -> some View {
        Button { diary.turn(n) } label: {
            HearthIcon(name: icon, size: 20)
                .foregroundStyle(Color(colours.accent))
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        // Each of a list row's buttons takes its own taps.
        .buttonStyle(.borderless)
        .accessibilityLabel(label)
        .accessibilityIdentifier(id)
    }

    private func cell(_ day: DiaryDay, written: Bool) -> some View {
        let isOpen = day == selected, isToday = day == diary.today
        let enabled = written || diary.canEdit
        let ink = isOpen ? colours.accentSoftText : isToday ? colours.accent : colours.text
        return Button { open(day) } label: {
            VStack(spacing: 2) {
                Text("\(day.day)")
                    .font(.body)
                    .lineLimit(1)
                    .minimumScaleFactor(0.5)
                    .foregroundStyle(Color(ink))
                // Kept on days without a page too, so the numbers stay in
                // line.
                Circle()
                    .fill(Color(isOpen ? colours.accentSoftText : colours.accent))
                    .frame(width: 5, height: 5)
                    .opacity(written ? 1 : 0)
            }
            .frame(maxWidth: .infinity, minHeight: 44)
            .background { if isOpen { Circle().fill(Color(colours.accentSoft)) } }
            .overlay { if isToday { Circle().strokeBorder(Color(colours.accent), lineWidth: 1.5) } }
            .opacity(enabled ? 1 : 0.38)
            .contentShape(Rectangle())
        }
        .buttonStyle(.borderless)
        .disabled(!enabled || busy)
        .accessibilityLabel(calendar.written(day))
        .accessibilityValue(written ? "Has a Page" : "")
        .accessibilityAddTraits(isOpen ? .isSelected : [])
        .accessibilityIdentifier("diary.day.\(day)")
    }
}
