#!/bin/bash
# ci/android-sign.sh KEYSTORE ENVFILE UNSIGNED_APK - signs the release APK
# (ci/lanes/android.sh release) with the Android release key, on the
# machine that holds the key and nowhere else: the key and its passwords
# never go to the test machine, GitHub or git.
#
#   KEYSTORE  the release keystore (.jks), the key the Expo builds used
#             (decision D8), so the APK installs over them
#   ENVFILE   its settings: HEARTH_ANDROID_KEY_ALIAS,
#             HEARTH_ANDROID_STORE_PASSWORD, HEARTH_ANDROID_KEY_PASSWORD
#   UNSIGNED_APK  app-release-unsigned.apk, with version.txt beside it
#
# apksigner runs in the native image (ci/images/native.Dockerfile, built
# here once if missing), with the keystore and the settings mounted
# read-only and the passwords passed to apksigner by environment
# variable, never on a command line. The APK is aligned, signed (v2 and
# v3; minSdk 29 needs no v1), verified, and written to
# .work/release/hearth-<version>-<build>.apk; the verification with the
# certificate's digests is printed and kept beside it.
set -euo pipefail
[ $# -eq 3 ] || { sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
root="$(cd "$(dirname "$0")/.." && pwd)"
key=$(realpath "$1"); envf=$(realpath "$2"); apk=$(realpath "$3")
for f in "$key" "$envf" "$apk" "$(dirname "$apk")/version.txt"; do [ -f "$f" ] || { echo "no $f" >&2; exit 2; }; done
version=$(sed -n 's/^Version=//p' "$(dirname "$apk")/version.txt")
build=$(sed -n 's/^Build=//p' "$(dirname "$apk")/version.txt")
[ -n "$version" ] && [ -n "$build" ] || { echo "version.txt names no Version and Build" >&2; exit 2; }
outdir=$root/.work/release
mkdir -p "$outdir"
name=hearth-$version-$build.apk

# The native image, tagged by its Dockerfile as testrun tags it on the test machine.
df=$(sha256sum "$root/ci/images/native.Dockerfile" | cut -c1-12)
image=hearth-native-runner:$df
if ! docker image inspect "$image" >/dev/null 2>&1; then
  echo "building $image (once)"
  /usr/local/bin/loadwait docker build -q -t "$image" -f "$root/ci/images/native.Dockerfile" "$root/ci/images" >/dev/null
fi

container=hearth-native-sign-$$
trap 'docker rm -f "$container" >/dev/null 2>&1 || true' EXIT
docker run --rm --name "$container" --network none --user "$(id -u):$(id -g)" \
  -v "$key:/key/release.jks:ro" -v "$envf:/key/release.env:ro" \
  -v "$apk:/in/unsigned.apk:ro" -v "$outdir:/out" \
  -e NAME="$name" "$image" bash -c '
    set -euo pipefail
    set -a; . /key/release.env; set +a
    : "${HEARTH_ANDROID_KEY_ALIAS:?}" "${HEARTH_ANDROID_STORE_PASSWORD:?}" "${HEARTH_ANDROID_KEY_PASSWORD:?}"
    work=$(mktemp -d /out/.sign.XXXXXX)
    zipalign -f -p 4 /in/unsigned.apk "$work/aligned.apk"
    apksigner sign --ks /key/release.jks --ks-key-alias "$HEARTH_ANDROID_KEY_ALIAS" \
      --ks-pass env:HEARTH_ANDROID_STORE_PASSWORD --key-pass env:HEARTH_ANDROID_KEY_PASSWORD \
      --v1-signing-enabled false --v2-signing-enabled true --v3-signing-enabled true \
      --out "$work/signed.apk" "$work/aligned.apk"
    apksigner verify --verbose --print-certs "$work/signed.apk" | grep -v "^WARNING" > "/out/$NAME.verify.txt"
    mv "$work/signed.apk" "/out/$NAME"
    rm -rf "$work"
  '
cat "$outdir/$name.verify.txt"
echo "signed: $outdir/$name"
