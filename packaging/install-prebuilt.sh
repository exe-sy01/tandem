#!/bin/sh
# Installer for a prebuilt Tandem Linux bundle (no Rust toolchain required).
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
PREFIX=${PREFIX:-"$HOME/.local"}
UNINSTALL=0

while [ $# -gt 0 ]; do
    case "$1" in
        --uninstall) UNINSTALL=1 ;;
        --prefix)
            shift
            [ $# -gt 0 ] || { printf 'Error: --prefix requires a path\n' >&2; exit 2; }
            PREFIX=$1
            ;;
        --prefix=*) PREFIX=${1#--prefix=} ;;
        --help|-h)
            printf 'Usage: %s [--prefix PATH] [--uninstall]\n' "$0"
            exit 0
            ;;
        *)
            printf 'Unknown option: %s\n' "$1" >&2
            exit 2
            ;;
    esac
    shift
done

BIN_DIR="$PREFIX/bin"
APP_DIR="$PREFIX/share/applications"
ICON_DIR="$PREFIX/share/icons/hicolor/scalable/apps"

if [ "$UNINSTALL" -eq 1 ]; then
    rm -f "$BIN_DIR/tandem" "$APP_DIR/tandem.desktop" "$ICON_DIR/tandem.svg"
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
    fi
    printf 'Removed tandem from %s\n' "$PREFIX"
    exit 0
fi

install -d "$BIN_DIR" "$APP_DIR" "$ICON_DIR"
install -m 0755 "$SCRIPT_DIR/tandem" "$BIN_DIR/tandem"
awk -v p="$BIN_DIR/tandem" '
    /^Exec=/ { print "Exec=\"" p "\""; next }
    /^TryExec=/ { print "TryExec=" p; next }
    { print }
' "$SCRIPT_DIR/tandem.desktop" > "$APP_DIR/tandem.desktop"
chmod 0644 "$APP_DIR/tandem.desktop"
install -m 0644 "$SCRIPT_DIR/tandem.svg" "$ICON_DIR/tandem.svg"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi

printf 'Installed Tandem to %s/tandem\n' "$BIN_DIR"
printf 'Launch Tandem from your application menu or run: %s/tandem\n' "$BIN_DIR"
