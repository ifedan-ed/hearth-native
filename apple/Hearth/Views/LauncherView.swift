// The launcher: the account's apps, in Hearth's order.

import HearthCore
import HearthKit
import SwiftUI

struct LauncherGrid: View {
    @Environment(AppModel.self) private var app
    let account: Account
    /// A native app was chosen.
    let opened: (AppDestination) -> Void
    @Environment(\.colours) private var colours
    @ScaledMetric private var tile: CGFloat = 56

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: tile + 40), spacing: 16)], spacing: 20) {
            // Apps not native yet open as web screens, signed in with the
            // core's one-time web ticket.
            ForEach(Launcher.items(for: account)) { item in
                Button { open(item.destination) } label: {
                    VStack(spacing: 6) {
                        Image(systemName: Self.symbol(item.id))
                            .font(.title2)
                            .foregroundStyle(.tint)
                            .frame(width: tile, height: tile)
                            .background(Color(colours.surface), in: RoundedRectangle(cornerRadius: 12))
                            .overlay(RoundedRectangle(cornerRadius: 12).stroke(Color(colours.border)))
                        Text(item.name)
                            .font(.footnote)
                            .foregroundStyle(Color(colours.text))
                            .lineLimit(1)
                    }
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("app.\(item.id)")
            }
        }
    }

    private func open(_ destination: AppDestination) {
        opened(destination)
        if case .web(let path) = destination {
            Task { await app.openWeb(path) }
        }
    }

    /// The app's symbol by Hearth's id.
    static func symbol(_ id: String) -> String {
        switch id {
        case "files": "folder"
        case "photos": "photo.on.rectangle"
        case "mail": "envelope"
        case "calendar": "calendar"
        case "contacts": "person.2"
        case "notes": "note.text"
        case "office": "doc.richtext"
        case "talk": "bubble.left.and.bubble.right"
        case "tasks": "checklist"
        case "spaces": "building.2"
        default: "app"
        }
    }
}
