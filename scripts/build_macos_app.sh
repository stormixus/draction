#!/bin/sh
# Build an unsigned macOS .app bundle for draction-native (step 9-3).
#
# Plain shell plus the macOS system tools only (cargo, sips, iconutil,
# plutil): no new global tools, no signing, no notarisation, no install into
# /Applications, no login items, no launchctl.
#
# Usage:
#   scripts/build_macos_app.sh [--skip-build] [--binary PATH]
#
#     --skip-build   do not run cargo; bundle the binary that already exists
#     --binary PATH  bundle this binary instead of target/release/draction-native
#                    (the test suite uses it to bundle the fast debug build)
#
# Output: target/bundle/Draction.app
#
# The app must work with its working directory at / and when started with
# `open`: it never reads the working directory (the runtime resolves
# ~/Draction or DRACTION_BASE_DIR), so nothing here has to set one.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
MANIFEST="$ROOT/apps/draction-native/Cargo.toml"
SRC="$ROOT/apps/draction-native/src"
ASSETS="$ROOT/apps/draction-native/assets"
HEAD_PNG="$ASSETS/draky_head.png"
TAURI_CONF="$ROOT/apps/draction-desktop/src-tauri/tauri.conf.json"
APP="$ROOT/target/bundle/Draction.app"
BUNDLE_ID="com.draction.native"
EXEC_NAME="Draction"
MIN_MACOS="13.0"

die() {
    echo "build_macos_app: $1" >&2
    exit 1
}

SKIP_BUILD=0
BIN_OVERRIDE=""
while [ $# -gt 0 ]; do
    case "$1" in
        --skip-build) SKIP_BUILD=1 ;;
        --binary)
            shift
            BIN_OVERRIDE="${1:-}"
            [ -n "$BIN_OVERRIDE" ] || die "--binary needs a path"
            ;;
        *) die "unknown argument: $1" ;;
    esac
    shift
done

# 1. The binary to bundle.
if [ "$SKIP_BUILD" -eq 0 ]; then
    echo "== cargo build --release -p draction-native"
    (cd "$ROOT" && cargo build --release -p draction-native)
fi
BIN="${BIN_OVERRIDE:-$ROOT/target/release/draction-native}"
[ -f "$BIN" ] || die "no binary at $BIN (run the script without --skip-build first)"

# 2. The version comes from the crate manifest's [package] section.
VERSION=$(awk -F'"' '/^\[package\]/{pkg=1; next} /^\[/{pkg=0} pkg && /^version = /{print $2; exit}' "$MANIFEST")
[ -n "$VERSION" ] || die "could not read the version from $MANIFEST"

# 3. The bundle id must differ from the Tauri app's, so LaunchServices keeps
#    the two apart. (The launch-at-login LaunchAgent label is com.draction.native
#    too, per the step-5 spec; launchd agent labels and bundle ids are separate
#    namespaces, so the shared string is intentional.)
TAURI_ID=$(sed -n 's/.*"identifier"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$TAURI_CONF" | head -n 1)
[ -n "$TAURI_ID" ] || die "could not read the Tauri identifier from $TAURI_CONF"
[ "$TAURI_ID" != "$BUNDLE_ID" ] || die "bundle id $BUNDLE_ID collides with the Tauri app"

# 4. The skeleton.
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/$EXEC_NAME"
chmod +x "$APP/Contents/MacOS/$EXEC_NAME"

# 5. Info.plist.
#
# LSUIElement is deliberately NOT set. The app is a regular windowed app: the
# main window opens at SettingsLoaded, the Dock icon has a reopen handler
# (src/platform/dock.rs) and the macOS app menu is installed (src/tray.rs).
# LSUIElement would hide the Dock icon and the menu bar and break all three;
# the tray icon is an addition, not the primary UI.
#
# No usage-description strings: the app touches no TCC-protected resource (no
# camera, microphone, photos, contacts, calendars, location or AppleEvents).
# It only writes under ~/Draction (or DRACTION_BASE_DIR), which needs no prompt.
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>CFBundleExecutable</key>
	<string>$EXEC_NAME</string>
	<key>CFBundleIdentifier</key>
	<string>$BUNDLE_ID</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundleName</key>
	<string>$EXEC_NAME</string>
	<key>CFBundleDisplayName</key>
	<string>$EXEC_NAME</string>
	<key>CFBundleIconFile</key>
	<string>$EXEC_NAME</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$VERSION</string>
	<key>CFBundleVersion</key>
	<string>$VERSION</string>
	<key>LSMinimumSystemVersion</key>
	<string>$MIN_MACOS</string>
	<key>NSHighResolutionCapable</key>
	<true/>
</dict>
</plist>
PLIST

# 6. The icon: the Draky head cropped for the sidebar brand, upscaled into the
#    iconset with sips and packed with iconutil. The head is 261 px, so the
#    512 and 1024 sizes are upscaled and read a little soft at those sizes.
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
ICONSET="$TMP/Draction.iconset"
mkdir -p "$ICONSET"
make_icon() {
    sips -z "$1" "$1" "$HEAD_PNG" --out "$ICONSET/$2.png" >/dev/null
}
make_icon 16 icon_16x16
make_icon 32 icon_16x16@2x
make_icon 32 icon_32x32
make_icon 64 icon_32x32@2x
make_icon 128 icon_128x128
make_icon 256 icon_128x128@2x
make_icon 256 icon_256x256
make_icon 512 icon_256x256@2x
make_icon 512 icon_512x512
make_icon 1024 icon_512x512@2x
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/$EXEC_NAME.icns"

# 7. The assets (64 sprite frames, the Lottie file, the head, the tray icon)
#    are embedded in the binary with include_bytes!, so the bundle needs no
#    copies. If an embedding site ever disappears, copy the asset directories
#    into Resources instead of shipping a binary that cannot find them.
if grep -q 'include_bytes!' "$SRC/overlay/sprite.rs" &&
    grep -q 'include_bytes!' "$SRC/overlay/lottie/mod.rs"; then
    echo "== the assets are embedded in the binary; nothing to copy"
else
    echo "== an asset is no longer embedded; copying it into Resources" >&2
    cp -R "$ASSETS/draky" "$ASSETS/draky-lottie" "$APP/Contents/Resources/"
fi

# 8. The checks.
plutil -lint "$APP/Contents/Info.plist"
[ -x "$APP/Contents/MacOS/$EXEC_NAME" ] || die "the executable is missing or not executable"
[ -f "$APP/Contents/Resources/$EXEC_NAME.icns" ] || die "the icon is missing"
[ "$(head -c 4 "$APP/Contents/Resources/$EXEC_NAME.icns")" = "icns" ] || die "the icon is not an icns file"

echo "== $APP"
echo "   version $VERSION, bundle id $BUNDLE_ID, min macOS $MIN_MACOS, unsigned"