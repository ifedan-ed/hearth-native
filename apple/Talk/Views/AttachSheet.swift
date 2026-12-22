// The attach sheet (direction B): a strip of recent photos to pick from
// (numbered in the order tapped, sent with Send at the foot), then Camera, Photo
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
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var attach = AttachModel()
    @State private var thumbnails: [String: Image] = [:]
    @State private var library: [PhotosPickerItem] = []
    @State private var importing = false
    @State private var sending = false
    @ScaledMetric(relativeTo: .body) private var scaled: CGFloat = 118
    /// The recent photos grow with the text up to 1.3 times.
    private var tile: CGFloat { min(scaled, 118 * 1.3) }

    /// What the sheet holds, as laid out at this text size.
    @State private var height: CGFloat = 300

    /// As tall as what it holds: a fixed height, with Send laid over the
    /// top edge, cut the button in half. What is taller than the screen
    /// (the largest text on a small phone) scrolls, with Send in view.
    var body: some View {
        ScrollView {
            choices.onGeometryChange(for: CGFloat.self, of: { $0.size.height }) { height = $0 }
        }
        .scrollBounceBehavior(.basedOnSize)
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if attach.canSend {
                Button { Task { await sendChosen() } } label: {
                    Text("Send").font(.body.weight(.semibold)).frame(maxWidth: .infinity)
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
                .disabled(sending)
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
                .onGeometryChange(for: CGFloat.self, of: { $0.size.height }) { foot = $0 }
                .accessibilityIdentifier("attach.send")
            }
        }
        .presentationDetents([.height(height + (attach.canSend ? foot : 0))])
        .presentationDragIndicator(.visible)
        .animation(.default, value: attach.canSend)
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

    /// Send's own height, once shown.
    @State private var foot: CGFloat = 76

    private var choices: some View {
        VStack(spacing: 22) {
            strip
            // Side by side, their icons in line; at the accessibility sizes
            // one under another, where the labels have a line to stand on.
            let row = typeSize.isAccessibilitySize ? AnyLayout(VStackLayout(spacing: 12)) : AnyLayout(HStackLayout(alignment: .top, spacing: 0))
            row {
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
        // Clear of the drag indicator above.
        .padding(.top, 30)
        .padding(.bottom, 16)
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
            // The circle's size is the photo's affair and not the text's.
            if let number { Text("\(number)").font(.system(size: 12, weight: .semibold)).foregroundStyle(.white) }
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
/// tint with its label under it, or beside it at the accessibility sizes.
struct RoundChoice: View {
    let title: String
    let icon: String
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        let layout = typeSize.isAccessibilitySize ? AnyLayout(HStackLayout(spacing: 16)) : AnyLayout(VStackLayout(spacing: 8))
        layout {
            HearthIcon(name: icon, size: 28)
                .foregroundStyle(Color(colours.accent))
                .frame(width: 64, height: 64)
                .background(Color(colours.accent).opacity(0.12), in: Circle())
            Text(title).font(.footnote.weight(.medium)).foregroundStyle(.primary)
        }
        .frame(maxWidth: .infinity, alignment: typeSize.isAccessibilitySize ? .leading : .center)
        .contentShape(Rectangle())
    }
}
