// The attach sheet (direction B): a strip of recent photos to pick from
// (numbered in the order tapped, sent with Send), then Camera, Photo
// library and Files as large soft round buttons. Nothing else (Maintainer,
// 2026-12-02). Files is the system's picker, where Hearth is one of the
// places (its File Provider).

import HearthKit
import PhotosUI
import SwiftUI
import TalkKit
import UniformTypeIdentifiers

struct AttachSheet: View {
    let chat: ChatModel
    /// Camera was tapped: the sheet closes and the camera opens.
    let camera: () -> Void
    @Environment(\.colours) private var colours
    @Environment(\.dismiss) private var dismiss
    @Environment(\.photoSource) private var photos
    @State private var attach = AttachModel()
    @State private var thumbnails: [String: Image] = [:]
    @State private var library: [PhotosPickerItem] = []
    @State private var importing = false
    @State private var sending = false
    @ScaledMetric(relativeTo: .body) private var scaled: CGFloat = 118
    /// The recent photos grow with the text up to 1.3 times.
    private var tile: CGFloat { min(scaled, 118 * 1.3) }

    var body: some View {
        VStack(spacing: 22) {
            strip
            HStack(spacing: 0) {
                choice("Camera", icon: "ic_camera", id: "attach.camera", action: camera)
                PhotosPicker(selection: $library, maxSelectionCount: AttachModel.limit, matching: .any(of: [.images, .videos])) {
                    RoundChoice(title: "Photo library", icon: "ic_image")
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("attach.library")
                choice("Files", icon: "ic_folder", id: "attach.files") { importing = true }
            }
            .padding(.horizontal, 24)
        }
        .padding(.top, 26)
        .frame(maxHeight: .infinity, alignment: .top)
        .overlay(alignment: .topTrailing) {
            if attach.canSend {
                Button("Send") { Task { await sendChosen() } }
                    .buttonStyle(.borderedProminent)
                    .disabled(sending)
                    .padding(.trailing, 16)
                    .padding(.top, -14)
                    .accessibilityIdentifier("attach.send")
            }
        }
        .task {
            let ids = await photos.recent(limit: 20)
            attach.show(recent: ids)
            for id in ids { thumbnails[id] = await photos.thumbnail(id, side: tile * 2) }
        }
        .onChange(of: library) { Task { await sendLibrary() } }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
            guard case .success(let urls) = result else { return }
            for url in urls { sendFile(url) }
            dismiss()
        }
    }

    // MARK: The strip

    private var strip: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 6) {
                ForEach(attach.recent, id: \.self) { id in
                    Button { attach.toggle(id) } label: {
                        ZStack(alignment: .topTrailing) {
                            (thumbnails[id] ?? Image(systemName: "photo"))
                                .resizable()
                                .aspectRatio(contentMode: .fill)
                                .frame(width: tile, height: tile)
                                .clipped()
                            mark(attach.number(of: id))
                                .padding(6)
                        }
                        .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("attach.recent.\(id)")
                }
            }
            .padding(.horizontal, 16)
        }
        .frame(height: tile)
        .accessibilityIdentifier("attach.recent")
    }

    /// The check on a photo: an empty ring, or the number in the accent.
    private func mark(_ number: Int?) -> some View {
        ZStack {
            Circle().fill(number == nil ? AnyShapeStyle(Color.black.opacity(0.12)) : AnyShapeStyle(Color(colours.accent)))
            Circle().stroke(.white, lineWidth: 1.5)
            if let number { Text("\(number)").font(.caption.weight(.semibold)).foregroundStyle(.white) }
        }
        .frame(width: 24, height: 24)
        .shadow(color: .black.opacity(0.3), radius: 1)
    }

    // MARK: The three choices

    private func choice(_ title: String, icon: String, id: String, action: @escaping () -> Void) -> some View {
        Button(action: action) { RoundChoice(title: title, icon: icon) }
            .buttonStyle(.plain)
            .accessibilityIdentifier(id)
    }

    // MARK: Sending

    private func sendChosen() async {
        sending = true
        for id in attach.chosen {
            if let file = await photos.export(id) {
                chat.sendFile(path: file.path, mime: file.mime, name: file.name, width: file.width, height: file.height)
            }
        }
        attach.clear()
        dismiss()
    }

    private func sendLibrary() async {
        for item in library {
            if let file = await PickedFile.from(item) {
                chat.sendFile(path: file.path, mime: file.mime, name: file.name, width: file.width, height: file.height)
            }
        }
        library = []
        dismiss()
    }

    private func sendFile(_ url: URL) {
        guard let file = PickedFile.copy(url) else { return }
        chat.sendFile(path: file.path, mime: file.mime, name: file.name, width: file.width, height: file.height)
    }
}

/// One of the three choices: a large soft round button in the accent's
/// tint with its label under it.
struct RoundChoice: View {
    let title: String
    let icon: String
    @Environment(\.colours) private var colours

    var body: some View {
        VStack(spacing: 8) {
            HearthIcon(name: icon, size: 28)
                .foregroundStyle(Color(colours.accent))
                .frame(width: 64, height: 64)
                .background(Color(colours.accent).opacity(0.12), in: Circle())
            Text(title).font(.footnote.weight(.medium)).foregroundStyle(.primary)
        }
        .frame(maxWidth: .infinity)
        .contentShape(Rectangle())
    }
}
