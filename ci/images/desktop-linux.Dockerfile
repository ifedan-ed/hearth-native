# The runner image of the Linux desktop app's lane (ci/lanes/desktop-linux.sh),
# on the test machine (testrun native) and on GitHub (.github/workflows/desktop-linux.yml
# builds this same file). Everything pinned: Debian trixie's GTK 4.18 and
# libadwaita 1.7 are what the app is built against, and the Rust is the
# core's (core/rust-toolchain.toml). Raised on purpose, in a commit of its own.
#
# - Rust 1.100.0 with rustfmt and clippy.
# - GTK 4 and libadwaita's development files (pkg-config, the headers,
#   glib-compile-resources for the app's resources).
# - Xvfb and a session bus: the screenshots are the app's own rendering of
#   its window under a virtual X server, with no desktop around it.
#   nss_wrapper gives a runner's user without a passwd entry one (the lane
#   does it), since dbus-daemon refuses a user it cannot look up.
# - Cantarell (GNOME's interface font on trixie) and the Adwaita icons, so
#   the pictures look as the app does on GNOME.
FROM rust:1.100.0-trixie
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      libgtk-4-dev libadwaita-1-dev pkg-config \
      xvfb xauth dbus dbus-x11 libnss-wrapper \
      fonts-cantarell adwaita-icon-theme libgl1-mesa-dri \
      desktop-file-utils appstream \
 && rm -rf /var/lib/apt/lists/*
RUN rustup toolchain install 1.100.0 --profile minimal --component rustfmt,clippy \
 && rm -rf /usr/local/cargo/registry
# The runner's user is not root (the test machine's job runs as its own user):
# rustup and cargo must be usable by anyone.
RUN chmod -R a+rwX /usr/local/rustup /usr/local/cargo
