// hearth-sync-agent: the program of Hearth Desktop's LaunchAgent, and the
// service program the app names to the shared code. A LaunchAgent in an
// app's bundle is one fixed file, while each account has a service of its
// own (one home, one folder), so this one runs them all:
//
//   serve               launchd's: `hearth-sync --home HOME run` for every
//                       account, started again 10 s after one ends, until
//                       SIGTERM (Quit, logout) or until the app is gone
//                       from its place (removed). A new account's service
//                       starts within a second, a signed-out one's is over.
//   --home HOME run     the shared code's start: asks launchd to run serve.
//   anything else       hearth-sync itself (connect, disconnect), in this
//                       process's place.

import Foundation

let program = Bundle.main.executableURL!
let service = program.deletingLastPathComponent().appending(path: "hearth-sync")

/// The accounts' services, kept running.
@MainActor
final class Services {
    /// A home's service: running, or due to start at `due`.
    private struct Entry {
        var process: Process?
        var due = Date.distantPast
    }

    private var entries: [String: Entry] = [:]
    private var stopping = false

    /// An account as accounts.json has it (the shared crate's accounts.rs).
    private struct Account: Decodable {
        let id: String
    }

    /// The homes of the app's accounts that are connected. One that is not
    /// in the app's list (a sign-in cut short) is not synced unseen.
    private func homes() -> [String] {
        guard let list = try? Data(contentsOf: SyncPlaces.state.appending(path: "accounts.json")),
              let accounts = try? JSONDecoder().decode([Account].self, from: list) else { return [] }
        return accounts.map { SyncPlaces.state.appending(path: "accounts/" + $0.id).path }
            // The service writes it last at connect, removes it last at
            // disconnect.
            .filter { FileManager.default.fileExists(atPath: $0 + "/settings.json") }
    }

    /// One look: services started for connected homes, ended ones noted.
    func look() {
        // Waiting for the services' end runs the timer too.
        guard !stopping else { return }
        guard FileManager.default.fileExists(atPath: program.path) else { return stop() }
        let homes = self.homes()
        entries = entries.filter { $0.value.process != nil || homes.contains($0.key) }
        for home in homes where entries[home] == nil { entries[home] = Entry() }
        for (home, entry) in entries {
            if let p = entry.process {
                if !p.isRunning { entries[home] = Entry(due: Date().addingTimeInterval(10)) }
            } else if entry.due <= Date() {
                entries[home] = Entry(process: start(home), due: Date().addingTimeInterval(10))
            }
        }
    }

    /// Starts the service of `home`; what it says is added to its log, as
    /// the shared code does it (service.rs).
    private func start(_ home: String) -> Process? {
        let log = home + "/service.log"
        let size = (try? FileManager.default.attributesOfItem(atPath: log))?[.size] as? Int
        if size == nil || size! > 1 << 20 {
            FileManager.default.createFile(atPath: log, contents: nil, attributes: [.posixPermissions: 0o600])
        }
        let to = FileHandle(forWritingAtPath: log)
        _ = try? to?.seekToEnd()
        let p = Process()
        p.executableURL = service
        p.arguments = ["--home", home, "run"]
        p.standardInput = FileHandle.nullDevice
        p.standardOutput = FileHandle.nullDevice
        p.standardError = to ?? FileHandle.nullDevice
        return (try? p.run()) == nil ? nil : p
    }

    /// Ends every service between two of its steps, then this program.
    /// Once: a second SIGTERM would cut a service in the middle of one.
    func stop() {
        guard !stopping else { return }
        stopping = true
        let running = entries.values.compactMap(\.process).filter(\.isRunning)
        running.forEach { $0.terminate() }
        running.forEach { $0.waitUntilExit() }
        exit(0)
    }
}

let arguments = Array(CommandLine.arguments.dropFirst())
if arguments == ["serve"] {
    let services = Services()
    // Taken by the source below; a handler, since a signal ignored here
    // would be ignored by the services started too.
    signal(SIGTERM) { _ in }
    let term = DispatchSource.makeSignalSource(signal: SIGTERM, queue: .main)
    term.setEventHandler { MainActor.assumeIsolated { services.stop() } }
    term.activate()
    Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { _ in MainActor.assumeIsolated { services.look() } }
    RunLoop.main.run()
} else if arguments.count == 3, arguments[0] == "--home", arguments[2] == "run" {
    exit(SyncPlaces.launchctl("kickstart") ? 0 : 1)
} else {
    var argv: [UnsafeMutablePointer<CChar>?] = ([service.path] + arguments).map { strdup($0) }
    argv.append(nil)
    execv(service.path, argv)
    perror(service.path)
    exit(127)
}
