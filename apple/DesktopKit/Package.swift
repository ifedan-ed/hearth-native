// swift-tools-version: 6.0
//
// DesktopKit: Hearth Desktop for the Mac below its views (the menu bar
// panel, sign-in, Settings), over the desktop apps' shared Rust code
// (hearth-core-desktop-ffi). A package of its own, so the phones' app and
// its HearthKit never build or carry any of it. It imports only
// Foundation, Observation and the bindings, so it compiles and its tests
// run on Linux too (ci/lanes/desktop-swift.sh), without a Mac.
//
// Two targets are made by the build scripts and never committed:
//   - HearthDesktop: the bindings UniFFI writes (two files, one module);
//   - HearthDesktopFFI: the shared code's C interface. On the Mac it is the
//     XCFramework of ci/apple/build-desktop.sh (Frameworks/); on Linux a
//     system library over the .so, written by ci/lanes/desktop-swift.sh.
//
// The tests drive the stand-in sync service (HN_SYNC_STANDIN), as the app
// runs the real one.
import PackageDescription

#if os(Linux)
let desktopFFI: Target = .systemLibrary(name: "HearthDesktopFFI", path: "Sources/HearthDesktopFFI")
#else
let desktopFFI: Target = .binaryTarget(name: "HearthDesktopFFI", path: "Frameworks/HearthDesktopFFI.xcframework")
#endif

let package = Package(
    name: "DesktopKit",
    platforms: [.macOS("26.0")],
    products: [.library(name: "DesktopKit", targets: ["DesktopKit"])],
    targets: [
        desktopFFI,
        .target(name: "HearthDesktop", dependencies: ["HearthDesktopFFI"]),
        .target(name: "DesktopKit", dependencies: ["HearthDesktop"]),
        .testTarget(name: "DesktopKitTests", dependencies: ["DesktopKit", "HearthDesktop"]),
    ],
    swiftLanguageModes: [.v6]
)
