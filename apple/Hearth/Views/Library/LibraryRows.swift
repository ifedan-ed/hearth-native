// The Library's pieces: a file's cover (from the core's thumbnail cache),
// its row (cover, title, author, the web's second line, a progress bar,
// the offline mark) and Continue reading's cards.

import HearthCore
import HearthKit
import SwiftUI

/// A file's cover: the book's own or a PDF's first page, at a book's
/// shape (2:3); a book icon until it is on the device or when there is
/// none.
struct BookCover: View {
    let library: LibraryModel
    let book: LibraryBook
    let width: CGFloat
    @Environment(\.displayScale) private var scale
    @Environment(\.colours) private var colours
    @State private var image: Image?

    var body: some View {
        let shape = RoundedRectangle(cornerRadius: 4, style: .continuous)
        ZStack {
            if let image {
                image.resizable().scaledToFill()
            } else {
                Color(colours.fill)
                HearthIcon(name: book.kind == .pdf ? "ic_file_pdf" : "ic_app_library", size: width * 0.4)
                    .foregroundStyle(Color(colours.muted))
            }
        }
        .frame(width: width, height: width * 1.5)
        .clipShape(shape)
        .overlay { shape.strokeBorder(Color(colours.border), lineWidth: 1 / scale) }
        .shadow(color: .black.opacity(0.12), radius: 2, y: 1)
        // A reused row draws its own file's cover, never the last one's.
        .task(id: book.fileId) {
            image = nil
            let px = UInt32((width * scale).rounded(.up))
            guard let path = await library.cover(book, px: px) else { return }
            image = Thumbnail.load(path)
        }
        .accessibilityHidden(true)
    }
}

/// How far through, as a thin bar.
struct ReadBar: View {
    let percent: Double
    @Environment(\.colours) private var colours

    var body: some View {
        GeometryReader { g in
            ZStack(alignment: .leading) {
                Capsule().fill(Color(colours.fillStrong))
                Capsule().fill(Color(colours.accent))
                    .frame(width: g.size.width * min(max(percent, 0), 100) / 100)
            }
        }
        .frame(height: 3)
        .accessibilityHidden(true)
    }
}

/// A file's row.
struct BookRow: View {
    let library: LibraryModel
    let book: LibraryBook
    let subline: String
    let offline: Bool
    @Environment(\.colours) private var colours
    @ScaledMetric(relativeTo: .body) private var coverWidth: CGFloat = 48

    var body: some View {
        HStack(alignment: .top, spacing: 14) {
            BookCover(library: library, book: book, width: min(coverWidth, 96))
            VStack(alignment: .leading, spacing: 4) {
                Text(book.title)
                    .font(.headline)
                    .foregroundStyle(Color(colours.text))
                    .lineLimit(2)
                if !book.author.isEmpty {
                    Text(book.author)
                        .font(.subheadline)
                        .foregroundStyle(Color(colours.text))
                        .lineLimit(1)
                }
                HStack(spacing: 6) {
                    if offline {
                        HearthIcon(name: "ic_on_device", size: 14)
                            .accessibilityLabel("Kept offline")
                            .accessibilityHidden(false)
                            .accessibilityIdentifier("library.row.offline")
                    }
                    Text(subline)
                        .font(.footnote)
                        .foregroundStyle(Color(colours.muted))
                        .lineLimit(2)
                }
                ReadBar(percent: book.percent)
                    .frame(maxWidth: 160)
                    .padding(.top, 2)
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, 4)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
    }
}

/// Continue reading: the latest unfinished files' covers in a row, each
/// with how far through.
struct ContinueShelf: View {
    let library: LibraryModel
    let books: [LibraryBook]
    let open: (LibraryBook) -> Void
    @Environment(\.colours) private var colours
    @ScaledMetric(relativeTo: .body) private var width: CGFloat = 104

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(alignment: .top, spacing: 16) {
                ForEach(books) { book in
                    Button { open(book) } label: { card(book) }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Continue \(book.title)")
                        .accessibilityIdentifier("library.continue.\(book.title)")
                }
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 8)
        }
    }

    private func card(_ book: LibraryBook) -> some View {
        let w = min(width, 180)
        return VStack(alignment: .leading, spacing: 6) {
            BookCover(library: library, book: book, width: w)
            Text(book.title)
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(Color(colours.text))
                .lineLimit(2)
            ReadBar(percent: book.percent)
            Text(LibraryFormat().percent(book.percent))
                .font(.caption)
                .foregroundStyle(Color(colours.muted))
        }
        .frame(width: w)
    }
}
