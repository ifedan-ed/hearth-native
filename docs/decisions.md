# Decisions

Choices with lasting effect, and why. Newest first.

## UniFFI 0.32 for every platform (2026-11-28)

The C# generator (NordSecurity/uniffi-bindgen-cs) follows UniFFI with a
lag; its v0.12.0 targets UniFFI 0.32.0, the version hearth/crypt's ffi
already uses. The core is on 0.32 and the core workflow builds the C#
bindings on every change, so a UniFFI raise that the C# side cannot
follow fails at once instead of when the Windows app starts.

## Our own generator for the API client (2026-11-28)

crates/api/build.rs generates types and calls for the operations in
api/operations.txt from Hearth's document. A general generator
(progenitor) reads OpenAPI 3.0 only (Hearth's document is 3.1) and makes
closed enums and strict structs: an installed app would then fail to
read an answer once the server adds a value or a member. Ours makes
every enum a String and reads past unknown members; a removal or rename
of something the core uses still fails the build. Only the listed
operations are generated (Hearth has 570), so the core builds fast.

## rustls with ring, Mozilla's roots (2026-11-28)

No OpenSSL and no cmake (aws-lc-rs) in the cross builds for iOS and
Android. The roots are webpki-roots, compiled in; a Hearth behind a
private certificate authority would need the platform verifier
(rustls-platform-verifier), which needs JNI set-up on Android: added
when someone needs it.

## The address in the public mirror (2026-11-28)

Hearth's address is built into the apps but the public mirror carries no
host names: its filter writes hearth.example. Builds from the mirror are
test builds (the stand-in server); a release build takes the real address
from its own settings (Xcode Cloud's environment, the test machine's Android
build from the Forgejo checkout).
