// The app's mark and the prominent buttons of the sign-in screens and
// sheets, shared by Hearth and Hearth Talk (docs/design.md, "Sign-in and
// the Server screen"). Each app's asset catalogue holds its own "Logo".

import SwiftUI

/// The app's mark over sign-in and the Server screen: its icon, the name
/// under it, as Apple's own first screens show theirs. A list row of its
/// own on the grouped ground (no cell behind it).
struct AppMark: View {
    /// The app's name under its icon ("Hearth", "Hearth Talk").
    let title: String

    var body: some View {
        VStack(spacing: 12) {
            Image("Logo")
                .resizable()
                .frame(width: 80, height: 80)
                // The system's icon shape: a continuous rounded square.
                .clipShape(RoundedRectangle(cornerRadius: 18, style: .continuous))
                .accessibilityHidden(true)
            Text(title)
                .font(.largeTitle.weight(.bold))
                .accessibilityAddTraits(.isHeader)
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 24)
        .listRowBackground(Color.clear)
        .listRowInsets(EdgeInsets())
    }
}

/// A form's main action as Apple's sign-in sheets draw it: a full-width
/// prominent button standing on the ground, not a blue word in a cell.
struct ProminentRow<Label: View>: View {
    /// The button's accessibility identifier (on the button itself, where
    /// the UI tests find it).
    let id: String
    let action: () -> Void
    @ViewBuilder let label: Label

    var body: some View {
        Button(action: action) {
            label
                .font(.body.weight(.semibold))
                .frame(maxWidth: .infinity)
        }
        .buttonStyle(.borderedProminent)
        .controlSize(.large)
        .buttonBorderShape(.capsule)
        .keyboardShortcut(.defaultAction)
        .accessibilityIdentifier(id)
        .listRowBackground(Color.clear)
        .listRowInsets(EdgeInsets())
    }
}

/// A screen's main action outside a form (a sheet's): full width, the
/// prominent style, as ProminentRow is in a form.
struct ProminentButton: View {
    let title: String
    let id: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(title).font(.body.weight(.semibold)).frame(maxWidth: .infinity)
        }
        .buttonStyle(.borderedProminent)
        .controlSize(.large)
        .buttonBorderShape(.capsule)
        .accessibilityIdentifier(id)
    }
}

extension View {
    /// The sign-in screens' form: a column in the middle of a wide screen,
    /// on the form's own ground from edge to edge.
    func signInColumn() -> some View {
        frame(maxWidth: 520)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            #if os(iOS)
            .background(Color(uiColor: .systemGroupedBackground).ignoresSafeArea())
            #endif
    }
}
