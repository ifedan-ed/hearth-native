// The chat's column of messages: a collection view whose cells hold the
// SwiftUI rows (UIHostingConfiguration), so a chat of any length builds
// and lays out only the rows on screen, and scrolling does no layout work
// beyond the rows coming into view.
//
// Why not SwiftUI's own lazy stack: under a bottom anchor it never
// settled at the largest text sizes when the composer changed height (it
// placed its rows, estimated their heights again, moved the anchor and
// placed them again, for ever: ChatView's history), and the plain stack
// that replaced it built every row of the chat at once.
//
// What the column itself does, and nothing else does:
// - it stays at its foot while its foot is in view: when a message
//   comes, when the keyboard or a reply's quote takes room, when a row's
//   height becomes known (ColumnView.layoutSubviews);
// - a chat shorter than the screen stands at the screen's foot;
// - an older page read while scrolled up leaves what is on screen where
//   it is (the first visible row is held in place);
// - near its top it asks for the next older page.
//
// The collection view is asked for its rows the plain way (a data source
// and batch updates from the difference between two lists of ids), and a
// changed row's cell is given its new content in place.
//
// The rows are the chat's own views with the chat's own identifiers:
// VoiceOver and the UI tests see what a SwiftUI column would show them.

import SwiftUI
import TalkKit
import UIKit

struct MessageColumn<Row: View, Epoch: Equatable>: UIViewRepresentable {
    let items: [ChatItem]
    /// The room the bars over the column take (the title, the pinned bar,
    /// the composer, the keyboard): the rows scroll beneath them.
    let room: EdgeInsets
    /// What the rows are drawn with besides their item (the width, the
    /// colours): when it changes, the rows on screen are drawn again.
    let epoch: Epoch
    /// More messages before the first may be on Hearth.
    let hasOlder: Bool
    let loadOlder: () -> Void
    /// A row, with everything it reads from the environment given to it
    /// (a cell's content does not inherit the chat's environment).
    @ViewBuilder let row: (ChatItem) -> Row

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeUIView(context: Context) -> ColumnView {
        // One full-width row per item, as tall as its content.
        let size = NSCollectionLayoutSize(widthDimension: .fractionalWidth(1), heightDimension: .estimated(52))
        let group = NSCollectionLayoutGroup.horizontal(layoutSize: size, subitems: [NSCollectionLayoutItem(layoutSize: size)])
        let section = NSCollectionLayoutSection(group: group)
        section.contentInsetsReference = .none
        let view = ColumnView(frame: .zero, collectionViewLayout: UICollectionViewCompositionalLayout(section: section))
        view.backgroundColor = .clear
        // The room is given by the chat (ColumnView.room), not read from
        // the safe area: the same on every system version.
        view.contentInsetAdjustmentBehavior = .never
        view.insetsLayoutMarginsFromSafeArea = false
        view.keyboardDismissMode = .interactive
        view.alwaysBounceVertical = true
        view.allowsSelection = false
        view.delegate = context.coordinator
        view.accessibilityIdentifier = "chat.column"
        context.coordinator.attach(view)
        return view
    }

    func updateUIView(_ view: ColumnView, context: Context) {
        let coordinator = context.coordinator
        coordinator.row = row
        coordinator.hasOlder = hasOlder
        coordinator.loadOlder = loadOlder
        // A little air between the newest message and the composer.
        let room = UIEdgeInsets(top: room.top, left: 0, bottom: room.bottom + 6, right: 0)
        if view.room != room {
            // With the keyboard's own movement, not a frame after it.
            let animated = view.window != nil && !context.transaction.disablesAnimations
            view.room = room
            if animated { UIView.animate(withDuration: 0.25) { view.layoutIfNeeded() } }
        }
        coordinator.show(items, epoch: epoch)
    }

    @MainActor
    final class Coordinator: NSObject, UICollectionViewDataSource, UICollectionViewDelegate {
        var row: ((ChatItem) -> Row)?
        var hasOlder = false
        var loadOlder: () -> Void = {}
        /// The lines shown, by id, and their order: what the collection
        /// view is told it holds.
        private var byId: [String: ChatItem] = [:]
        private var order: [String] = []
        private var epoch: Epoch?
        private weak var view: ColumnView?
        /// How many lines the column had when an older page was last
        /// asked for: one asking per page, and again after a new drag.
        private var askedAt = -1
        private static var cell: String { "row" }

        func attach(_ view: ColumnView) {
            self.view = view
            view.register(ColumnCell.self, forCellWithReuseIdentifier: Self.cell)
            view.dataSource = self
            view.laidOut = { [weak self] in self?.askForOlder() }
        }

        func collectionView(_ collectionView: UICollectionView, numberOfItemsInSection section: Int) -> Int {
            order.count
        }

        func collectionView(_ collectionView: UICollectionView, cellForItemAt indexPath: IndexPath) -> UICollectionViewCell {
            let cell = collectionView.dequeueReusableCell(withReuseIdentifier: Self.cell, for: indexPath)
            draw(cell, at: indexPath)
            return cell
        }

        /// Puts the line's SwiftUI row into its cell.
        private func draw(_ cell: UICollectionViewCell, at path: IndexPath) {
            guard path.item < order.count, let item = byId[order[path.item]], let row else { return }
            // The row ignores the safe area: the column reaches under the
            // bars, and a row that took the safe area's room grew as it
            // passed under them, moved out and shrank again, without end
            // (UIKit gave up in the column's layout: a crash).
            cell.contentConfiguration = UIHostingConfiguration { row(item).ignoresSafeArea() }.margins(.all, 0).minSize(width: 0, height: 0)
            cell.backgroundConfiguration = .clear()
        }

        /// Shows `items`: the lines that changed are drawn again, new ones
        /// come in without moving what is on screen.
        func show(_ items: [ChatItem], epoch: Epoch) {
            guard let view else { return }
            let was = byId
            byId = Dictionary(items.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
            var seen = Set<String>()
            let ids = items.map(\.id).filter { seen.insert($0).inserted }
            let redraw = self.epoch != epoch
            self.epoch = epoch
            if ids != order {
                if order.isEmpty || view.window == nil {
                    order = ids
                    view.reloadData()
                    return
                }
                // Scrolled up: the first line on screen stays where it is.
                let held = view.atFoot ? nil : view.held { $0.item < order.count ? order[$0.item] : nil }
                let changes = ids.difference(from: order)
                UIView.performWithoutAnimation {
                    view.performBatchUpdates {
                        order = ids
                        for change in changes {
                            switch change {
                            case .remove(let at, _, _): view.deleteItems(at: [IndexPath(item: at, section: 0)])
                            case .insert(let at, _, _): view.insertItems(at: [IndexPath(item: at, section: 0)])
                            }
                        }
                    }
                }
                if let held, let at = ids.firstIndex(of: held.id) {
                    view.layoutIfNeeded()
                    view.put(held, at: IndexPath(item: at, section: 0))
                }
            }
            // Drawn again, in place: the lines on screen whose message
            // changed, or all of them when what rows are drawn with did
            // (the others are drawn fresh as they come into view).
            for cell in view.visibleCells {
                guard let path = view.indexPath(for: cell), path.item < order.count else { continue }
                let id = order[path.item]
                if redraw || was[id].map({ $0 != byId[id] }) ?? false { draw(cell, at: path) }
            }
        }

        /// Asks for the next older page when the column's top is near
        /// (or in view, in a short chat), once it has been laid out.
        private func askForOlder() {
            guard hasOlder, let view, view.bounds.height > 0, order.count != askedAt else { return }
            if view.contentOffset.y + view.contentInset.top < 400 {
                askedAt = order.count
                loadOlder()
            }
        }

        func scrollViewDidScroll(_ scroll: UIScrollView) {
            guard let view else { return }
            // Only the person's own scrolling leaves the foot or comes back.
            if view.isTracking || view.isDecelerating { view.atFoot = view.footDistance < 24 }
            FrameMeter.scrolled()
        }

        func scrollViewWillBeginDragging(_ scroll: UIScrollView) {
            askedAt = -1
        }

        func scrollViewDidEndDragging(_ scroll: UIScrollView, willDecelerate: Bool) {
            if !willDecelerate { view?.atFoot = (view?.footDistance ?? 0) < 24 }
        }

        func scrollViewDidEndDecelerating(_ scroll: UIScrollView) {
            view?.atFoot = (view?.footDistance ?? 0) < 24
        }
    }
}

/// A row's cell: its size is its row's alone, wherever it stands under the
/// bars (no margins from the safe area, see draw).
final class ColumnCell: UICollectionViewCell {
    override init(frame: CGRect) {
        super.init(frame: frame)
        insetsLayoutMarginsFromSafeArea = false
        contentView.insetsLayoutMarginsFromSafeArea = false
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("not from a storyboard") }
}

/// The collection view under the column: it keeps its foot in view.
final class ColumnView: UICollectionView {
    /// The foot is in view: it stays there as the content or the room
    /// changes. Only the person's scrolling changes this (the coordinator).
    var atFoot = true
    /// The room the bars take at the top and the foot.
    var room = UIEdgeInsets.zero {
        didSet { if room != oldValue { setNeedsLayout() } }
    }

    /// Told after each layout (the coordinator looks whether the top is near).
    var laidOut: () -> Void = {}

    /// How far the foot of the content is below the foot of the room.
    var footDistance: CGFloat {
        contentSize.height + contentInset.bottom - (contentOffset.y + bounds.height)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        // A chat shorter than its room stands at the room's foot.
        let spare = max(0, bounds.height - room.top - room.bottom - contentSize.height)
        let inset = UIEdgeInsets(top: room.top + spare, left: 0, bottom: room.bottom, right: 0)
        if abs(contentInset.top - inset.top) > 0.5 || abs(contentInset.bottom - inset.bottom) > 0.5 {
            contentInset = inset
            verticalScrollIndicatorInsets = UIEdgeInsets(top: room.top, left: 0, bottom: room.bottom, right: 0)
        }
        if atFoot, !isTracking, !isDecelerating {
            let foot = max(-contentInset.top, contentSize.height + contentInset.bottom - bounds.height)
            if abs(contentOffset.y - foot) > 0.5 { contentOffset = CGPoint(x: contentOffset.x, y: foot) }
        }
        laidOut()
    }

    /// A line on screen and how far below the top of the view it is.
    struct Held {
        let id: String
        let gap: CGFloat
    }

    /// The first line on screen, to be put back where it is.
    func held(_ id: (IndexPath) -> String?) -> Held? {
        guard let path = indexPathsForVisibleItems.min(), let id = id(path),
              let frame = layoutAttributesForItem(at: path)?.frame else { return nil }
        return Held(id: id, gap: frame.minY - contentOffset.y)
    }

    /// Scrolls so that `held`, now at `path`, is where it was.
    func put(_ held: Held, at path: IndexPath) {
        guard let frame = layoutAttributesForItem(at: path)?.frame else { return }
        contentOffset = CGPoint(x: contentOffset.x, y: frame.minY - held.gap)
    }
}
