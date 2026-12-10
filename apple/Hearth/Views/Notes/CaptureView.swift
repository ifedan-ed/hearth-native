// Quick capture (New's, and the share sheet's): words or a link, photos, a
// photo taken now, a voice note with the system's on-device transcription.
// Save hands the draft on; it becomes a page in Quick Notes at once, the
// rest following once Hearth has it (NotesModel.capture, the core's
// notes_capture). Compiled into the app and the share extension.

import AVFoundation
import HearthKit
import ImageIO
import PhotosUI
import Speech
import SwiftUI

/// The capture sheet. `full`: the app's, with the camera and recording
/// (the share sheet's has neither). `principal`: what the bar shows in
/// place of the title (the share sheet's choice of Files or Note).
struct CaptureView: View {
    let full: Bool
    let principal: AnyView?
    let save: (NoteCapture) -> Void
    let cancel: () -> Void
    @State private var draft: NoteCapture
    @State private var photos: [PhotosPickerItem] = []
    @State private var camera = false
    @State private var voice = VoiceNote()
    @FocusState private var typing: Bool

    init(_ draft: NoteCapture = NoteCapture(), full: Bool, principal: AnyView? = nil,
         save: @escaping (NoteCapture) -> Void, cancel: @escaping () -> Void) {
        _draft = State(initialValue: draft)
        self.full = full
        self.principal = principal
        self.save = save
        self.cancel = cancel
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Text or link", text: $draft.text, axis: .vertical)
                        .lineLimit(3...12)
                        .focused($typing)
                        .accessibilityIdentifier("capture.text")
                    ForEach(draft.links, id: \.self) { link in
                        Text(link).foregroundStyle(.tint).lineLimit(1).truncationMode(.middle)
                    }
                }
                if !draft.pictures.isEmpty {
                    Section {
                        ScrollView(.horizontal) {
                            HStack(spacing: 8) {
                                ForEach(draft.pictures, id: \.self) { picture in thumb(picture) }
                            }
                        }
                        .scrollIndicators(.hidden)
                    }
                }
                if voice.recording || draft.voice != nil {
                    Section { voiceRow }
                }
            }
            // On the form itself: given to the view the inset makes, the
            // identifier would also name every control of the tool bar
            // (an identifier on a plain container passes to its children),
            // and the tools could not be found by their own.
            .accessibilityIdentifier("capture.sheet")
            // The tools ride on the sheet's bottom edge, so the keyboard
            // lifts them with it: at the largest text sizes a row inside
            // the form lay under the keyboard until scrolled to.
            .safeAreaInset(edge: .bottom, spacing: 0) {
                VStack(spacing: 0) {
                    Divider()
                    tools.padding(.horizontal, 20).padding(.vertical, 10)
                }
                .background(.bar)
            }
            .navigationTitle(principal == nil ? "Quick capture" : "")
            #if os(iOS)
            .navigationBarTitleDisplayMode(.inline)
            #endif
            .toolbar {
                if let principal {
                    ToolbarItem(placement: .principal) { principal }
                }
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { discard(); cancel() }.accessibilityIdentifier("capture.cancel")
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save") { finish() }
                        .disabled(draft.isEmpty || voice.recording)
                        .accessibilityIdentifier("capture.save")
                }
            }
            .onChange(of: photos) {
                let items = photos
                photos = []
                Task { for item in items { if let f = await Self.kept(item) { draft.pictures.append(f) } } }
            }
            #if os(iOS)
            .fullScreenCover(isPresented: $camera) {
                CameraPicker(photosOnly: true) { draft.pictures.append($0) }.ignoresSafeArea()
            }
            #endif
            .onAppear { if draft.text.isEmpty && draft.pictures.isEmpty { typing = true } }
        }
    }

    /// Photos, the camera, Record.
    private var tools: some View {
        HStack(spacing: 20) {
            PhotosPicker(selection: $photos, maxSelectionCount: 20, matching: .images) {
                Image("ic_image_add").accessibilityLabel("Photos")
            }
            .accessibilityIdentifier("capture.photos")
            #if HEARTH_TEST_SEAMS
            // The UI tests' stand-in for the photo picker (which a test
            // cannot drive), as New's test file is.
            if ProcessInfo.processInfo.environment["HEARTH_TEST_UPLOAD"] == "1" {
                Button("Test picture") { if let f = Self.testPicture() { draft.pictures.append(f) } }
                    .accessibilityIdentifier("capture.testpicture")
            }
            #endif
            #if os(iOS)
            if full && UIImagePickerController.isSourceTypeAvailable(.camera) {
                Button { camera = true } label: { Image("ic_camera").accessibilityLabel("Take photo") }
                    .accessibilityIdentifier("capture.camera")
            }
            #endif
            if full && !voice.recording && draft.voice == nil {
                Button { Task { await voice.start() } } label: { Image("ic_mic").accessibilityLabel("Record") }
                    .accessibilityIdentifier("capture.record")
            }
            Spacer()
        }
        .buttonStyle(.borderless)
        .font(.title3)
    }

    /// The recording: its time while it runs (Stop), then the voice note
    /// with its words (Remove).
    @ViewBuilder private var voiceRow: some View {
        if voice.recording {
            HStack {
                Circle().fill(.red).frame(width: 10, height: 10)
                TimelineView(.periodic(from: .now, by: 1)) { _ in
                    Text(Duration.seconds(voice.elapsed).formatted(.time(pattern: .minuteSecond))).monospacedDigit()
                }
                .accessibilityIdentifier("capture.timer")
                Spacer()
                Button { stopRecording() } label: { Label { Text("Stop") } icon: { Image("ic_stop") } }
                    .buttonStyle(.borderless)
                    .accessibilityIdentifier("capture.stop")
            }
        } else if draft.voice != nil {
            HStack(alignment: .top) {
                Image("ic_mic").foregroundStyle(.tint)
                VStack(alignment: .leading, spacing: 4) {
                    Text("Voice note")
                    if voice.transcribing {
                        ProgressView().controlSize(.small)
                    } else if !draft.transcript.isEmpty {
                        Text(draft.transcript).font(.callout).foregroundStyle(.secondary).lineLimit(4)
                    }
                }
                Spacer()
                Button {
                    if let v = draft.voice { try? FileManager.default.removeItem(at: v) }
                    draft.voice = nil
                    draft.transcript = ""
                } label: { Image("ic_delete").accessibilityLabel("Remove") }
                    .buttonStyle(.borderless)
                    .accessibilityIdentifier("capture.voice.remove")
            }
            .accessibilityIdentifier("capture.voice")
        }
    }

    private func thumb(_ picture: URL) -> some View {
        ZStack(alignment: .topTrailing) {
            PictureThumb(url: picture, side: 84, corner: 8)
            Button {
                draft.pictures.removeAll { $0 == picture }
                try? FileManager.default.removeItem(at: picture)
            } label: {
                Image("ic_close").padding(4).background(.black.opacity(0.55), in: Circle()).foregroundStyle(.white)
            }
            .buttonStyle(.plain)
            .padding(4)
            .accessibilityLabel("Remove")
        }
        .accessibilityIdentifier("capture.picture")
    }

    /// The recording stopped, then transcribed on the device behind (the
    /// words fill in while the sheet stays usable).
    private func stopRecording() {
        guard let file = voice.stop() else { return }
        draft.voice = file
        draft.transcript = ""
        Task {
            let words = await voice.transcribe(file)
            if draft.voice == file { draft.transcript = words }
        }
    }

    private func finish() {
        var d = draft
        d.text = d.text.trimmingCharacters(in: .whitespacesAndNewlines)
        save(d)
    }

    /// The files gathered go with a cancelled sheet.
    private func discard() {
        voice.discard()
        for f in draft.pictures + [draft.voice].compactMap({ $0 }) { try? FileManager.default.removeItem(at: f) }
    }

    /// A picked photo as a file of its own.
    private static func kept(_ item: PhotosPickerItem) async -> URL? {
        guard let data = try? await item.loadTransferable(type: Data.self) else { return nil }
        let ext = item.supportedContentTypes.first?.preferredFilenameExtension ?? "jpg"
        let file = CaptureFiles.folder().appendingPathComponent("Photo.\(ext)")
        return (try? data.write(to: file)) == nil ? nil : file
    }

    #if HEARTH_TEST_SEAMS
    /// A small photo for the UI tests.
    private static func testPicture() -> URL? {
        #if os(iOS)
        let size = CGSize(width: 320, height: 240)
        let data = UIGraphicsImageRenderer(size: size).jpegData(withCompressionQuality: 0.85) { ctx in
            UIColor(red: 0.77, green: 0.55, blue: 0.35, alpha: 1).setFill()
            ctx.fill(CGRect(origin: .zero, size: size))
        }
        let file = CaptureFiles.folder().appendingPathComponent("Hall cupboard.jpg")
        return (try? data.write(to: file)) == nil ? nil : file
        #else
        return nil
        #endif
    }
    #endif
}

/// A picture's small copy, drawn from its file by ImageIO at the size
/// shown: the full picture is never decoded (a 12-megapixel photo takes
/// about 48 MB decoded, and a share extension has little more than 100 MB
/// in all; full-size previews of two shared photos were enough to end it).
struct PictureThumb: View {
    let url: URL
    let side: CGFloat
    let corner: CGFloat
    @Environment(\.displayScale) private var scale
    @State private var image: CGImage?

    var body: some View {
        ZStack {
            Color.secondary.opacity(0.15)
            if let image {
                Image(decorative: image, scale: scale).resizable().scaledToFill()
            }
        }
        .frame(width: side, height: side)
        .clipShape(RoundedRectangle(cornerRadius: corner))
        .task(id: url) {
            let px = Int(side * scale)
            let url = url
            image = await Task.detached(priority: .userInitiated) { Self.thumbnail(url, px: px) }.value
        }
    }

    /// The picture at most `px` on its longer side, turned as it was taken.
    nonisolated static func thumbnail(_ url: URL, px: Int) -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary) else {
            return nil
        }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true,
            kCGImageSourceThumbnailMaxPixelSize: px,
        ]
        return CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary)
    }
}

/// Where a capture's files wait until the core takes them.
enum CaptureFiles {
    /// A new folder of its own (a photo's or a recording's).
    static func folder() -> URL {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("capture/\(UUID().uuidString)", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir
    }
}

/// A voice note: the microphone recorded (AAC in an .m4a), then the
/// system's speech recognition over the file, on the device only (the
/// words never leave it; a device without on-device recognition keeps the
/// recording without words).
@MainActor
@Observable
final class VoiceNote {
    private(set) var recording = false
    private(set) var transcribing = false
    @ObservationIgnored private var recorder: AVAudioRecorder?
    @ObservationIgnored private var started = Date()

    /// Seconds since the recording started.
    var elapsed: Int { recording ? Int(Date().timeIntervalSince(started)) : 0 }

    /// Starts recording, once the microphone is allowed.
    func start() async {
        guard await AVAudioApplication.requestRecordPermission() else { return }
        #if os(iOS)
        try? AVAudioSession.sharedInstance().setCategory(.record, mode: .spokenAudio)
        try? AVAudioSession.sharedInstance().setActive(true)
        #endif
        let file = CaptureFiles.folder().appendingPathComponent("Voice note.m4a")
        let settings: [String: Any] = [AVFormatIDKey: kAudioFormatMPEG4AAC, AVSampleRateKey: 44_100,
                                       AVNumberOfChannelsKey: 1, AVEncoderAudioQualityKey: AVAudioQuality.high.rawValue]
        guard let r = try? AVAudioRecorder(url: file, settings: settings), r.record() else { return }
        recorder = r
        started = Date()
        recording = true
    }

    /// Stops; answers the recording.
    func stop() -> URL? {
        guard let r = recorder else { return nil }
        r.stop()
        recorder = nil
        recording = false
        #if os(iOS)
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
        #endif
        return r.url
    }

    /// Stops and throws the recording away.
    func discard() {
        if let f = stop() { try? FileManager.default.removeItem(at: f) }
    }

    /// The recording's words, recognised on the device ("" where it
    /// cannot, or is not allowed to).
    func transcribe(_ file: URL) async -> String {
        transcribing = true
        defer { transcribing = false }
        let allowed = await withCheckedContinuation { done in
            SFSpeechRecognizer.requestAuthorization { done.resume(returning: $0 == .authorized) }
        }
        guard allowed, let recogniser = SFSpeechRecognizer(), recogniser.supportsOnDeviceRecognition else { return "" }
        let request = SFSpeechURLRecognitionRequest(url: file)
        request.requiresOnDeviceRecognition = true
        request.shouldReportPartialResults = false
        request.addsPunctuation = true
        /// Answered once: the recogniser may call again after its final
        /// result (its handler runs on one queue).
        final class Once: @unchecked Sendable { var answered = false }
        return await withCheckedContinuation { done in
            let once = Once()
            recogniser.recognitionTask(with: request) { result, error in
                guard !once.answered else { return }
                if let result, result.isFinal {
                    once.answered = true
                    done.resume(returning: result.bestTranscription.formattedString)
                } else if error != nil {
                    once.answered = true
                    done.resume(returning: "")
                }
            }
        }
    }
}
