#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != Linux ]]; then
    echo "This script installs OpenSkyDrive for Linux only." >&2
    exit 1
fi

if [[ $# -gt 1 ]]; then
    echo "Usage: scripts/linux-install.sh [prefix]" >&2
    exit 2
fi

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
prefix="${1:-${PREFIX:-${HOME:?HOME is not set}/.local}}"
case "$prefix" in
    /*) ;;
    *)
        echo "Install prefix must be an absolute path." >&2
        exit 2
        ;;
esac

cargo_bin="$(command -v cargo || true)"
if [[ -z "$cargo_bin" && -x "${HOME:-}/.cargo/bin/cargo" ]]; then
    cargo_bin="${HOME}/.cargo/bin/cargo"
fi
if [[ -z "$cargo_bin" ]]; then
    echo "Cargo was not found. Install Rust with rustup and ensure Cargo is on PATH." >&2
    exit 1
fi

"$cargo_bin" build --manifest-path "$root/Cargo.toml" --locked --release -p openskydrive
install -Dm755 "$root/target/release/openskydrive" "$prefix/bin/openskydrive"
install -Dm644 "$root/packaging/linux/openskydrive.desktop" \
    "$prefix/share/applications/openskydrive.desktop"
install -Dm644 "$root/assets/brand/logo-512.png" \
    "$prefix/share/icons/hicolor/512x512/apps/openskydrive.png"

printf 'Installed OpenSkyDrive to %s\n' "$prefix"
printf 'Ensure %s/bin is on PATH before launching it from the desktop menu.\n' "$prefix"
