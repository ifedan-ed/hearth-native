// The app's place in the system's Files app (iPhone and iPad): the File
// Provider domain, added at sign-in and removed at sign-out, and told when
// the store changed so the Files app reads it again. The Mac has no Finder
// integration in N1 (plan D2).

import Foundation
#if os(iOS)
import FileProvider
#endif

enum FilesDomain {
    #if os(iOS)
    // The system's object, made once and only read.
    nonisolated(unsafe) static let domain = NSFileProviderDomain(identifier: NSFileProviderDomainIdentifier(rawValue: "hearth"),
                                             displayName: "Hearth")
    /// Folder changes come in bursts (a listing, a catch-up): one signal
    /// for a burst.
    nonisolated(unsafe) private static var signalPending = false
    private static let queue = DispatchQueue(label: "com.danvics.hearth.files-domain")
    #endif

    /// Signed in: the Files app shows Hearth.
    static func signedIn() {
        #if os(iOS)
        // A refusal here leaves the Files app without Hearth (or with a
        // place it cannot open): kept for Problems.
        NSFileProviderManager.add(domain) { error in
            if let error {
                Diagnostics.record("app", "files-domain-add", error)
            } else {
                Diagnostics.record("app", "files-domain-add", detail: "added", note: true)
            }
        }
        #endif
    }

    /// Signed out: Hearth and its items leave the Files app.
    static func signedOut() {
        #if os(iOS)
        NSFileProviderManager.remove(domain) { error in
            if let error { Diagnostics.record("app", "files-domain-remove", error) }
        }
        #endif
    }

    /// The store changed: the Files app asks the extension what changed.
    static func changed() {
        #if os(iOS)
        queue.async {
            guard !signalPending else { return }
            signalPending = true
            queue.asyncAfter(deadline: .now() + 0.5) {
                signalPending = false
                NSFileProviderManager(for: domain)?.signalEnumerator(for: .workingSet) { _ in }
            }
        }
        #endif
    }
}
