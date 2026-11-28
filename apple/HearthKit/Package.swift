// swift-tools-version: 6.0
//
// HearthKit: the Apple app's logic below the views (view models, the
// launcher, sign-in and sync connect, formatting), over the core's Swift
// bindings. It imports only Foundation, Observation and the bindings, never
// SwiftUI or UIKit, so it compiles and its tests run on Linux too
// (ci/lanes/swift.sh), and most Swift changes need no Mac (plan 7.1).
//
// Two targets are made by the build scripts and never committed:
//   - HearthCore: the bindings UniFFI writes (Sources/HearthCore/HearthCore.swift);
//   - HearthCoreFFI: the core's C interface. On Apple platforms it is the
//     XCFramework of ci/apple/build-core.sh (Frameworks/); on Linux, a
//     system library over the core's .so, its header and module map
//     written into Sources/HearthCoreFFI by ci/lanes/swift.sh.
import PackageDescription

#if os(Linux)
let coreFFI: Target = .systemLibrary(name: "HearthCoreFFI", path: "Sources/HearthCoreFFI")
#else
let coreFFI: Target = .binaryTarget(name: "HearthCoreFFI", path: "Frameworks/HearthCoreFFI.xcframework")
#endif

let package = Package(
    name: "HearthKit",
    platforms: [.iOS("26.0"), .macOS("26.0")],
    products: [
        .library(name: "HearthKit", targets: ["HearthKit"]),
        .library(name: "HearthCore", targets: ["HearthCore"]),
    ],
    targets: [
        coreFFI,
        .target(name: "HearthCore", dependencies: ["HearthCoreFFI"], path: "Sources/HearthCore"),
        .target(name: "HearthKit", dependencies: ["HearthCore"]),
        .testTarget(name: "HearthKitTests", dependencies: ["HearthKit", "HearthCore"]),
    ],
    swiftLanguageModes: [.v6]
)
