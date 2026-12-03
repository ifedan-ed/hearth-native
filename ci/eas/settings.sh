# ci/eas/settings.sh - sourced by ci/eas-run.sh and ci/eas-fetch.sh: the
# EAS account's settings and the one way eas-cli is called. The settings
# are in release/eas.env (not in the public copy); every one is required
# and nothing has a default.
#   EAS_OWNER       the Expo account the project belongs to
#   EAS_SLUG        the project's name there
#   EAS_PROJECT_ID  its id (eas project:info)
#   EAS_TOKEN_FILE  a file holding an access token of that account
#   EAS_CLI         the eas-cli version every call uses
: "${here:?settings.sh is sourced with here set to the checkout}"
[ -f "$here/release/eas.env" ] || { echo "no release/eas.env: EAS jobs start from the main copy, not the public one" >&2; exit 1; }
# shellcheck source=/dev/null
. "$here/release/eas.env"
: "${EAS_OWNER:?release/eas.env}" "${EAS_SLUG:?release/eas.env}" "${EAS_PROJECT_ID:?release/eas.env}"
: "${EAS_TOKEN_FILE:?release/eas.env}" "${EAS_CLI:?release/eas.env}"

# eas-cli at the pinned version, signed in by the token alone.
eas() {
  EXPO_TOKEN=$(cat "$EAS_TOKEN_FILE") NODE_NO_WARNINGS=1 npx --yes "eas-cli@$EAS_CLI" "$@"
}

# The files eas-cli needs in the folder it runs in to find its project
# (an app.json, and a package with no dependencies and its lock file),
# written into DIR. Nothing of Expo is in the apps: these exist
# only in the upload and beside fetched results.
eas_project_files() {
  jq -n --arg owner "$EAS_OWNER" --arg slug "$EAS_SLUG" --arg id "$EAS_PROJECT_ID" \
    '{expo: {name: "Hearth native CI", slug: $slug, owner: $owner, version: "0.0.0",
      extra: {eas: {projectId: $id}}}}' > "$1/app.json"
  echo '{"name": "hearth-native-ci", "version": "0.0.0", "private": true}' > "$1/package.json"
  echo '{"name": "hearth-native-ci", "version": "0.0.0", "lockfileVersion": 3, "requires": true,
    "packages": {"": {"name": "hearth-native-ci", "version": "0.0.0"}}}' > "$1/package-lock.json"
}
