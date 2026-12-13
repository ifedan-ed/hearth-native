// The composer's picker sheet (the web's "GIFs and stickers"; the
// Telegram-style mockups' 07 to 09): Stickers (the packs' row with
// Recent first, recent stickers, each pack; search by emoji or word),
// GIFs (GIPHY's GIFs or stickers, searched as typed; "Powered by GIPHY"
// as GIPHY requires) and xkcd (Hearth's index by number or words). A tap
// sends, and the sheet closes.

import HearthKit
import SwiftUI
import TalkKit

struct PickerSheet: View {
    @Bindable var model: PickerModel
    let close: () -> Void
    @Environment(\.colours) private var colours
    @Environment(\.dynamicTypeSize) private var typeSize
    @ScaledMetric(relativeTo: .body) private var tileScaled: CGFloat = 72
    private var tile: CGFloat { min(tileScaled, 72 * 1.4) }
    private var accent: Color { Color(colours.accent) }

    var body: some View {
        VStack(spacing: 10) {
            Picker("Kind", selection: $model.tab) {
                ForEach(model.tabs, id: \.self) { t in
                    Text(Self.title(t)).tag(t).accessibilityIdentifier("picker.tab.\(t.rawValue)")
                }
            }
            .pickerStyle(.segmented)
            .accessibilityIdentifier("picker.tabs")
            HStack(spacing: 6) {
                HearthIcon(name: "ic_search", size: 18).foregroundStyle(.secondary)
                TextField(Self.prompt(model.tab), text: $model.query)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .accessibilityIdentifier("picker.search")
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .background(Color(.tertiarySystemFill), in: RoundedRectangle(cornerRadius: 10, style: .continuous))
            if let error = model.error {
                Text(error).font(.footnote).foregroundStyle(Color(colours.danger)).accessibilityIdentifier("picker.error")
            }
            ScrollView {
                switch model.tab {
                case .stickers: stickers
                case .gifs: gifs
                case .xkcd: comics
                }
            }
            .scrollDismissesKeyboard(.immediately)
        }
        .padding(.horizontal, 14)
        .padding(.top, 14)
        .disabled(model.busy)
        .task { await model.load() }
        // A container: its own identifier, its children keep theirs (on the
        // stack itself it replaced the search field's and the tabs').
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("picker.sheet")
    }

    private static func title(_ t: PickerTab) -> String {
        switch t {
        case .stickers: "Stickers"
        case .gifs: "GIFs"
        case .xkcd: "xkcd"
        }
    }

    private static func prompt(_ t: PickerTab) -> String {
        switch t {
        case .stickers: "Search stickers"
        case .gifs: "Search GIFs"
        case .xkcd: "Number or words"
        }
    }

    private var columns: [GridItem] { [GridItem(.adaptive(minimum: tile), spacing: 8)] }

    // MARK: Stickers

    @ViewBuilder private var stickers: some View {
        if let found = model.found {
            LazyVGrid(columns: columns, spacing: 8) { ForEach(found) { stickerTile($0) } }
                .accessibilityIdentifier("picker.found")
        } else if let p = model.picker {
            ScrollViewReader { reader in
                VStack(alignment: .leading, spacing: 10) {
                    packRow(p, reader)
                    if !p.recent.isEmpty {
                        section("Recently used", id: "recent")
                        LazyVGrid(columns: columns, spacing: 8) { ForEach(p.recent) { stickerTile($0) } }
                    }
                    ForEach(p.packs) { pack in
                        section(pack.title, id: "pack-\(pack.id)")
                        if case .fetching = pack.state { ProgressView().frame(maxWidth: .infinity) }
                        if case .failed(let why) = pack.state { Text(why).font(.footnote).foregroundStyle(.secondary) }
                        LazyVGrid(columns: columns, spacing: 8) { ForEach(pack.stickers) { stickerTile($0) } }
                    }
                }
            }
        } else {
            ProgressView().padding(.top, 30)
        }
    }

    /// The packs' row: Recent, then each pack's first sticker; a tap
    /// scrolls to it.
    private func packRow(_ p: StickerPicker, _ reader: ScrollViewProxy) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 10) {
                if !p.recent.isEmpty {
                    Button { withAnimation { reader.scrollTo("recent", anchor: .top) } } label: {
                        HearthIcon(name: "ic_clock", size: 22).foregroundStyle(accent).frame(width: 36, height: 36)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Recently used")
                    .accessibilityIdentifier("picker.recent")
                }
                ForEach(p.packs) { pack in
                    Button { withAnimation { reader.scrollTo("pack-\(pack.id)", anchor: .top) } } label: {
                        Group {
                            if let first = pack.stickers.first { StickerImage(sticker: first, still: true) } else { Color.clear }
                        }
                        .frame(width: 36, height: 36)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(pack.title)
                    .accessibilityIdentifier("picker.pack.\(pack.id)")
                }
            }
        }
    }

    private func section(_ title: String, id: String) -> some View {
        Text(title.uppercased())
            .font(.caption.weight(.semibold))
            .foregroundStyle(.secondary)
            .padding(.top, 4)
            .id(id)
    }

    private func stickerTile(_ s: PickerSticker) -> some View {
        Button { send { await model.send(s) } } label: {
            StickerImage(sticker: s, still: !s.animated).frame(width: tile, height: tile).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(s.emoji.isEmpty ? "Sticker" : s.emoji)
        .accessibilityIdentifier("picker.sticker.\(s.id)")
    }

    // MARK: GIFs

    @ViewBuilder private var gifs: some View {
        VStack(alignment: .leading, spacing: 8) {
            Picker("GIFs or stickers", selection: $model.gifKind) {
                Text("GIFs").tag(GifItem.Kind.gifs)
                Text("Stickers").tag(GifItem.Kind.stickers)
            }
            .pickerStyle(.segmented)
            .accessibilityIdentifier("picker.gifKind")
            if let items = model.gifs {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: tile * 1.5), spacing: 6)], spacing: 6) {
                    ForEach(items) { g in
                        Button { send { await model.send(g) } } label: {
                            GiphyImage(url: g.preview)
                                .frame(height: tile * 1.2)
                                .frame(maxWidth: .infinity)
                                .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(g.title.isEmpty ? "GIF" : g.title)
                        .accessibilityIdentifier("picker.gif.\(g.id)")
                    }
                }
                Text("Powered by GIPHY").font(.caption2).foregroundStyle(.secondary).frame(maxWidth: .infinity)
            } else {
                ProgressView().frame(maxWidth: .infinity).padding(.top, 30)
            }
        }
    }

    // MARK: xkcd

    private var comics: some View {
        LazyVStack(alignment: .leading, spacing: 0) {
            ForEach(model.comics) { c in
                Button { send { await model.send(c) } } label: {
                    HStack(spacing: 12) {
                        Text("#\(c.num)").font(.subheadline.monospacedDigit()).foregroundStyle(.secondary)
                        Text(c.title).foregroundStyle(.primary)
                        Spacer()
                    }
                    .padding(.vertical, 12)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("picker.comic.\(c.num)")
                Divider()
            }
        }
    }

    /// Sends, and closes the sheet when it went.
    private func send(_ work: @escaping () async -> Bool) {
        Task { if await work() { close() } }
    }
}

/// A sticker's picture (the picker's still, or the one a chat shows).
struct StickerImage: View {
    let sticker: PickerSticker
    let still: Bool
    @Environment(TalkAppModel.self) private var app
    @State private var url: URL?

    var body: some View {
        Group {
            if let url { FileImage(url: url) } else { Color.secondary.opacity(0.08) }
        }
        .task(id: sticker.id) { url = try? await app.talk?.stickerPicture(sticker, still: still) }
    }
}

/// A GIF of GIPHY's (fetched by this device, from GIPHY).
struct GiphyImage: View {
    let url: String
    @Environment(TalkAppModel.self) private var app
    @State private var file: URL?

    var body: some View {
        Group {
            if let file { FileImage(url: file, fill: true) } else { Color.secondary.opacity(0.08) }
        }
        .task(id: url) { file = try? await app.talk?.gifPicture(url: url) }
    }
}
