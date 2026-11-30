#!/usr/bin/env bash
set -euo pipefail

SCRIPTS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPTS_DIR/common.sh"

detect_clang_toolchain

DEPS_PREFIX="$STAGE_DIR/deps/usr"
mkdir -p "$DEPS_PREFIX"

export PATH="$DEPS_PREFIX/bin:$PATH"
export PKG_CONFIG_PATH="$DEPS_PREFIX/lib/pkgconfig:$DEPS_PREFIX/lib/x86_64-linux-gnu/pkgconfig:$DEPS_PREFIX/share/pkgconfig:${PKG_CONFIG_PATH:-}"

NATIVE_FILE="$BUILD_DIR/meson-clang-deps.ini"
write_meson_clang_native_file "$NATIVE_FILE"

build_meson_dep() {
    local name="$1"
    local repo="$2"
    local ref="$3"
    shift 3
    local meson_opts=("$@")

    local stamp_key="${name}-${ref}-${DOLPHIN_MARCH}-${DOLPHIN_CC}"
    if stamp_matches "$name" "$stamp_key"; then
        echo "[$name] up-to-date ($ref)"
        return 0
    fi

    local src="$SRC_DIR/$name"
    local bld="$BUILD_DIR/build-$name"
    echo "[$name] checking out $ref..."
    ensure_git_checkout "$repo" "$ref" "$src"

    rm -rf "$bld"
    meson setup "$bld" "$src" \
        --native-file "$NATIVE_FILE" \
        --prefix=/usr \
        --libdir=lib \
        --buildtype=release \
        "${meson_opts[@]}"
    meson compile -C "$bld" -j "$(nproc)"
    DESTDIR="$STAGE_DIR/deps" meson install -C "$bld" --no-rebuild
    write_stamp "$name" "$stamp_key"
}

# 1. Vulkan-Headers (header-only CMake install)
VKH_STAMP="vulkan-headers-${VULKAN_HEADERS_REF}"
if ! stamp_matches "vulkan-headers" "$VKH_STAMP"; then
    VKH_SRC="$SRC_DIR/Vulkan-Headers"
    VKH_BLD="$BUILD_DIR/build-vulkan-headers"
    echo "[vulkan-headers] checking out $VULKAN_HEADERS_REF..."
    ensure_git_checkout "$VULKAN_HEADERS_REPO" "$VULKAN_HEADERS_REF" "$VKH_SRC"
    rm -rf "$VKH_BLD"
    cmake -S "$VKH_SRC" -B "$VKH_BLD" \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_INSTALL_PREFIX=/usr
    cmake --build "$VKH_BLD" -j "$(nproc)"
    DESTDIR="$STAGE_DIR/deps" cmake --install "$VKH_BLD"
    write_stamp "vulkan-headers" "$VKH_STAMP"
else
    echo "[vulkan-headers] up-to-date ($VULKAN_HEADERS_REF)"
fi

# 2. Wayland (>= 1.24.0)
build_meson_dep "wayland" "$WAYLAND_REPO" "$WAYLAND_REF" \
    -Ddocumentation=false \
    -Dtests=false \
    -Ddtd_validation=false \
    -Dlibraries=true \
    -Dscanner=true

# 3. Wayland Protocols (>= 1.41)
build_meson_dep "wayland-protocols" "$WAYLAND_PROTOCOLS_REPO" "$WAYLAND_PROTOCOLS_REF" \
    -Dtests=false

# 4. libdrm (>= 2.4.129)
build_meson_dep "libdrm" "$LIBDRM_REPO" "$LIBDRM_REF" \
    -Dtests=false \
    -Dman-pages=disabled \
    -Dvalgrind=disabled \
    -Dudev=false \
    -Dintel=disabled \
    -Dradeon=disabled \
    -Damdgpu=disabled \
    -Dnouveau=disabled \
    -Dvmwgfx=disabled \
    -Domap=disabled \
    -Dexynos=disabled \
    -Dfreedreno=disabled \
    -Dtegra=disabled \
    -Detnaviv=disabled \
    -Dcairo-tests=disabled \
    -Dinstall-test-programs=false

# 5. libxkbcommon (>= 1.8.0)
build_meson_dep "libxkbcommon" "$LIBXKBCOMMON_REPO" "$LIBXKBCOMMON_REF" \
    -Denable-docs=false \
    -Denable-wayland=true \
    -Denable-x11=true \
    -Denable-xkbregistry=false \
    -Denable-bash-completion=false

# 6. pixman (>= 0.43.0)
build_meson_dep "pixman" "$PIXMAN_REPO" "$PIXMAN_REF" \
    -Dtests=disabled \
    -Ddemos=disabled \
    -Dgtk=disabled

echo "[deps] all staged into $DEPS_PREFIX"
