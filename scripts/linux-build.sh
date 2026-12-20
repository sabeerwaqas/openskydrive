#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != Linux ]]; then
    echo "This script builds OpenSkyDrive for Linux only." >&2
    exit 1
fi

if [[ $# -gt 1 ]]; then
    echo "Usage: scripts/linux-build.sh [debug|release]" >&2
    exit 2
fi

profile="${1:-debug}"
case "$profile" in
    debug) cargo_args=() ;;
    release) cargo_args=(--release) ;;
    *)
        echo "Usage: scripts/linux-build.sh [debug|release]" >&2
        exit 2
        ;;
esac

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cargo_bin="$(command -v cargo || true)"
if [[ -z "$cargo_bin" && -x "${HOME:-}/.cargo/bin/cargo" ]]; then
    cargo_bin="${HOME}/.cargo/bin/cargo"
fi
if [[ -z "$cargo_bin" ]]; then
    echo "Cargo was not found. Install Rust with rustup and ensure Cargo is on PATH." >&2
    exit 1
fi

"$cargo_bin" build --manifest-path "$root/Cargo.toml" --locked -p openskydrive "${cargo_args[@]}"
printf 'Built %s/target/%s/openskydrive\n' "$root" "$profile"
