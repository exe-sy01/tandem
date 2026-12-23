#!/bin/sh
# Portable POSIX build/install script for Tandem on Linux.
# Usage:
#   ./build.sh                 release build
#   ./build.sh test            run unit tests
#   ./build.sh harness         release build with harness hooks
#   ./build.sh voice           release build with optional local Whisper dictation
#   ./build.sh install         build and install binary, desktop entry, and icon
#   ./build.sh bundle          build a portable dist/tandem-linux-<arch>.tar.gz
#   ./build.sh uninstall       remove installed binary, desktop entry, and icon
#
# Environment variables:
#   PREFIX          Install prefix (default: "$HOME/.local")
#   DESTDIR         Staging root for packaging (default: empty)
#   CARGO_FEATURES  Extra Cargo features passed to release/install builds
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$SCRIPT_DIR"

export CARGO_TARGET_DIR="$SCRIPT_DIR/target"
WHAT=${1:-release}
CARGO_FEATURES=${CARGO_FEATURES:-}
PREFIX=${PREFIX:-"${HOME}/.local"}
DESTDIR=${DESTDIR:-}
BIN_DIR="${DESTDIR}${PREFIX}/bin"
APP_DIR="${DESTDIR}${PREFIX}/share/applications"
ICON_DIR="${DESTDIR}${PREFIX}/share/icons/hicolor/scalable/apps"

build_release() {
    if [ -n "$CARGO_FEATURES" ]; then
        cargo build --release --features "$CARGO_FEATURES"
    else
        cargo build --release
    fi
}

install_desktop() {
    src="$SCRIPT_DIR/packaging/tandem.desktop"
    dst="$APP_DIR/tandem.desktop"
    if [ -z "$DESTDIR" ] && [ -n "$PREFIX" ]; then
        exec_path="$BIN_DIR/tandem"
        awk -v p="$exec_path" '
            /^Exec=/ { print "Exec=\"" p "\""; next }
            /^TryExec=/ { print "TryExec=" p; next }
            { print }
        ' "$src" > "$dst"
        chmod 0644 "$dst"
    else
        install -m 0644 "$src" "$dst"
    fi
}

case "$WHAT" in
    test)
        if [ -n "$CARGO_FEATURES" ]; then
            cargo test --features "$CARGO_FEATURES"
        else
            cargo test
        fi
        ;;
    harness)
        cargo build --release --features harness
        ;;
    voice)
        cargo build --release --features voice
        ;;
    release)
        build_release
        ;;
    install)
        build_release
        install -d "$BIN_DIR" "$APP_DIR" "$ICON_DIR"
        install -m 0755 "$CARGO_TARGET_DIR/release/tandem" "$BIN_DIR/tandem"
        install_desktop
        install -m 0644 "$SCRIPT_DIR/packaging/tandem.svg" "$ICON_DIR/tandem.svg"
        if command -v update-desktop-database >/dev/null 2>&1; then
            update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
        fi
        if command -v gtk-update-icon-cache >/dev/null 2>&1; then
            gtk-update-icon-cache -f -t "${DESTDIR}${PREFIX}/share/icons/hicolor" >/dev/null 2>&1 || true
        fi
        printf 'Installed tandem to %s/tandem\n' "$BIN_DIR"
        printf 'Desktop entry: %s/tandem.desktop\n' "$APP_DIR"
        printf 'Icon: %s/tandem.svg\n' "$ICON_DIR"
        ;;
    bundle)
        build_release
        ARCH=$(uname -m)
        BUNDLE_NAME="tandem-linux-${ARCH}"
        STAGE="$SCRIPT_DIR/dist/$BUNDLE_NAME"
        rm -rf "$STAGE"
        mkdir -p "$STAGE"
        install -m 0755 "$CARGO_TARGET_DIR/release/tandem" "$STAGE/tandem"
        install -m 0644 "$SCRIPT_DIR/packaging/tandem.desktop" "$STAGE/tandem.desktop"
        install -m 0644 "$SCRIPT_DIR/packaging/tandem.svg" "$STAGE/tandem.svg"
        install -m 0755 "$SCRIPT_DIR/packaging/install-prebuilt.sh" "$STAGE/install.sh"
        cat > "$STAGE/README.txt" <<'EOF'
Tandem for Linux (prebuilt bundle)

Install into your application menu (~/.local):
  ./install.sh

Remove:
  ./install.sh --uninstall

Run without installing:
  ./tandem

System-wide install (optional):
  ./install.sh --prefix /usr/local

Notes:
- Requires Mesa/OpenGL, Wayland or X11 client libraries, and OpenSSL matching the build distro.
- Optional: git, xdg-utils, xdg-desktop-portal (plus your compositor backend), libsecret, and a native Chromium-based browser.
EOF
        tar -C "$SCRIPT_DIR/dist" -czf "$SCRIPT_DIR/dist/${BUNDLE_NAME}.tar.gz" "$BUNDLE_NAME"
        printf 'Created %s/dist/%s.tar.gz\n' "$SCRIPT_DIR" "$BUNDLE_NAME"
        ;;
    uninstall)
        rm -f "$BIN_DIR/tandem" "$APP_DIR/tandem.desktop" "$ICON_DIR/tandem.svg"
        if command -v update-desktop-database >/dev/null 2>&1; then
            update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
        fi
        printf 'Removed tandem from %s\n' "${DESTDIR}${PREFIX}"
        ;;
    *)
        printf 'Usage: %s [release|test|harness|voice|bundle|install|uninstall]\n' "$0" >&2
        exit 2
        ;;
esac
