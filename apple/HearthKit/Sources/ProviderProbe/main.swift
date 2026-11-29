// provider-probe: the File Provider extension's work in a process of its
// own, and that process's memory, for the extension's budget (15 MB,
// plan 5.4). HN_STANDIN_ORIGIN names the stand-in Hearth.
//
//   HN_STANDIN_ORIGIN=http://127.0.0.1:18990 swift run -c release provider-probe
//
// Prints `budget provider-memory mb=<n> items=<n>` and fails over budget.

import Foundation
import HearthCore
import HearthKit
#if canImport(Darwin)
import Darwin
#endif

final class Secrets: SecretStore, @unchecked Sendable {
    private var values: [String: String] = [:]
    private let lock = NSLock()
    func get(key: String) -> String? { lock.withLock { values[key] } }
    func set(key: String, value: String) { lock.withLock { values[key] = value } }
    func delete(key: String) { lock.withLock { _ = values.removeValue(forKey: key) } }
}

final class Quiet: CoreObserver, @unchecked Sendable {
    func folderChanged(path: String) {}
    func signedOut() {}
    /// The app deletes what it holds when Hearth wipes the device.
    func wiped() {}
    func transfersChanged() {}
    func transferProgress(id: Int64, done: Int64, size: Int64) {}
}

/// This process's physical footprint, what iOS counts against an
/// extension's limit.
func footprint() -> UInt64 {
    #if canImport(Darwin)
    var info = task_vm_info_data_t()
    var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
    let kr = withUnsafeMutablePointer(to: &info) {
        $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count) }
    }
    return kr == KERN_SUCCESS ? info.phys_footprint : 0
    #else
    return 0
    #endif
}

guard let origin = ProcessInfo.processInfo.environment["HN_STANDIN_ORIGIN"] else {
    print("HN_STANDIN_ORIGIN names the stand-in")
    exit(2)
}
/// Where the memory goes, step by step (printed with the result).
var steps: [String] = []
@MainActor func note(_ step: String) { steps.append("\(step)=\(String(format: "%.1f", Double(footprint()) / 1_048_576))") }
note("start")
let dir = FileManager.default.temporaryDirectory.appendingPathComponent("provider-probe-\(UUID().uuidString)")
let core = try Hearth(config: CoreConfig(origin: origin, dataDir: dir.path, platform: "ios", build: 1, version: "0.1.0",
                                         deviceName: "Probe"),
                      secrets: Secrets(), observer: Quiet())
note("core")
_ = try await core.signIn(login: "demo", password: "demo")
note("signed-in")
_ = try await core.refreshFolder(path: "/")
note("listed")
let catalog = ProviderCatalog(core: core)
// The budget's folder: 1,000 items (the stand-in's /.probe/Thousand),
// listed from Hearth and enumerated as the Files app asks.
_ = try await core.refreshFolder(path: "/.probe/Thousand")
let thousand = try core.folderId(path: "/.probe/Thousand").map { String($0) } ?? ProviderCatalog.root
var items = 0
var offset: UInt64? = 0
while let o = offset {
    let page = try catalog.page(thousand, from: o)
    items += page.items.count
    offset = page.next
}
note("thousand")
let mb = Double(footprint()) / 1_048_576
// For the record: a folder of 10,000 (/Big) listed in the same process.
let big = try core.folderId(path: "/Big").map { String($0) } ?? ProviderCatalog.root
try await catalog.refresh(big)
note("big-listed")
// The 10,000-entry folder's own budget line (the extension lists such a
// folder when the Files app opens it).
let bigMB = Double(footprint()) / 1_048_576
print("budget provider-memory-big mb=\(String(format: "%.1f", bigMB))")
print("budget provider-memory mb=\(String(format: "%.1f", mb)) items=\(items) steps \(steps.joined(separator: " "))")
try? FileManager.default.removeItem(at: dir)
#if canImport(Darwin)
exit(mb <= 15 ? 0 : 1)
#endif
