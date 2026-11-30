#!/usr/bin/env bash
set -euo pipefail

SCRIPTS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPTS_DIR/common.sh"

INSTALL_BASE="${XDG_DATA_HOME:-$HOME/.local/share}/dolphin-launcher/tools/Dolphin-Gamescope"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --prefix)
            INSTALL_BASE="${2:?missing value for --prefix}"
            shift 2
            ;;
        -h|--help)
            echo "Usage: $0 [--prefix <dir>]"
            exit 0
            ;;
        *)
            echo "Unknown argument: $1" >&2
            echo "Usage: $0 [--prefix <dir>]" >&2
            exit 2
            ;;
    esac
done

SRC_BUNDLE="$DIST_DIR/$DOLPHIN_GAMESCOPE_VERSION"
[[ -x "$SRC_BUNDLE/dolphin-gamescope" ]] || {
    echo "Packaged bundle not found at $SRC_BUNDLE. Run scripts/package-bundle.sh first." >&2
    exit 1
}

mkdir -p "$INSTALL_BASE"

DEST_BUNDLE="$INSTALL_BASE/$DOLPHIN_GAMESCOPE_VERSION"
STAGE_TMP="$(mktemp -d "$INSTALL_BASE/.tmp.${DOLPHIN_GAMESCOPE_VERSION}.XXXXXX")"
trap 'rm -rf "$STAGE_TMP"' EXIT

cp -a "$SRC_BUNDLE/." "$STAGE_TMP/"

OLD_TMP=""
if [[ -e "$DEST_BUNDLE" ]]; then
    OLD_TMP="$(mktemp -u "$INSTALL_BASE/.old.${DOLPHIN_GAMESCOPE_VERSION}.XXXXXX")"
    mv "$DEST_BUNDLE" "$OLD_TMP"
fi
mv "$STAGE_TMP" "$DEST_BUNDLE"
if [[ -n "$OLD_TMP" ]]; then
    rm -rf "$OLD_TMP"
fi

LINK_TMP="$(mktemp -u "$INSTALL_BASE/.current.XXXXXX")"
ln -s "$DOLPHIN_GAMESCOPE_VERSION" "$LINK_TMP"
mv -Tf "$LINK_TMP" "$INSTALL_BASE/current"

echo "[install-local] installed $DEST_BUNDLE"
echo "[install-local] updated symlink $INSTALL_BASE/current -> $DOLPHIN_GAMESCOPE_VERSION"
