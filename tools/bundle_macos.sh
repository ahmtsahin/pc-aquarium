#!/usr/bin/env bash
# Builds the macOS release binary (without local paths embedded) and packages PC Aquarium.app.
#
# Usage:  ./tools/bundle_macos.sh [output_dir]
#         UNIVERSAL=1 ./tools/bundle_macos.sh [output_dir]
#
# Produces <output_dir>/PC Aquarium.app (defaults to target/release) and, next to it, the zip to
# publish: pc-aquarium-<version>-macos-<arch>.zip.
#
# With UNIVERSAL=1 the program is built twice, for Apple Silicon and for Intel, and the two are
# joined into one that runs on both (<arch> is then "universal"). Both targets must be installed:
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT_DIR="${1:-$ROOT/target/release}"
mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"

SEP=$'\x1f'
MAPS=("$HOME=home")
if [[ -n "${CARGO_HOME:-}" ]]; then MAPS+=("$CARGO_HOME=tools"); fi
if [[ -n "${RUSTUP_HOME:-}" ]]; then MAPS+=("$RUSTUP_HOME=tools"); fi
MAPS+=("$ROOT=.")

RUSTFLAGS_JOINED=""
for m in "${MAPS[@]}"; do
    flag="--remap-path-prefix=$m"
    if [[ -z "$RUSTFLAGS_JOINED" ]]; then
        RUSTFLAGS_JOINED="$flag"
    else
        RUSTFLAGS_JOINED="${RUSTFLAGS_JOINED}${SEP}${flag}"
    fi
done
export CARGO_ENCODED_RUSTFLAGS="$RUSTFLAGS_JOINED"

if [[ "${UNIVERSAL:-}" == "1" ]]; then
    ARCH="universal"
    SLICES=()
    for target in aarch64-apple-darwin x86_64-apple-darwin; do
        cargo build --release --locked --manifest-path "$ROOT/Cargo.toml" --target "$target"
        SLICES+=("$ROOT/target/$target/release/pc-aquarium")
    done
    BIN="$ROOT/target/release/pc-aquarium-universal"
    mkdir -p "$(dirname "$BIN")"
    lipo -create -output "$BIN" "${SLICES[@]}"
else
    ARCH="$(uname -m)"
    cargo build --release --locked --manifest-path "$ROOT/Cargo.toml"
    BIN="$ROOT/target/release/pc-aquarium"
fi
VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n1)"
APP_DIR="$OUT_DIR/PC Aquarium.app"
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"

cp "$BIN" "$APP_DIR/Contents/MacOS/pc-aquarium"
chmod +x "$APP_DIR/Contents/MacOS/pc-aquarium"
cp "$ROOT/LICENSE" "$ROOT/THIRD-PARTY.md" "$APP_DIR/Contents/Resources/"

cat > "$APP_DIR/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>PC Aquarium</string>
    <key>CFBundleExecutable</key>
    <string>pc-aquarium</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>com.pcaquarium.app</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>PC Aquarium</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSSupportsAutomaticGraphicsSwitching</key>
    <true/>
    <key>LSEnvironment</key>
    <dict>
        <key>MallocSpaceEfficient</key>
        <string>1</string>
    </dict>
    <key>NSHumanReadableCopyright</key>
    <string>MIT License</string>
</dict>
</plist>
PLIST

if command -v iconutil >/dev/null 2>&1; then
    WORK="$(mktemp -d)"
    ICONSET="$WORK/AppIcon.iconset"
    mkdir -p "$ICONSET"
    for spec in \
        "64:icon_32x32@2x.png" \
        "128:icon_128x128.png" \
        "256:icon_128x128@2x.png" \
        "256:icon_256x256.png" \
        "512:icon_256x256@2x.png" \
        "512:icon_512x512.png" \
        "1024:icon_512x512@2x.png"; do
        sz="${spec%%:*}"
        name="${spec#*:}"
        "$BIN" --size "${sz}x${sz}" --icon "$ICONSET/$name"
    done
    sips -z 32 32 "$ICONSET/icon_32x32@2x.png" --out "$ICONSET/icon_32x32.png" >/dev/null
    cp "$ICONSET/icon_32x32.png" "$ICONSET/icon_16x16@2x.png"
    sips -z 16 16 "$ICONSET/icon_32x32@2x.png" --out "$ICONSET/icon_16x16.png" >/dev/null
    iconutil -c icns "$ICONSET" -o "$APP_DIR/Contents/Resources/AppIcon.icns"
    rm -rf "$WORK"
fi

if command -v codesign >/dev/null 2>&1; then
    codesign --force --deep --sign - "$APP_DIR"
fi

# The zip to publish. ditto packs the app the way Finder does, so the program stays executable
# and the signature still verifies after unpacking.
ZIP="$OUT_DIR/pc-aquarium-$VERSION-macos-$ARCH.zip"
rm -f "$ZIP"
ditto -c -k --keepParent "$APP_DIR" "$ZIP"

echo "Built $APP_DIR ($VERSION)"
echo "Built $ZIP"
