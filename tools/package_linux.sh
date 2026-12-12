#!/usr/bin/env bash
# Builds the Linux release binary (without local paths embedded) and packs it as a tar.gz.
#
# Usage:  ./tools/package_linux.sh [output_dir]
#
# Produces <output_dir>/pc-aquarium-<version>-linux-<arch>.tar.gz (defaults to target/release)
# holding the program, a desktop entry, the icon and the license texts.
#
# The program needs a C library (glibc) at least as new as the one on the machine it was built
# on, so build on the oldest distribution you want it to run on.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
OUT_DIR="${1:-$TARGET_DIR/release}"
mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"

# When several prefixes match a path, the last one given wins: general ones first.
SEP=$'\x1f'
MAPS=("$HOME=home")
if [[ -n "${CARGO_HOME:-}" ]]; then MAPS+=("$CARGO_HOME=tools"); fi
if [[ -n "${RUSTUP_HOME:-}" ]]; then MAPS+=("$RUSTUP_HOME=tools"); fi
MAPS+=("$ROOT=.")
if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then MAPS+=("$CARGO_TARGET_DIR=target"); fi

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

cargo build --release --locked --manifest-path "$ROOT/Cargo.toml"

BIN="$TARGET_DIR/release/pc-aquarium"
VERSION="$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n1)"
NAME="pc-aquarium-$VERSION-linux-$(uname -m)"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$STAGE/$NAME"

install -m 755 "$BIN" "$STAGE/$NAME/pc-aquarium"
"$BIN" --size 256x256 --icon "$STAGE/$NAME/pc-aquarium.png"
install -m 644 "$ROOT/LICENSE" "$ROOT/THIRD-PARTY.md" "$STAGE/$NAME/"

# The entry for the application menu. It expects the program on the PATH and the icon in the
# icon theme (see "Linux" in the README for where to copy them).
cat > "$STAGE/$NAME/pc-aquarium.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=PC Aquarium
Comment=Every running program is a fish
Comment[tr]=Çalışan her program bir balık
Exec=pc-aquarium
Icon=pc-aquarium
Terminal=false
Categories=System;Monitor;
Keywords=aquarium;wallpaper;system monitor;
StartupWMClass=pc-aquarium
DESKTOP
chmod 644 "$STAGE/$NAME/pc-aquarium.desktop" "$STAGE/$NAME/pc-aquarium.png"

# Owner and group are written as root so that the archive does not carry the builder's name.
tar -C "$STAGE" --owner=0 --group=0 --numeric-owner -czf "$OUT_DIR/$NAME.tar.gz" "$NAME"

echo "Built $OUT_DIR/$NAME.tar.gz"
