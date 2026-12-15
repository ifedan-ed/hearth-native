#!/bin/bash
# ci/android-sign.sh KEYSTORE ENVFILE UNSIGNED_APK MACHINE - signs the release APK
# (ci/lanes/android.sh release) with the Android release key, on the
# machine that holds the key and nowhere else: the key and its passwords
# never go to a test machine, GitHub or git.
#
#   KEYSTORE  the release keystore (.jks), the key the Expo builds used
#             (decision D8), so the APK installs over them
#   ENVFILE   its settings: HEARTH_ANDROID_KEY_ALIAS,
#             HEARTH_ANDROID_STORE_PASSWORD, HEARTH_ANDROID_KEY_PASSWORD
#   UNSIGNED_APK  app-release-unsigned.apk, with version.txt beside it
#   MACHINE   an x86run settings file (its host and ssh key lines): the
#             test machine that aligns the APK and hands out apksigner
#
# Nothing is built or run in a build image on this server, and the key
# never leaves it. So the two halves are done where each may be: the
# unsigned APK is aligned (zipalign) on the test machine, in its native
# runner image (the one its Android lane uses, tagged by
# ci/images/native.Dockerfile's hash) with no network, and comes back;
# apksigner, a Java program, is copied out of that same image once (kept
# in .work/tools/apksigner-<hash>.jar) and run here with this server's
# Java, the passwords passed by environment variable, never on a command
# line. The APK is signed (v2 and v3; minSdk 29 needs no v1), verified,
# and written to .work/release/hearth-<version>-<build>.apk; the
# verification with the certificate's digests is printed and kept beside
# it. A machine that cannot be reached, or has no such image, fails the
# signing: there is no local image to fall back on.
set -euo pipefail
[ $# -eq 4 ] || { sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
root="$(cd "$(dirname "$0")/.." && pwd)"
key=$(realpath "$1"); envf=$(realpath "$2"); apk=$(realpath "$3"); machine=$(realpath "$4")
for f in "$key" "$envf" "$apk" "$machine" "$(dirname "$apk")/version.txt"; do [ -f "$f" ] || { echo "no $f" >&2; exit 2; }; done
version=$(sed -n 's/^Version=//p' "$(dirname "$apk")/version.txt")
build=$(sed -n 's/^Build=//p' "$(dirname "$apk")/version.txt")
[ -n "$version" ] && [ -n "$build" ] || { echo "version.txt names no Version and Build" >&2; exit 2; }
outdir=$root/.work/release
mkdir -p "$outdir"
name=hearth-$version-$build.apk

# The runner's settings: its <RUNNER>_HOST and <RUNNER>_SSH_KEY lines.
host=$(sed -n 's/^[A-Z0-9]*_HOST=//p' "$machine")
ssh_key=$(sed -n 's/^[A-Z0-9]*_SSH_KEY=//p' "$machine")
[ -n "$host" ] || { echo "$machine names no host" >&2; exit 2; }
opts=(-o BatchMode=yes -o ConnectTimeout=10)
[ -n "$ssh_key" ] && opts+=(-i "$ssh_key" -o IdentitiesOnly=yes)
hash=$(sha256sum "$root/ci/images/native.Dockerfile" | cut -c1-12)
image=hearth-ci-runner-native-native:$hash
ssh "${opts[@]}" -n "$host" "sudo -n docker image inspect $image >/dev/null 2>&1" || { echo "no $image on $host" >&2; exit 1; }

# apksigner out of the image, once per image.
jar=$root/.work/tools/apksigner-$hash.jar
if [ ! -s "$jar" ]; then
  mkdir -p "$(dirname "$jar")"
  # The jar beside the image's apksigner, wherever its build tools are.
  inner='cat "$(dirname "$(readlink -f "$(command -v apksigner)")")/lib/apksigner.jar"'
  ssh "${opts[@]}" -n "$host" "sudo -n docker run --rm --network none $image bash -c $(printf '%q' "$inner")" > "$jar.part"
  java -jar "$jar.part" version >/dev/null 2>&1 || { echo "apksigner.jar did not come over whole" >&2; rm -f "$jar.part"; exit 1; }
  mv "$jar.part" "$jar"
fi

work=$(mktemp -d "$outdir/.sign.XXXXXX")
trap 'rm -rf "$work"' EXIT
# Aligned on the machine: the APK in by ssh's standard input, out by its output.
ssh "${opts[@]}" "$host" "set -e; d=\$(mktemp -d); trap 'rm -rf \$d' EXIT; cat > \$d/unsigned.apk; chmod 755 \$d; chmod 644 \$d/unsigned.apk
  sudo -n docker run --rm --network none -v \$d:/w $image bash -c 'zipalign -f -p 4 /w/unsigned.apk /tmp/aligned.apk && cat /tmp/aligned.apk'" < "$apk" > "$work/aligned.apk"
# A cut-off copy has no central directory at its end.
unzip -Z1 "$work/aligned.apk" >/dev/null 2>&1 || { echo "the aligned APK did not come back whole" >&2; exit 1; }

(
  set -a; . "$envf"; set +a
  : "${HEARTH_ANDROID_KEY_ALIAS:?}" "${HEARTH_ANDROID_STORE_PASSWORD:?}" "${HEARTH_ANDROID_KEY_PASSWORD:?}"
  java -jar "$jar" sign --ks "$key" --ks-key-alias "$HEARTH_ANDROID_KEY_ALIAS" \
    --ks-pass env:HEARTH_ANDROID_STORE_PASSWORD --key-pass env:HEARTH_ANDROID_KEY_PASSWORD \
    --v1-signing-enabled false --v2-signing-enabled true --v3-signing-enabled true \
    --out "$work/signed.apk" "$work/aligned.apk"
)
java -jar "$jar" verify --verbose --print-certs "$work/signed.apk" | grep -v "^WARNING" > "$outdir/$name.verify.txt"
mv "$work/signed.apk" "$outdir/$name"
cat "$outdir/$name.verify.txt"
echo "signed: $outdir/$name"
