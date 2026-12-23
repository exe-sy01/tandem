#!/bin/sh
# Friendly one-command installer for Tandem on Linux.
# Auto-detects your distro, offers to install dependencies (and Rust if missing),
# builds Tandem, and adds it to your application menu.
#
# Usage:
#   ./install.sh                  build & install to ~/.local
#   ./install.sh --voice          also enable local Whisper microphone dictation
#   ./install.sh --prefix PATH    install to a custom prefix (default: ~/.local)
#   ./install.sh --skip-deps      skip checking/installing system packages
#   ./install.sh --yes            do not prompt before installing packages
#   ./install.sh --uninstall      remove installed binary, desktop entry, and icon
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$SCRIPT_DIR"

PREFIX=${PREFIX:-"$HOME/.local"}
VOICE=0
SKIP_DEPS=0
ASSUME_YES=0
UNINSTALL=0

while [ $# -gt 0 ]; do
    case "$1" in
        --voice) VOICE=1 ;;
        --skip-deps) SKIP_DEPS=1 ;;
        --yes|-y) ASSUME_YES=1 ;;
        --uninstall) UNINSTALL=1 ;;
        --prefix)
            shift
            if [ $# -eq 0 ]; then
                printf 'Error: --prefix requires a path\n' >&2
                exit 2
            fi
            PREFIX=$1
            ;;
        --prefix=*) PREFIX=${1#--prefix=} ;;
        --help|-h)
            sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *)
            printf 'Unknown option: %s (try --help)\n' "$1" >&2
            exit 2
            ;;
    esac
    shift
done

if [ "$UNINSTALL" -eq 1 ]; then
    PREFIX="$PREFIX" exec "$SCRIPT_DIR/build.sh" uninstall
fi

ask() {
    if [ "$ASSUME_YES" -eq 1 ]; then
        return 0
    fi
    if [ ! -t 0 ]; then
        return 1
    fi
    printf '%s [Y/n] ' "$1"
    read -r ans || return 1
    case "$ans" in
        ""|y|Y|yes|YES) return 0 ;;
        *) return 1 ;;
    esac
}

run_priv() {
    if [ "$(id -u)" -eq 0 ]; then
        "$@"
    elif command -v sudo >/dev/null 2>&1; then
        sudo "$@"
    elif command -v doas >/dev/null 2>&1; then
        doas "$@"
    else
        printf 'Please run as root (no sudo or doas found): %s\n' "$*" >&2
        return 1
    fi
}

detect_distro() {
    if [ ! -r /etc/os-release ]; then
        echo "unknown"
        return
    fi
    # shellcheck disable=SC1091
    . /etc/os-release
    for token in "${ID:-}" ${ID_LIKE:-}; do
        case "$token" in
            arch|cachyos|endeavouros|manjaro|garuda) echo "arch"; return ;;
            debian|ubuntu|linuxmint|pop|elementary|zorin) echo "debian"; return ;;
            fedora|rhel|centos|nobara|bazzite) echo "fedora"; return ;;
            opensuse*|suse|sles) echo "opensuse"; return ;;
        esac
    done
    echo "unknown"
}

install_deps() {
    distro=$(detect_distro)
    case "$distro" in
        arch)
            pkgs="base-devel pkgconf openssl wayland mesa libxkbcommon libxkbcommon-x11 libx11 libxcursor libxi libxrandr git xdg-utils xdg-desktop-portal libsecret noto-fonts"
            [ "$VOICE" -eq 1 ] && pkgs="$pkgs alsa-lib cmake clang"
            cmd="pacman -Syu --needed --noconfirm $pkgs"
            ;;
        debian)
            pkgs="build-essential pkg-config libssl-dev libwayland-dev libgl1 libegl1 libgl1-mesa-dri libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libwayland-egl1 libwayland-cursor0 libx11-6 libxcursor1 libxi6 libxrandr2 git xdg-utils xdg-desktop-portal libsecret-tools fonts-noto-core"
            [ "$VOICE" -eq 1 ] && pkgs="$pkgs libasound2-dev cmake clang libclang-dev"
            cmd="apt-get install -y $pkgs"
            ;;
        fedora)
            pkgs="gcc pkgconf-pkg-config openssl-devel wayland-devel mesa-libGL mesa-libEGL mesa-dri-drivers libxkbcommon libxkbcommon-x11 libwayland-client libwayland-egl libwayland-cursor libX11 libXcursor libXi libXrandr git xdg-utils xdg-desktop-portal libsecret google-noto-sans-fonts"
            [ "$VOICE" -eq 1 ] && pkgs="$pkgs alsa-lib-devel cmake clang clang-devel"
            cmd="dnf install -y $pkgs"
            ;;
        opensuse)
            pkgs="gcc pkg-config libopenssl-devel wayland-devel Mesa-libGL1 Mesa-libEGL1 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libX11-6 libXcursor1 libXi6 libXrandr2 git xdg-utils xdg-desktop-portal libsecret-tools noto-sans-fonts"
            [ "$VOICE" -eq 1 ] && pkgs="$pkgs alsa-devel cmake clang"
            cmd="zypper --non-interactive install $pkgs"
            ;;
        *)
            printf 'Could not detect your package manager automatically.\n'
            printf 'Install the dependencies listed in README.md, then re-run:\n'
            printf '  ./install.sh --skip-deps\n'
            return 0
            ;;
    esac

    printf '\nDetected distro family: %s\n' "$distro"
    printf 'Will run: %s\n' "$cmd"
    if ask "Install system dependencies now?"; then
        if [ "$distro" = "debian" ]; then
            run_priv apt-get update
        fi
        # shellcheck disable=SC2086
        run_priv $cmd
    else
        printf 'Skipping system package install.\n'
    fi
}

ensure_rust() {
    if [ -x "$HOME/.cargo/bin/cargo" ] && ! command -v cargo >/dev/null 2>&1; then
        PATH="$HOME/.cargo/bin:$PATH"
        export PATH
    fi
    if command -v cargo >/dev/null 2>&1 && command -v rustc >/dev/null 2>&1; then
        ver=$(rustc --version | awk '{print $2}')
        printf 'Found Rust %s\n' "$ver"
        return 0
    fi
    if command -v rustup >/dev/null 2>&1; then
        printf 'Configuring Rust stable toolchain via rustup...\n'
        rustup default stable
        PATH="$HOME/.cargo/bin:$PATH"
        export PATH
        return 0
    fi
    printf '\nRust (cargo) is required to build Tandem.\n'
    if command -v curl >/dev/null 2>&1 && ask "Install Rust (stable) via rustup.rs now?"; then
        curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
        PATH="$HOME/.cargo/bin:$PATH"
        export PATH
    else
        printf 'Install Rust from https://rustup.rs (version 1.85+ required), then re-run ./install.sh\n' >&2
        exit 1
    fi
}

printf '=== Tandem Linux Installer ===\n'
if [ "$SKIP_DEPS" -eq 0 ]; then
    install_deps
fi
ensure_rust

if [ "$VOICE" -eq 1 ]; then
    export CARGO_FEATURES="${CARGO_FEATURES:+$CARGO_FEATURES,}voice"
fi

printf '\nBuilding and installing Tandem to %s...\n' "$PREFIX"
PREFIX="$PREFIX" "$SCRIPT_DIR/build.sh" install

printf '\n=== Tandem is installed ===\n'
printf 'You can launch Tandem from your application menu or run:\n  %s/bin/tandem\n' "$PREFIX"

case ":${PATH}:" in
    *:"${PREFIX}/bin":*) ;;
    *)
        printf '\nTip: %s/bin is not in your PATH yet. Add this to your shell profile:\n' "$PREFIX"
        printf '  export PATH="%s/bin:$PATH"\n' "$PREFIX"
        ;;
esac

if ! command -v google-chrome >/dev/null 2>&1 \
    && ! command -v google-chrome-stable >/dev/null 2>&1 \
    && ! command -v chromium >/dev/null 2>&1 \
    && ! command -v chromium-browser >/dev/null 2>&1 \
    && ! command -v brave-browser >/dev/null 2>&1 \
    && ! command -v brave >/dev/null 2>&1; then
    printf '\nOptional: install a native Chromium-based browser (chromium, google-chrome, or brave)\n'
    printf 'to enable the built-in browser panel, Team Office, and media previews.\n'
fi
