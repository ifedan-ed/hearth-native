// Sign in to sync (docs/plans/desktop.md, section 3, screen 1), in the sync
// window: Server (empty, typed by the person), the folder (~/Hearth, Change…
// opens the system's folder panel), Continue; then Hearth's page in the
// browser and its QR code here for a phone that is signed in, Open Browser
// Again, Cancel; denied, expired or failed shown with the form again.

import AppKit
import DesktopKit
import SwiftUI

struct SyncSignInView: View {
    @Bindable var signIn: SyncSignInModel
    let done: () -> Void

    var body: some View {
        VStack(spacing: 18) {
            Image("Logo")
                .resizable()
                .scaledToFit()
                .frame(width: 56, height: 56)
                .accessibilityHidden(true)
            Text("Sign In to Sync")
                .font(.title2.weight(.semibold))
            switch signIn.step {
            case .form, .ended, .starting: form
            case .waiting(_, let code): waiting(code: code)
            case .connected: ProgressView().onAppear(perform: done)
            }
        }
        .padding(28)
        .frame(width: 440)
        .fixedSize(horizontal: false, vertical: true)
    }

    private var form: some View {
        VStack(spacing: 16) {
            if case .ended(let ending) = signIn.step {
                Label(ending.words, systemImage: "exclamationmark.circle")
                    .foregroundStyle(.red)
                    .accessibilityIdentifier("sync.signin.ended")
            }
            Form {
                TextField("Server", text: $signIn.server, prompt: Text("hearth.example.org"))
                    .textContentType(.URL)
                    .autocorrectionDisabled()
                    .onSubmit(signIn.start)
                    .accessibilityIdentifier("sync.signin.server")
                if let problem = signIn.serverProblem {
                    Text(problem).font(.caption).foregroundStyle(.red)
                }
                LabeledContent("Folder") {
                    HStack(spacing: 8) {
                        Text(SyncPaths.shown(signIn.folder, home: NSHomeDirectory()))
                            .lineLimit(1)
                            .truncationMode(.middle)
                            .accessibilityIdentifier("sync.signin.folder")
                        Button("Change…", action: chooseFolder)
                    }
                }
                Text("The folder must not be inside iCloud, OneDrive or Dropbox.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .formStyle(.grouped)
            .scrollDisabled(true)
            .fixedSize(horizontal: false, vertical: true)
            HStack {
                Spacer()
                if signIn.step == .starting { ProgressView().controlSize(.small) }
                Button("Continue", action: signIn.start)
                    .buttonStyle(.borderedProminent)
                    .keyboardShortcut(.defaultAction)
                    .disabled(!signIn.canContinue)
                    .accessibilityIdentifier("sync.signin.continue")
            }
            // To the edge of the form's own box.
            .padding(.horizontal, 20)
        }
    }

    private func waiting(code: String) -> some View {
        VStack(spacing: 16) {
            if let qr = signIn.qr {
                SyncQRCode(qr: qr)
                    .frame(width: 200, height: 200)
                    .accessibilityLabel("QR code of the sign-in page")
                    .accessibilityIdentifier("sync.signin.qr")
            }
            if !code.isEmpty {
                Text(code)
                    .font(.title.monospaced().weight(.semibold))
                    .textSelection(.enabled)
                    .accessibilityIdentifier("sync.signin.code")
            }
            HStack(spacing: 8) {
                ProgressView().controlSize(.small)
                Text("Waiting for Hearth").foregroundStyle(.secondary)
            }
            HStack {
                Button("Cancel", action: signIn.cancel)
                    .keyboardShortcut(.cancelAction)
                    .accessibilityIdentifier("sync.signin.cancel")
                Spacer()
                Button("Open Browser Again", action: signIn.openPageAgain)
                    .accessibilityIdentifier("sync.signin.browser")
            }
        }
    }

    /// The system's folder panel, starting at the folder now chosen (its
    /// parent when it does not exist yet).
    private func chooseFolder() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        panel.allowsMultipleSelection = false
        panel.prompt = "Choose"
        let current = URL(fileURLWithPath: signIn.folder, isDirectory: true)
        panel.directoryURL = FileManager.default.fileExists(atPath: current.path) ? current : current.deletingLastPathComponent()
        if panel.runModal() == .OK, let url = panel.url {
            signIn.folder = url.path
        }
    }
}

/// A QR code drawn from its modules: one filled rectangle per dark module,
/// aligned to whole pixels, so it is crisp at any size and in any
/// appearance (always dark on white, with the four-module quiet zone, as
/// phone cameras read it).
struct SyncQRCode: View {
    let qr: SyncQr

    var body: some View {
        Canvas { context, size in
            let n = Int(qr.size)
            let modules = CGFloat(n + 8)
            let scale = context.environment.displayScale
            // Whole device pixels per module: no module is blurred across two.
            let pixel = floor(min(size.width, size.height) * scale / modules)
            let side = pixel / scale
            let margin = floor((min(size.width, size.height) - side * modules) * scale / 2) / scale
            let origin = margin + side * 4
            context.fill(Path(CGRect(origin: .zero, size: size)), with: .color(.white))
            var dark = Path()
            for y in 0..<n {
                for x in 0..<n where qr.dark[y * n + x] {
                    dark.addRect(CGRect(x: origin + CGFloat(x) * side, y: origin + CGFloat(y) * side, width: side, height: side))
                }
            }
            context.fill(dark, with: .color(.black))
        }
        .clipShape(.rect(cornerRadius: 6))
    }
}
