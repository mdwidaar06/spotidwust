#!/usr/bin/env bash
# Builds dist/*.dmg for macOS (one universal app for Apple Silicon and Intel).
#
# With an Apple Developer ID (secrets APPLE_CERTIFICATE, APPLE_CERTIFICATE_PASSWORD
# and APPLE_SIGNING_IDENTITY, plus APPLE_ID, APPLE_PASSWORD and APPLE_TEAM_ID for
# notarisation), cargo-packager signs, notarises and staples the app, then
# builds and signs the DMG.
#
# Without one, the app gets an ad-hoc signature. Apple Silicon needs one to run
# at all. Then the DMG is made here with a link to Applications for drag-install.
set -euo pipefail
cd "$(dirname "$0")/.."
config="${1:-packaging/ci.json}"

if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  cargo packager -c "$config" -f dmg -v
  exit 0
fi

cargo packager -c "$config" -f app -v
app=dist/Spotidwid.app
# By its name, not by this build alone: macOS keeps what a person allowed
# (hearing Soloist, for the visualisers) by this, and would ask after every update.
codesign --force --sign - --requirements '=designated => identifier "com.dwidar.spotidwid"' "$app"
codesign --verify --strict --verbose=2 "$app"

stage="$(mktemp -d)"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
rm -f dist/Spotidwid.dmg
# Left to itself, hdiutil can make the image too small for the app ("No space left
# on device"), so it's told the size: the app's and some. Empty room packs to nothing.
room="$(($(du -sm "$stage" | cut -f1) * 5 / 4 + 40))"
df -h "$stage" .
# hdiutil sometimes fails with "Resource busy" on CI machines; try a few times.
for attempt in 1 2 3; do
  if hdiutil create -volname Spotidwid -srcfolder "$stage" -size "${room}m" -ov -format UDZO dist/Spotidwid.dmg; then
    break
  fi
  [[ $attempt == 3 ]] && exit 1
  sleep $((attempt * 5))
done
rm -rf "$stage"
