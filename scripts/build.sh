#!/usr/bin/env bash
set -euo pipefail

SCRIPTS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPTS_DIR/common.sh"

echo "[build] building Rust wrapper (baseline x86-64)..."
(
    cd "$REPO_ROOT"
    cargo build --release --locked
)

echo "[build] building pinned Wayland/XKB/DRM/Pixman/Vulkan-Headers dependencies..."
"$SCRIPTS_DIR/build-wayland.sh"

echo "[build] building Gamescope (${GAMESCOPE_REF}) with Clang ThinLTO (${DOLPHIN_MARCH})..."
"$SCRIPTS_DIR/build-gamescope.sh"

echo "[build] complete."
