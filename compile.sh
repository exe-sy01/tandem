#!/usr/bin/env bash
# compile.sh - Safe build helper for tandem-linux
# Usage:
#   ./compile.sh          → cargo check (safe while app is running)
#   ./compile.sh build    → cargo build
#   ./compile.sh run      → cargo run

set -e

# Ensure cargo is in PATH
export PATH="$HOME/.cargo/bin:$PATH"

cd "$(dirname "$0")"

case "${1:-check}" in
    check)
        echo "Running cargo check (safe while Tandem is open)..."
        cargo check
        ;;
    build)
        echo "Building..."
        cargo build
        ;;
    run)
        echo "Building and running..."
        cargo run
        ;;
    *)
        echo "Unknown command: $1"
        echo "Usage: $0 [check|build|run]"
        exit 1
        ;;
esac
