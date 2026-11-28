# Hearth native apps

The native apps of Hearth, a self-hosted cloud for files, mail,
calendars, contacts, notes and office documents: SwiftUI on iPhone, iPad
and Mac, Jetpack Compose on Android, and later WinUI 3 on Windows and
GTK 4 on Linux. Every app links one shared Rust library, hearth-core,
which does everything that is not drawing: signing in, every call to
Hearth, the offline database, sync and transfers.

## Layout

    core/       hearth-core, the Rust library (a Cargo workspace)
    apple/      the Apple app (iPhone, iPad, Mac)
    android/    the Android app
    ci/         the scripts every build machine runs
    flows/      UI flows shared by the phone apps
    docs/       design notes and decisions

## The core

| Crate | Job |
| --- | --- |
| hearth-core-api | Hearth's HTTP API. Its types and calls are generated at build time from Hearth's OpenAPI document (`core/api/openapi.json`, for the operations listed in `core/api/operations.txt`); unknown members and enum values in answers are read past, so an installed app keeps working with a newer server |
| hearth-core-store | The offline database: one SQLite file per account, WAL mode, forward-only migrations; a cache of what is on the server |
| hearth-core-session | Signing in (password, authenticator code, backup code, passkey), staying signed in, and connecting the device for sync with Hearth's device grant |
| hearth-core-files | Folders from the cache first, then from the server |
| hearth-core-theme | The accent colours of an instance's primary colour, derived as the web derives them |
| hearth-core-ffi | The UniFFI interface the apps call (Swift, Kotlin; C# through uniffi-bindgen-cs) |
| hearth-core-standin | A stand-in server with fixed data for the apps' UI tests and speed budgets |

Calls that reach the network are async. Reads of the offline store are
synchronous and paged, so a screen draws its first rows from the device
before any answer arrives.

## Design tokens

`design/tokens.json` holds the web's neutrals, status colours, corners and
type sizes (from Hearth's `web/src/styles.css`); `design/tokens.py`
generates `Tokens.swift` and `Tokens.kt` from it and checks they are
current (`design/tokens.py check [hearth checkout]`). Accents follow the
instance's colour and come from the core's `palette_of`.

## Building and testing

The compiler is pinned in `core/rust-toolchain.toml` (Rust 1.100.0).

    cd core
    cargo test --workspace
    cargo clippy --workspace --all-targets -- -D warnings

The lanes in `ci/lanes/` run the same steps in a pinned container
(`ci/images/`):

    ci/lanes/core.sh          formatting, lints, tests, bindings, size budget

Bindings, from a built library:

    cargo run -p hearth-core-ffi --features bindgen --bin uniffi-bindgen -- \
      generate --library target/debug/libhearth_core.so --language swift --out-dir out

The stand-in server for UI tests:

    cargo run -p hearth-core-standin -- --listen 127.0.0.1:18990

Users `demo` (password `demo`) and `twofa` (password `twofa`, code
`123456`), and a folder `/Big` of 10,000 entries.

## Licence

AGPL-3.0-or-later.
