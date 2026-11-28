// What the core is told about this device and build, and how long ago the
// process started (for the cold-start budget).

import Foundation
#if os(iOS)
import UIKit
#endif

enum Device {
    /// `ios`, `ipados` or `macos`, as Hearth names platforms.
    @MainActor
    static var platform: String {
        #if os(iOS)
        UIDevice.current.userInterfaceIdiom == .pad ? "ipados" : "ios"
        #else
        "macos"
        #endif
    }

    /// The build number (CFBundleVersion), sent so Hearth can ask for an update.
    static var build: UInt32 {
        UInt32(Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String ?? "") ?? 0
    }

    static var version: String {
        Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? ""
    }

    /// The name the device list in Hearth shows for this device.
    @MainActor
    static var name: String {
        #if os(iOS)
        UIDevice.current.name
        #else
        Host.current().localizedName ?? "Mac"
        #endif
    }
}

enum ProcessClock {
    /// Since the kernel started this process (before dyld and main), so a
    /// cold start is measured whole.
    static func sinceStart() -> Duration? {
        var info = kinfo_proc()
        var size = MemoryLayout<kinfo_proc>.stride
        var mib: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()]
        guard sysctl(&mib, u_int(mib.count), &info, &size, nil, 0) == 0 else { return nil }
        let start = info.kp_proc.p_un.__p_starttime
        var now = timeval()
        gettimeofday(&now, nil)
        let micros = (Int64(now.tv_sec) - Int64(start.tv_sec)) * 1_000_000 + Int64(now.tv_usec) - Int64(start.tv_usec)
        return .microseconds(micros)
    }
}
