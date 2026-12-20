#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != Linux ]]; then
    echo "This script runs the Linux build only." >&2
    exit 1
fi

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
profile="${OSD_PROFILE:-debug}"
case "$profile" in
    debug|release) ;;
    *)
        echo "OSD_PROFILE must be 'debug' or 'release'." >&2
        exit 2
        ;;
esac

binary="$root/target/$profile/openskydrive"
if [[ ! -x "$binary" ]]; then
    echo "Linux binary not found. Run scripts/linux-build.sh $profile first." >&2
    exit 1
fi

exec "$binary" "$@"
