#!/usr/bin/env bash
# ci/desktop-e2e/shots.sh CONFIG_HOME - the Linux app's screens drawn on
# the real sync service, during the end-to-end run (the live test calls
# it before signing out, with the first computer's XDG_CONFIG_HOME).
#
# The app (its test-seams build, HEARTH_DESKTOP_APP) runs in the Linux
# lane's image (HEARTH_DESKTOP_IMAGE: ci/images/desktop-linux.Dockerfile,
# as the machine built it) under Xvfb, with the run's folders at the same
# paths, so it reaches the running service's socket as the installed app
# does. No network: the app needs none for these screens, and on the
# host's network its X server and session bus (abstract sockets) would
# meet other jobs' that share it. Each picture is the app's
# own rendering of its window (src/seams.rs), light and dark, into
# HEARTH_DESKTOP_E2E_OUT/shots.
set -euo pipefail
[ "$#" -eq 1 ] || { sed -n '2,12p' "$0"; exit 2; }
config=$1
app=${HEARTH_DESKTOP_APP:?the test-seams build of hearth-desktop}
image=${HEARTH_DESKTOP_IMAGE:?the desktop-linux lane image}
shots=${HEARTH_DESKTOP_E2E_OUT:?}/shots
mkdir -p "$shots"
home=$(dirname "$config")
# Each folder the app reads, once (docker refuses a mount point twice:
# the app and the service are usually in one folder).
mounts=()
for dir in "$home" "$(dirname "$app")" "$(dirname "$HEARTH_SYNC_PROGRAM")" "$shots"; do
  case " ${mounts[*]} " in *" -v $dir:$dir "*) ;; *) mounts+=(-v "$dir:$dir");; esac
done
for look in light dark; do
  for screen in panel conflicts settings-account settings-folders settings-general; do
    # Values, not names: docker is reached through sudo on the test machine, which
    # does not pass the environment on. The app is ended after 40 s inside
    # the container if it never draws (a timeout outside would end only
    # the docker client).
    docker run --rm --network none --user "$(id -u):$(id -g)" \
      -v /etc/passwd:/etc/passwd:ro -v /etc/group:/etc/group:ro "${mounts[@]}" \
      -e HOME="$home" -e XDG_CONFIG_HOME="$config" -e XDG_CACHE_HOME="$home/cache" \
      -e XDG_DATA_HOME="$home/data" -e HEARTH_SYNC_PROGRAM="$HEARTH_SYNC_PROGRAM" -e GTK_A11Y=none \
      -e HEARTH_TEST_SHOT="$screen" -e HEARTH_TEST_LOOK="$look" -e HEARTH_TEST_OUT="$shots/$look-$screen.png" \
      "$image" timeout -s INT 40 xvfb-run -a -s "-screen 0 1600x1200x24 -nolisten tcp" dbus-run-session -- "$app"
  done
done
ls "$shots"
