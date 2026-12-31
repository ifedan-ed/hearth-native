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
// Why the column measures its rows itself (ColumnLayout) rather than
// letting the cells size themselves under an estimate: a chat opens at
// its foot and grows upwards, and UIKit's self-sizing, correcting the
// offset for every estimated row above as it learnt its height, recursed
// until it gave up and crashed the app (on opening a chat of 50 rows, and
// scrolling back through one). A row is measured once, when it comes, at
// the column's width, and again only when its item, the width or what
// rows are drawn with changes: the layout always knows every height, so
// nothing moves on its own and an older page is put above exactly. So
// whatever changes a row's height belongs in its item, never read by the
// row from the chat beside it: a cell drawn taller than its measure spills
// over its neighbours (a voice note's words, read beside the item, came
// after the measuring and drew over the lines around it, Talk 13).
//
// What the column itself does, and nothing else does:
// - it stays at its foot while its foot is in view: when a message
//   comes, when the keyboard or a reply's quote takes room
//   (ColumnView.layoutSubviews);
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
    /// colours, the text size, selecting): when it changes, every row is
    /// measured and drawn again.
    let epoch: Epoch
    /// More messages before the first may be on Hearth.
    let hasOlder: Bool
    let loadOlder: () -> Void
    let reading: Bool
    let showing: @MainActor (Int64?) -> Void
    /// A line to keep in view (the voice note playing): scrolled to when
    /// it changes and is not fully shown.
    var reveal: String? = nil
    /// Where the column was scrolled to, for the app's other frame.
    let place: ColumnPlace
    /// A row, with everything it reads from the environment given to it
    /// (a cell's content does not inherit the chat's environment).
    @ViewBuilder let row: (ChatItem) -> Row

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeUIView(context: Context) -> ColumnView {
        let view = ColumnView(frame: .zero, collectionViewLayout: ColumnLayout())
        view.backgroundColor = .clear
        // The room is given by the chat (ColumnView.room), not read from
        // the safe area: the same on every system version.
        view.contentInsetAdjustmentBehavior = .never
        view.insetsLayoutMarginsFromSafeArea = false
        // The layout holds every row's height: a cell never asks to be
        // sized again.
        view.selfSizingInvalidation = .disabled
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
        coordinator.place = place
        coordinator.showing = reading ? showing : nil
        if !reading { showing(nil) }
        // A little air between the newest message and the composer.
        let room = UIEdgeInsets(top: room.top, left: 0, bottom: room.bottom + 6, right: 0)
        if view.room != room {
            // With the keyboard's own movement, not a frame after it.
            let animated = view.window != nil && !context.transaction.disablesAnimations
            view.room = room
            if animated { UIView.animate(withDuration: 0.25) { view.layoutIfNeeded() } }
        }
        coordinator.show(items, epoch: epoch)
        coordinator.reveal(reveal)
    }

    @MainActor
    final class Coordinator: NSObject, UICollectionViewDataSource, UICollectionViewDelegate {
        var row: ((ChatItem) -> Row)?
        var hasOlder = false
        var loadOlder: () -> Void = {}
        var showing: (@MainActor (Int64?) -> Void)?
        var place: ColumnPlace?
        /// The lines shown, by id, and their order: what the collection
        /// view is told it holds.
        private var byId: [String: ChatItem] = [:]
        private var order: [String] = []
        private var epoch: Epoch?
        private weak var view: ColumnView?
        /// Each line's height at `measuredWidth`, by id.
        private var heights: [String: CGFloat] = [:]
        private var measuredWidth: CGFloat = 0
        /// What rows are measured in: SwiftUI's own sizing of the row at
        /// the column's width. Its view stands hidden inside the column, so
        /// the row is measured with everything a cell's row has from there
        /// (the text size, the reading direction).
        private let sizer = UIHostingController(rootView: AnyView(EmptyView()))
        /// How many lines the column had when an older page was last
        /// asked for: one asking per page, and again after a new drag.
        private var askedAt = -1
        private static var cell: String { "row" }

        /// The line last asked to be kept in view.
        private var revealed: String?

        /// Scrolls `id`'s line into view when it is newly asked for and not
        /// fully on screen.
        func reveal(_ id: String?) {
            guard id != revealed else { return }
            revealed = id
            guard let id, let view, let at = order.firstIndex(of: id) else { return }
            let path = IndexPath(item: at, section: 0)
            if let cell = view.cellForItem(at: path), view.bounds.inset(by: view.contentInset).contains(cell.frame) { return }
            view.scrollToItem(at: path, at: .centeredVertically, animated: true)
        }

        func attach(_ view: ColumnView) {
            self.view = view
            view.register(ColumnCell.self, forCellWithReuseIdentifier: Self.cell)
            view.dataSource = self
            // A row's height is its own: with the bars' room counted in
            // (the open iPhone Duo), every message stood in a wide gap.
            sizer.safeAreaRegions = []
            sizer.view.isHidden = true
            sizer.view.accessibilityElementsHidden = true
            view.addSubview(sizer.view)
            view.laidOut = { [weak self] in
                self?.askForOlder()
                self?.reportVisible()
            }
            view.lineAt = { [weak self] path in
                guard let self, path.item < self.order.count else { return nil }
                return self.order[path.item]
            }
            view.pathOf = { [weak self] id in self?.order.firstIndex(of: id).map { IndexPath(item: $0, section: 0) } }
            view.widthChanged = { [weak self] width in self?.remeasure(width: width) }
        }

        func collectionView(_ collectionView: UICollectionView, numberOfItemsInSection section: Int) -> Int {
            order.count
        }

        func collectionView(_ collectionView: UICollectionView, cellForItemAt indexPath: IndexPath) -> UICollectionViewCell {
            let cell = collectionView.dequeueReusableCell(withReuseIdentifier: Self.cell, for: indexPath)
            draw(cell, at: indexPath)
            return cell
        }

        /// A line's SwiftUI row as a cell's content. The row ignores the
        /// safe area: the column reaches under the bars, and a row's height
        /// is its own wherever it stands.
        private func configuration(_ item: ChatItem) -> (any UIContentConfiguration)? {
            guard let row else { return nil }
            return UIHostingConfiguration { Self.sized(row(item)) }.margins(.all, 0).minSize(width: 0, height: 0)
        }

        /// A row as the column sizes it: as tall as its content asks
        /// (measured with no height limit, a part that takes the height it
        /// is offered, such as a sideways scroll view, took a screen of
        /// air), and under the bars without taking their room.
        private static func sized(_ row: Row) -> some View {
            row.fixedSize(horizontal: false, vertical: true).ignoresSafeArea()
        }

        /// Puts the line's SwiftUI row into its cell.
        private func draw(_ cell: UICollectionViewCell, at path: IndexPath) {
            guard path.item < order.count, let item = byId[order[path.item]], let configuration = configuration(item) else { return }
            cell.contentConfiguration = configuration
            cell.backgroundConfiguration = .clear()
        }

        /// The line's height at the measured width, measured once.
        private func height(of id: String) -> CGFloat {
            if let known = heights[id] { return known }
            guard measuredWidth > 0, let view, let item = byId[id], let row else { return 0 }
            let traits = view.traitCollection
            sizer.traitOverrides.preferredContentSizeCategory = traits.preferredContentSizeCategory
            sizer.traitOverrides.layoutDirection = traits.layoutDirection
            sizer.traitOverrides.legibilityWeight = traits.legibilityWeight
            sizer.rootView = AnyView(Self.sized(row(item)))
            let size = sizer.sizeThatFits(in: CGSize(width: measuredWidth, height: .greatestFiniteMagnitude))
            let measured = ceil(size.height)
            heights[id] = measured
            return measured
        }

        /// Hands the layout every line's height, in order.
        private func giveHeights() {
            guard let layout = view?.collectionViewLayout as? ColumnLayout else { return }
            layout.heights = order.map(height(of:))
        }

        /// The column's width changed: every line is measured again.
        private func remeasure(width: CGFloat) {
            guard width != measuredWidth else { return }
            view?.keep()
            measuredWidth = width
            heights.removeAll()
            giveHeights()
            view?.collectionViewLayout.invalidateLayout()
        }

        /// Shows `items`: the lines that changed are measured and drawn
        /// again, new ones come in without moving what is on screen.
        func show(_ items: [ChatItem], epoch: Epoch) {
            guard let view else { return }
            let was = byId
            byId = Dictionary(items.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
            var seen = Set<String>()
            let ids = items.map(\.id).filter { seen.insert($0).inserted }
            let redraw = self.epoch != epoch
            self.epoch = epoch
            // What changed is measured again; with a new epoch, everything.
            if redraw {
                view.keep()
                heights.removeAll()
            } else {
                for (id, item) in byId where was[id].map({ $0 != item }) ?? false { heights[id] = nil }
            }
            if ids != order {
                if order.isEmpty || view.window == nil {
                    // Scrolled up in the app's other frame: there again.
                    if order.isEmpty, let held = place?.held, seen.contains(held.id) { view.start(at: held) }
                    order = ids
                    giveHeights()
                    view.reloadData()
                    return
                }
                // Scrolled up: the first line on screen stays where it is.
                let held = view.atFoot ? nil : view.held(view.lineAt)
                let changes = ids.difference(from: order)
                UIView.performWithoutAnimation {
                    view.performBatchUpdates {
                        order = ids
                        giveHeights()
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
            } else {
                giveHeights()
                view.collectionViewLayout.invalidateLayout()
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

        /// A live cell can sit underneath the title or composer. Measure
        /// the part between the bars after layout and once scrolling ends.
        private func reportVisible() {
            guard let showing, let view else { return }
            guard view.window != nil, !view.isDragging, !view.isDecelerating else {
                showing(nil)
                return
            }
            let clear = view.bounds.inset(by: view.contentInset)
            let newest = view.visibleCells.compactMap { cell -> Int64? in
                guard let path = view.indexPath(for: cell), path.item < order.count,
                      let item = byId[order[path.item]] else { return nil }
                return item.visibleSequence(height: cell.frame.height, exposed: clear.intersection(cell.frame).height,
                                            viewport: clear.height)
            }.max()
            showing(newest)
        }

        func scrollViewDidScroll(_ scroll: UIScrollView) {
            guard let view else { return }
            // Only the person's own scrolling leaves the foot or comes back.
            if view.isTracking || view.isDecelerating { view.atFoot = view.footDistance < 24 }
            FrameMeter.scrolled()
        }

        /// The scrolling came to rest: where, for the app's other frame.
        private func rested() {
            guard let view else { return }
            view.atFoot = view.footDistance < 24
            place?.held = view.atFoot ? nil : view.held(view.lineAt)
        }

        func scrollViewWillBeginDragging(_ scroll: UIScrollView) {
            askedAt = -1
            showing?(nil)
        }

        func scrollViewDidEndDragging(_ scroll: UIScrollView, willDecelerate: Bool) {
            if !willDecelerate {
                rested()
                reportVisible()
            }
        }

        func scrollViewDidEndDecelerating(_ scroll: UIScrollView) {
            rested()
            reportVisible()
        }
    }
}

/// The column's layout: one full-width row per line, each as tall as the
/// coordinator measured it, one under the other. It sizes nothing itself.
final class ColumnLayout: UICollectionViewLayout {
    /// Every line's height, in order (Coordinator.giveHeights).
    var heights: [CGFloat] = []
    /// Where each line starts, and the foot of the last.
    private var tops: [CGFloat] = []
    private var total: CGFloat = 0

    override func prepare() {
        super.prepare()
        tops.removeAll(keepingCapacity: true)
        var y: CGFloat = 0
        for height in heights {
            tops.append(y)
            y += height
        }
        total = y
    }

    override var collectionViewContentSize: CGSize {
        CGSize(width: collectionView?.bounds.width ?? 0, height: total)
    }

    private func attributes(_ item: Int) -> UICollectionViewLayoutAttributes {
        let attributes = UICollectionViewLayoutAttributes(forCellWith: IndexPath(item: item, section: 0))
        attributes.frame = CGRect(x: 0, y: tops[item], width: collectionView?.bounds.width ?? 0, height: heights[item])
        return attributes
    }

    override func layoutAttributesForElements(in rect: CGRect) -> [UICollectionViewLayoutAttributes]? {
        // The first line reaching into `rect`, by halving: a chat may
        // hold thousands.
        var low = 0, high = tops.count
        while low < high {
            let middle = (low + high) / 2
            if tops[middle] + heights[middle] <= rect.minY { low = middle + 1 } else { high = middle }
        }
        var found: [UICollectionViewLayoutAttributes] = []
        var item = low
        while item < tops.count, tops[item] < rect.maxY {
            found.append(attributes(item))
            item += 1
        }
        return found
    }

    override func layoutAttributesForItem(at indexPath: IndexPath) -> UICollectionViewLayoutAttributes? {
        indexPath.item < tops.count ? attributes(indexPath.item) : nil
    }

    override func shouldInvalidateLayout(forBoundsChange newBounds: CGRect) -> Bool {
        newBounds.width != collectionView?.bounds.width
    }
}

/// A row's cell: its size is its row's alone, wherever it stands under the
/// bars (no margins from the safe area).
final class ColumnCell: UICollectionViewCell {
    override init(frame: CGRect) {
        super.init(frame: frame)
        insetsLayoutMarginsFromSafeArea = false
        contentView.insetsLayoutMarginsFromSafeArea = false
    }

    /// No safe area inside a cell: the column gives the bars their room
    /// itself (ColumnView.room). A cell passing the home indicator's strip
    /// had its row centred in what the strip left of it, drawn up to half
    /// the strip higher than its place, over the line above.
    override var safeAreaInsets: UIEdgeInsets { .zero }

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
    /// Told of a new width before the layout at it (the rows are measured
    /// again).
    var widthChanged: (CGFloat) -> Void = { _ in }
    private var width: CGFloat = 0
    /// The line at a place, and a line's place now (the coordinator's).
    var lineAt: (IndexPath) -> String? = { _ in nil }
    var pathOf: (String) -> IndexPath? = { _ in nil }
    /// The line to be put back where it was after the next layout: every
    /// row's height changes with the width.
    private var kept: Held?

    /// Scrolled up, the first line on screen stays where it is through the
    /// rows' measuring anew.
    func keep() {
        guard !atFoot, kept == nil else { return }
        kept = held(lineAt)
    }

    /// Starts scrolled up, at `held`.
    func start(at held: Held) {
        atFoot = false
        kept = held
    }

    /// How far the foot of the content is below the foot of the room.
    var footDistance: CGFloat {
        contentSize.height + contentInset.bottom - (contentOffset.y + bounds.height)
    }

    override func layoutSubviews() {
        if bounds.width > 0, bounds.width != width {
            width = bounds.width
            widthChanged(width)
        }
        super.layoutSubviews()
        // A chat shorter than its room stands at the room's foot.
        let spare = max(0, bounds.height - room.top - room.bottom - contentSize.height)
        let inset = UIEdgeInsets(top: room.top + spare, left: 0, bottom: room.bottom, right: 0)
        if abs(contentInset.top - inset.top) > 0.5 || abs(contentInset.bottom - inset.bottom) > 0.5 {
            contentInset = inset
            verticalScrollIndicatorInsets = UIEdgeInsets(top: room.top, left: 0, bottom: room.bottom, right: 0)
        }
        if let held = kept, bounds.height > 0, contentSize.height > 0 {
            kept = nil
            if !atFoot, let path = pathOf(held.id) { put(held, at: path) }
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
