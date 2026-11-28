// A core in memory, for the models' unit tests: answers set per test.

import Foundation
import HearthCore
@testable import HearthKit

final class FakeCore: HearthProtocol, @unchecked Sendable {
    // Test-only: the tests set these from the main actor before a call.
    var kept: Account?
    var restored = Restored(account: nil, offline: false)
    var signInAnswer: Result<SignInStep, CoreError> = .failure(.Offline)
    var codeAnswer: Result<SignInStep, CoreError> = .failure(.Offline)
    var rows: [String: [FileEntry]] = [:]
    var refreshAnswer: Result<Bool, CoreError> = .success(false)
    var polls: [GrantState] = []
    var grant = DeviceGrant(verifyUrl: "https://hearth.test/connect/g1", code: "", expiresIn: 60, interval: 1)
    var device: String?
    private(set) var calls: [String] = []
    private(set) var pageReads = 0

    func restoreKept() throws -> Account? { kept }
    func account() -> Account? { kept }
    func apiVersions() -> [UInt32] { [1, 1] }
    func cancelSignIn() { calls.append("cancel") }
    func connectDeviceBegin(name: String) async throws -> DeviceGrant {
        calls.append("begin \(name)")
        return grant
    }
    func connectDevicePoll() async throws -> GrantState {
        polls.isEmpty ? .pending : polls.removeFirst()
    }
    func folderCount(path: String) throws -> UInt64 { UInt64(rows[path]?.count ?? 0) }
    func folderListed(path: String) throws -> Bool { rows[path] != nil }
    func folderPage(path: String, offset: UInt64, limit: UInt64) throws -> [FileEntry] {
        pageReads += 1
        let all = rows[path] ?? []
        let start = min(Int(offset), all.count)
        return Array(all[start..<min(start + Int(limit), all.count)])
    }
    func passkeyBegin() async throws -> PasskeyRequest { throw CoreError.Offline }
    func passkeyFinish(id: String, credentialJson: String) async throws -> SignInStep { throw CoreError.Offline }
    func refreshAccount() async throws -> Account { try kept.orThrow() }
    func refreshFolder(path: String) async throws -> Bool { try refreshAnswer.get() }
    func restore() async throws -> Restored { restored }
    func secondFactor(method: CodeMethod, code: String) async throws -> SignInStep {
        calls.append("code \(method) \(code)")
        return try codeAnswer.get()
    }
    func secondFactorPasskeyBegin() async throws -> PasskeyRequest { throw CoreError.Offline }
    func secondFactorPasskeyFinish(credentialJson: String) async throws -> SignInStep { throw CoreError.Offline }
    func signIn(login: String, password: String) async throws -> SignInStep {
        calls.append("sign in \(login)")
        return try signInAnswer.get()
    }
    func signOut() async { calls.append("sign out") }
    func syncDevice() -> String? { device }
}

extension Optional {
    func orThrow() throws -> Wrapped {
        guard let self else { throw CoreError.SignedOut }
        return self
    }
}

func account(_ id: Int64 = 1, apps: [String] = ["files", "mail"]) -> Account {
    Account(userId: id, username: "ada", displayName: "Ada",
            apps: apps.map { AppLink(id: $0, name: $0.capitalized, path: "/\($0)") },
            instanceName: "Hearth", primary: "#0f6cbd")
}

func entry(_ path: String, dir: Bool = false) -> FileEntry {
    FileEntry(id: 1, path: path, name: String(path.split(separator: "/").last ?? ""), isDir: dir, size: 10,
              mtimeMs: 0, mime: "", favourite: false, shared: "", hasPreview: false)
}

@MainActor
func budgets(_ seen: Box<[BudgetMeasurement]> = Box([])) -> Budgets {
    Budgets(sinceProcessStart: { .milliseconds(120) }, report: { seen.value.append($0) })
}

/// A mutable value the closures of a test share.
@MainActor
final class Box<T> {
    var value: T
    init(_ value: T) { self.value = value }
}

let links = LinkRouter(origin: URL(string: "https://hearth.test")!)
