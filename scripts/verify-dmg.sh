#!/usr/bin/env bash
# Verify the files users install, including the minimum OS encoded in both binaries.
set -euo pipefail

if [[ $# != 1 || ! -f "$1" ]]; then
  echo "Usage: $0 Nido.dmg" >&2
  exit 1
fi

mount_dir="$(mktemp -d)"
cleanup() {
  hdiutil detach "$mount_dir" >/dev/null || return 1
  rmdir "$mount_dir"
}
hdiutil verify "$1"
hdiutil attach -readonly -nobrowse -mountpoint "$mount_dir" "$1"
trap cleanup EXIT
product="$(node -p "require('./src-tauri/tauri.conf.json').productName")"
app="$mount_dir/$product.app/Contents"
main="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$app/Info.plist")"
version="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$app/Info.plist")"
[[ "$version" == "$(node -p "require('./package.json').version")" ]]
# The bundle must carry a sealed, consistent signature (ad-hoc is enough); otherwise Gatekeeper
# reports a downloaded app as "damaged" instead of offering "Open Anyway".
codesign --verify --deep --strict "$mount_dir/$product.app"
for executable in "$main" llama-server; do
  binary="$app/MacOS/$executable"
  test -x "$binary"
  lipo "$binary" -verify_arch arm64
  minimum="$(xcrun vtool -arch arm64 -show-build "$binary" | awk '/minos/ {print $2}')"
  echo "$executable requires macOS $minimum"
  [[ "$minimum" =~ ^[0-9]+([.][0-9]+)*$ ]]
  awk -v os="$minimum" 'BEGIN {exit !(os + 0 <= 13.0)}'
done
"$app/MacOS/llama-server" --version
for notice in LICENSE-MIT LICENSE-APACHE THIRD_PARTY_NOTICES.md; do
  test -s "$app/Resources/$notice"
done
