// The composer's additions over the sample chats (FakeTalk) and the
// core's own functions: the picker's tabs and sends, /xkcd in the draft,
// the Format marks and formatted pastes, the voice note's slide to lock
// or discard, voice notes' words, and the caller's ringback.

import Foundation
import HearthCore
import Testing
@testable import HearthKit
@testable import TalkKit

@MainActor
struct PickerModelTests {
    @Test func theStickersTabListsPacksSearchesAndSends() async {
        let talk = samples()
        let picker = PickerModel(talk: talk, roomId: 5, pause: .zero)
        await picker.load()
        #expect(picker.picker?.packs.map(\.title) == ["Sunny days", "Team"])
        #expect(picker.tabs == [.stickers, .gifs, .xkcd])
        #expect(picker.found == nil, "nothing typed: the packs show")
        picker.query = "heart"
        #expect(picker.found?.map(\.stickerId) == [303], "by the emoji's name")
        picker.query = "team"
        #expect(picker.found?.map(\.stickerId) == [9], "by the pack's title")
        picker.query = ""
        let wave = picker.picker!.packs[0].stickers[1]
        #expect(wave.animated)
        #expect(await picker.send(wave))
        let sent = try! talk.messages(roomId: 5, beforeSeq: nil, limit: 100).last!
        guard case .sticker(let media) = sent.body else { Issue.record("a sticker: \(sent.body)"); return }
        #expect(media.name == "sticker_wave.webp")
        await picker.load()
        #expect(picker.picker?.recent.map(\.stickerId) == [302])
    }

    @Test func gifsAreSearchedAsTypedAndSentByGiphysAddress() async {
        let talk = samples()
        let picker = PickerModel(talk: talk, roomId: 5, tab: .gifs, pause: .zero)
        await picker.load()
        #expect(picker.gifs?.count == 2, "trending for no words")
        picker.query = "ball"
        await picker.settled()
        #expect(picker.gifs?.map(\.id) == ["sample-ball"])
        #expect(await picker.send(picker.gifs![0]))
        let sent = try! talk.messages(roomId: 5, beforeSeq: nil, limit: 100).last!
        #expect(sent.body == .gif(url: "https://media.giphy.com/media/sample-ball/200.webp", width: 270, height: 200,
                                  title: "Bouncing ball"))
    }

    @Test func xkcdFindsByNumberOrWords() async {
        let talk = samples()
        let picker = PickerModel(talk: talk, roomId: 5, tab: .xkcd, query: "2", pause: .zero)
        await picker.load()
        #expect(picker.comics.map(\.num) == [2])
        picker.query = "sample"
        await picker.settled()
        #expect(picker.comics.map(\.num) == [1, 2])
        #expect(await picker.send(picker.comics[0]))
        let sent = try! talk.messages(roomId: 5, beforeSeq: nil, limit: 100).last!
        guard case .xkcd(_, let num, let title, _) = sent.body else { Issue.record("a comic"); return }
        #expect(num == 1 && title == "Sample comic")
    }

    @Test func slashXkcdInTheDraftOpensTheComics() {
        #expect(SlashXkcd.query("/xkcd 927") == "927")
        #expect(SlashXkcd.query("  /XKCD standards ") == "standards")
        #expect(SlashXkcd.query("/xkcd") == "")
        #expect(SlashXkcd.query("/xkcdx") == nil)
        #expect(SlashXkcd.query("see /xkcd 1") == nil)
    }
}

@MainActor
struct FormattingTests {
    @Test func formatMarksGoIntoTheDraftAtTheSelection() {
        let chat = ChatModel(talk: samples(), roomId: 5, time: talkTime, now: { talkNow })
        chat.draft = "see you at ten"
        let sel = chat.format(.bold, selection: 11..<14)
        #expect(chat.draft == "see you at **ten**" && sel == 13..<16)
        _ = chat.format(.bold, selection: sel)
        #expect(chat.draft == "see you at ten", "pressed again: off")
        _ = chat.format(.quote, selection: 0..<0)
        #expect(chat.draft == "> see you at ten")
        chat.draft = ""
        let caret = chat.format(.link, selection: 0..<0)
        #expect(chat.draft == "[](https://)" && caret == 1..<1)
    }

    @Test func indicesAndUnitsAgree() {
        let text = "😀 hi"
        let r = Drafts.indices(3..<5, in: text)
        #expect(String(text[r]) == "hi")
        #expect(Drafts.units(r, in: text) == 3..<5)
    }

    @Test func formattedPastesBecomeMarkdown() {
        #expect(Drafts.pasted(text: "Meet at ten", html: "<p>Meet <b>at ten</b></p>") == "Meet **at ten**")
        #expect(Drafts.pasted(text: "plain", html: "") == nil)
    }
}

struct VoiceSlideTests {
    @Test func upLocksLeftDiscardsElseSends() {
        #expect(VoiceSlide.of(dx: 0, dy: 0) == .holding)
        #expect(VoiceSlide.of(dx: -30, dy: -69) == .holding)
        #expect(VoiceSlide.of(dx: -30, dy: -70) == .locked)
        #expect(VoiceSlide.of(dx: -100, dy: -80) == .locked, "up wins")
        #expect(VoiceSlide.of(dx: -80, dy: -10) == .discarding)
        #expect(VoiceSlide.of(dx: 60, dy: 40) == .holding)
    }
}

/// A recogniser that answers fixed words and counts what it heard.
final class WordsRecognizer: VoiceRecognizer, @unchecked Sendable {
    let available: Bool
    var heard: [URL] = []
    init(available: Bool = true) { self.available = available }
    func words(of file: URL) async throws -> String {
        heard.append(file)
        return "  see you at ten \n"
    }
}

/// A recogniser that answers each note it is asked about with the next
/// of its answers, so three notes get three different words.
final class TurnsRecognizer: VoiceRecognizer, @unchecked Sendable {
    let available = true
    private var answers: [String]
    private(set) var asked = 0
    init(_ answers: [String]) { self.answers = answers }
    func words(of file: URL) async throws -> String {
        asked += 1
        return answers.removeFirst()
    }
}

@MainActor
struct VoiceWordsTests {
    /// A FakeTalk whose sample voice note is a file of its own.
    func talk() -> FakeTalk {
        let dir = FileManager.default.temporaryDirectory.appending(path: "talk-voice-\(UUID().uuidString)")
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let file = dir.appending(path: "voice.wav")
        try? Data([1, 2, 3]).write(to: file)
        return FakeTalk(now: talkNow, calendar: talkCalendar, settleAfter: nil, sample: { _ in file })
    }

    func voiceNote(_ chat: ChatModel) -> ChatMessage? {
        chat.items.lazy.compactMap { if case .message(let m) = $0, case .voice = m.message.body { m.message } else { nil } }.first
    }

    @Test func transcribeShowsTheWordsAndKeepsThemOnTheDevice() async throws {
        let talk = talk()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        let note = try #require(voiceNote(chat))
        #expect(!chat.canTranscribe(note), "no recogniser: not offered")
        chat.recognizer = WordsRecognizer(available: false)
        #expect(!chat.canTranscribe(note), "not on the device: not offered")
        let words = WordsRecognizer()
        chat.recognizer = words
        #expect(chat.canTranscribe(note))
        await chat.transcribe(note)
        #expect(chat.words[note.key] == "see you at ten")
        #expect(talk.transcript(roomId: 5, key: note.key) == "see you at ten", "kept in the device's cache")
        #expect(!chat.canTranscribe(note), "done: not offered again")
        // A new model reads the kept words without asking again.
        let again = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        #expect(again.words[note.key] == "see you at ten" && words.heard.count == 1)
    }

    /// The words recognised are part of the voice note's line (its item),
    /// with "being recognised" while it is: the column measures a line by
    /// its item, and a line whose words came later drew past its height.
    @Test func theWordsAreInTheLineSoItIsMeasuredAgain() async throws {
        let talk = talk()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        let note = try #require(voiceNote(chat))
        func line() -> MessageItem? {
            chat.items.lazy.compactMap { if case .message(let m) = $0, m.message.key == note.key { m } else { nil } }.first
        }
        #expect(line()?.transcript == nil && line()?.transcribing == false)
        let before = chat.items
        chat.recognizer = WordsRecognizer()
        let run = Task { await chat.transcribe(note) }
        await run.value
        #expect(line()?.transcript == "see you at ten" && line()?.transcribing == false)
        #expect(chat.items != before, "a changed line: measured again")
        // Read again from the store, the line keeps its words.
        chat.reload()
        #expect(line()?.transcript == "see you at ten")
    }

    /// Three voice notes in one run (Tunde's sample): each is transcribed
    /// on its own (one recognition per note, only the note asked), each
    /// line holds its own words, and "no words heard" (empty, kept for
    /// the last before) stays on its own note.
    @Test func eachNoteOfARunHasItsOwnWords() async throws {
        let talk = talk()
        let chat = ChatModel(talk: talk, roomId: 25, time: talkTime, now: { talkNow })
        func words() -> [String: String?] {
            Dictionary(uniqueKeysWithValues: chat.items.compactMap { item -> (String, String?)? in
                guard case .message(let m) = item, case .voice = m.message.body else { return nil }
                return (m.message.key, m.transcript)
            })
        }
        func note(_ key: String) throws -> ChatMessage {
            try #require(chat.items.lazy.compactMap { if case .message(let m) = $0, m.message.key == key { m.message } else { nil } }.first)
        }
        #expect(words() == ["t2": nil, "t3": nil, "t4": ""], "only the last has its kept (empty) words")
        let recognizer = TurnsRecognizer(["first note", "second note"])
        chat.recognizer = recognizer
        await chat.transcribe(try note("t3"))
        #expect(words() == ["t2": nil, "t3": "first note", "t4": ""], "only the note asked")
        await chat.transcribe(try note("t2"))
        #expect(words() == ["t2": "second note", "t3": "first note", "t4": ""])
        #expect(recognizer.asked == 2, "one recognition per note")
        #expect(!chat.canTranscribe(try note("t4")), "no words heard is that note's answer")
    }

    @Test func theSettingTranscribesByItself() async throws {
        let talk = talk()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        let note = try #require(voiceNote(chat))
        let words = WordsRecognizer()
        chat.recognizer = words
        chat.reload()
        #expect(words.heard.isEmpty, "off: nothing by itself")
        chat.transcribesByItself = true
        chat.reload()
        for _ in 0..<50 where chat.words[note.key] == nil { try await Task.sleep(for: .milliseconds(20)) }
        #expect(chat.words[note.key] == "see you at ten")
    }

    @Test func theSettingIsOffUntilTurnedOnAndKept() throws {
        let defaults = try #require(UserDefaults(suiteName: "talk-words-\(UUID().uuidString)"))
        let talk = samples()
        let app = TalkAppModel(core: FakeCore(), coreEvents: CoreEvents().stream) { _ in (talk, talk.events) }
        app.settings = defaults
        #expect(!app.transcribesVoiceNotes)
        app.transcribesVoiceNotes = true
        #expect(defaults.bool(forKey: TalkAppModel.transcribeKey))
        #expect(!app.canTranscribe, "no recogniser")
        app.recognizer = WordsRecognizer()
        #expect(app.canTranscribe)
        #expect(app.makesLinkPreviews, "previews: on until turned off")
        app.makesLinkPreviews = false
        #expect(defaults.object(forKey: TalkAppModel.previewsKey) as? Bool == false)
    }
}

@MainActor
struct RingbackTests {
    @Test func aCallStartedHereRingsUntilAnswered() async {
        let media = FakeMedia()
        let call = CallModel(talk: samples(), media: media, roomId: 5, title: "Ada", video: false)
        #expect(!call.ringing)
        await call.start()
        #expect(call.phase == .calling && call.ringing)
        media.changed?(.remote(present: true, video: false))
        #expect(!call.ringing, "answered")
        media.changed?(.remote(present: false, video: false))
        guard case .active = call.phase else { Issue.record("they left: the call stays live"); return }
        #expect(!call.ringing, "they left: it does not ring again")
        await call.hangUp()
    }

    @Test func anAnsweredCallNeverRingsHere() async {
        let call = CallModel(talk: samples(), media: FakeMedia(), roomId: 5, title: "Ada", video: false)
        await call.answer(callId: 77)
        #expect(call.phase == .calling && !call.ringing)
    }

    @Test func endOrDeclineStopsTheRing() async {
        let call = CallModel(talk: samples(), media: FakeMedia(), roomId: 5, title: "Ada", video: false)
        await call.start()
        #expect(call.ringing)
        // Declined (Hearth ends a direct chat's call): call_changed.
        await call.callChanged(callId: 905, active: false)
        #expect(call.phase == .ended && !call.ringing)
    }

    @Test func aDirectCallRingsOutAndEndsAGroupsStaysOpen() async throws {
        let direct = CallModel(talk: samples(), media: FakeMedia(), roomId: 5, title: "Ada", video: false)
        direct.ringFor = .milliseconds(50)
        direct.endsUnanswered = true
        await direct.start()
        for _ in 0..<100 where direct.phase != .ended { try await Task.sleep(for: .milliseconds(10)) }
        #expect(direct.phase == .ended && direct.error == "No answer" && !direct.ringing)

        let group = CallModel(talk: samples(), media: FakeMedia(), roomId: 1, title: "Family", video: false)
        group.ringFor = .milliseconds(50)
        await group.start()
        for _ in 0..<100 where group.ringing { try await Task.sleep(for: .milliseconds(10)) }
        #expect(!group.ringing && group.phase == .calling, "the tone stops; the call stays for whoever comes")
        await group.hangUp()
    }
}

@MainActor
struct LinkPreviewTests {
    @Test func aLinkTypedIsPreviewedAndSentWithItsCard() async throws {
        let talk = samples()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        chat.previewPause = .zero
        chat.draft = "Look at https://en.example.org/wiki/Kinder_Scout"
        await chat.previewSettled()
        #expect(chat.linkPreview?.title == "Kinder Scout")
        chat.send()
        let sent = try #require(try talk.messages(roomId: 5, beforeSeq: nil, limit: 100).last)
        #expect(sent.preview?.title == "Kinder Scout" && sent.preview?.site == "Wikipedia")
        #expect(chat.linkPreview == nil, "the draft emptied")
    }

    @Test func aDismissedPreviewOrTheSettingOffSendsWordsAlone() async throws {
        let talk = samples()
        let chat = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        chat.previewPause = .zero
        chat.draft = "https://example.com/a"
        await chat.previewSettled()
        chat.dismissPreview()
        chat.draft += " ok"
        await chat.previewSettled()
        #expect(chat.linkPreview == nil, "taken away: not made again for the same link")
        chat.send()
        #expect(try talk.messages(roomId: 5, beforeSeq: nil, limit: 100).last?.preview == nil)
        chat.makesPreviews = false
        chat.draft = "https://example.com/b"
        await chat.previewSettled()
        #expect(chat.linkPreview == nil)
    }
}

@MainActor
struct VoiceRunTests {
    @Test func backToBackNotesPlayOnUntilAnotherKind() throws {
        let talk = samples()
        let grace = ChatModel(talk: talk, roomId: 9, time: talkTime, now: { talkNow })
        let notes = grace.items.compactMap { if case .message(let m) = $0 { m.message } else { nil } }
        #expect(notes.map(\.key) == ["c9a", "c9"])
        #expect(grace.nextVoice(after: notes[0])?.key == "c9", "the next voice note plays on")
        #expect(grace.nextVoice(after: notes[1]) == nil, "the end of the chat")
        let ada = ChatModel(talk: talk, roomId: 5, time: talkTime, now: { talkNow })
        let a5 = try #require(ada.items.lazy.compactMap { if case .message(let m) = $0, m.message.key == "a5" { m.message } else { nil } }.first)
        #expect(ada.nextVoice(after: a5) == nil, "a sticker follows: the run stops")
    }

    @Test func aNoteIsMarkedPlayedAsItStarts() {
        let talk = samples()
        let grace = ChatModel(talk: talk, roomId: 9, time: talkTime, now: { talkNow })
        let first = grace.items.compactMap { if case .message(let m) = $0 { m.message } else { nil } }[0]
        #expect(!grace.played(first))
        grace.voiceStarted(first)
        #expect(grace.played(first) && grace.playingVoice == "c9a")
        grace.voiceStopped()
        #expect(grace.playingVoice == nil)
        #expect(ChatModel(talk: talk, roomId: 9, time: talkTime, now: { talkNow }).played(first), "kept")
    }
}
