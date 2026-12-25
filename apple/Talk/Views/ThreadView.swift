// A message's thread over its chat (the web's thread panel): "Thread" and
// the chat's name at the top, the root and its replies, and a field to
// reply in. Opened from Reply in thread in a message's menu, or from the
// replies under a root.

import HearthKit
import SwiftUI
import TalkKit

struct ThreadView: View {
    @State var model: ThreadModel
    let chatName: String
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colours) private var colours
    /// A message's web link open in the browser inside Talk.
    @State private var browsing: BrowsedLink?

    var body: some View {
        NavigationStack {
            // A thread is short: its rows in a plain stack.
            GeometryReader { geo in
                ScrollView {
                    VStack(spacing: 0) {
                        ForEach(model.items) { item in
                            if case .message(let m) = item {
                                MessageView(item: m, roomId: model.roomId, quoted: nil, openMedia: { _ in }, react: { _ in })
                                    .padding(.top, m.startsRun ? MessageSpacing.betweenRuns : MessageSpacing.inRun)
                            }
                        }
                    }
                    .padding(.horizontal, MessageSpacing.side)
                    .padding(.bottom, 8)
                }
                .defaultScrollAnchor(.bottom)
                .environment(\.bubbleMax, min(geo.size.width * 0.8, 560))
            }
            .scrollDismissesKeyboard(.interactively)
            .opensMessageLinks($browsing)
            .background(TalkTheme.ground.ignoresSafeArea())
            .safeAreaInset(edge: .bottom, spacing: 0) { field }
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) {
                    VStack(spacing: 0) {
                        Text("Thread").font(.headline)
                        Text(chatName).font(.caption).foregroundStyle(.secondary).lineLimit(1)
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityIdentifier("thread.title")
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Done") { dismiss() }.accessibilityIdentifier("thread.done")
                }
            }
            .task { await model.opened() }
            .onChange(of: model.gone, initial: true) { _, gone in if gone { dismiss() } }
        }
    }

    /// The reply's field and Send.
    private var field: some View {
        HStack(alignment: .bottom, spacing: 10) {
            TextField("Reply", text: Binding { model.draft } set: { model.write($0) }, axis: .vertical)
                .lineLimit(1...5)
                .padding(.vertical, 11)
                .padding(.horizontal, 16)
                .glass(Capsule())
                .accessibilityIdentifier("thread.field")
            Button { model.send() } label: {
                HearthIcon(name: "ic_send", size: 20)
                    .foregroundStyle(.white)
                    .frame(width: 44, height: 44)
                    .background(Color(colours.accent), in: Circle())
                    .contentShape(Circle())
            }
            .buttonStyle(.plain)
            .disabled(!model.canSend)
            .accessibilityLabel("Send")
            .accessibilityIdentifier("thread.send")
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 8)
    }
}
