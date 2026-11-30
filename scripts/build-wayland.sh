#!/usr/bin/env bash
set -euo pipefail

SCRIPTS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPTS_DIR/common.sh"

detect_clang_toolchain

DEPS_PREFIX="$STAGE_DIR/deps/usr"
mkdir -p "$DEPS_PREFIX"

PY_VER="$(python3 -c 'import sys; print(f"{sys.version_info.major}.{sys.version_info.minor}")')"
export PATH="$DEPS_PREFIX/bin:$PATH"
export PKG_CONFIG_PATH="$DEPS_PREFIX/lib/pkgconfig:$DEPS_PREFIX/lib/x86_64-linux-gnu/pkgconfig:$DEPS_PREFIX/share/pkgconfig:${PKG_CONFIG_PATH:-}"
export LD_LIBRARY_PATH="$DEPS_PREFIX/lib:${LD_LIBRARY_PATH:-}"
export PYTHONPATH="$DEPS_PREFIX/lib/python${PY_VER}/site-packages:${PYTHONPATH:-}"

NATIVE_FILE="$BUILD_DIR/meson-clang-deps.ini"
write_meson_clang_native_file \
    "$NATIVE_FILE" \
    "$DOLPHIN_CC" \
    "$DOLPHIN_CXX" \
    "'-isystem', '${DEPS_PREFIX}/include'" \
    "'-L${DEPS_PREFIX}/lib', '-Wl,-rpath-link,${DEPS_PREFIX}/lib'" \
    ""

build_meson_dep() {
    local name="$1"
    local repo="$2"
    local ref="$3"
    shift 3
    local meson_opts=("$@")

    local stamp_key="${name}-${ref}-${DOLPHIN_MARCH}-${DOLPHIN_CC}-direct-prefix"
    if [[ "$name" == "libxkbcommon" ]]; then
        stamp_key="${stamp_key}-x11paths"
    fi
    if stamp_matches "$name" "$stamp_key" "$DEP_STAMP_DIR"; then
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
        --prefix="$DEPS_PREFIX" \
        --libdir=lib \
        --buildtype=release \
        "${meson_opts[@]}"
    meson compile -C "$bld" -j "$(nproc)"
    meson install -C "$bld" --no-rebuild
    write_stamp "$name" "$stamp_key" "$DEP_STAMP_DIR"
}

# 1. Vulkan-Headers (header-only CMake install)
VKH_STAMP="vulkan-headers-${VULKAN_HEADERS_REF}-direct-prefix"
if ! stamp_matches "vulkan-headers" "$VKH_STAMP" "$DEP_STAMP_DIR"; then
    VKH_SRC="$SRC_DIR/Vulkan-Headers"
    VKH_BLD="$BUILD_DIR/build-vulkan-headers"
    echo "[vulkan-headers] checking out $VULKAN_HEADERS_REF..."
    ensure_git_checkout "$VULKAN_HEADERS_REPO" "$VULKAN_HEADERS_REF" "$VKH_SRC"
    rm -rf "$VKH_BLD"
    cmake -S "$VKH_SRC" -B "$VKH_BLD" \
        -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_INSTALL_PREFIX="$DEPS_PREFIX"
    cmake --build "$VKH_BLD" -j "$(nproc)"
    cmake --install "$VKH_BLD"
    write_stamp "vulkan-headers" "$VKH_STAMP" "$DEP_STAMP_DIR"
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

# 4. xcb-proto + libxcb (>= 1.15 for xcb-xfixes used by wlroots 0.20)
XCB_STAMP="libxcb-${XCB_PROTO_REF}-${LIBXCB_REF}-${DOLPHIN_MARCH}-${DOLPHIN_CC}-direct-prefix"
if ! stamp_matches "libxcb" "$XCB_STAMP" "$DEP_STAMP_DIR"; then
    XCB_PROTO_SRC="$SRC_DIR/xcb-proto"
    XCB_PROTO_BLD="$BUILD_DIR/build-xcb-proto"
    ensure_git_checkout "$XCB_PROTO_REPO" "$XCB_PROTO_REF" "$XCB_PROTO_SRC"
    rm -rf "$XCB_PROTO_BLD"
    mkdir -p "$XCB_PROTO_BLD"
    (
        cd "$XCB_PROTO_SRC"
        NOCONFIGURE=1 ./autogen.sh
    )
    (
        cd "$XCB_PROTO_BLD"
        "$XCB_PROTO_SRC/configure" --prefix="$DEPS_PREFIX"
        make -j"$(nproc)"
        make install
    )

    LIBXCB_SRC="$SRC_DIR/libxcb"
    LIBXCB_BLD="$BUILD_DIR/build-libxcb"
    ensure_git_checkout "$LIBXCB_REPO" "$LIBXCB_REF" "$LIBXCB_SRC"
    rm -rf "$LIBXCB_BLD"
    mkdir -p "$LIBXCB_BLD"
    (
        cd "$LIBXCB_SRC"
        NOCONFIGURE=1 ./autogen.sh
    )
    (
        cd "$LIBXCB_BLD"
        CC="${DOLPHIN_CC}" \
        CFLAGS="-O2 -march=${DOLPHIN_MARCH} -mtune=generic" \
        "$LIBXCB_SRC/configure" \
            --prefix="$DEPS_PREFIX" \
            --libdir="$DEPS_PREFIX/lib" \
            --disable-static \
            --disable-devel-docs
        make -j"$(nproc)"
        make install
    )
    write_stamp "libxcb" "$XCB_STAMP" "$DEP_STAMP_DIR"
else
    echo "[libxcb] up-to-date (${LIBXCB_REF})"
fi

# 5. libdrm (>= 2.4.129)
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

# 6. libxkbcommon (>= 1.8.0)
build_meson_dep "libxkbcommon" "$LIBXKBCOMMON_REPO" "$LIBXKBCOMMON_REF" \
    -Denable-docs=false \
    -Denable-tools=false \
    -Denable-wayland=false \
    -Denable-x11=false \
    -Denable-xkbregistry=false \
    -Denable-bash-completion=false \
    -Dxkb-config-root=/usr/share/X11/xkb \
    -Dx-locale-root=/usr/share/X11/locale

# 7. pixman (>= 0.43.0)
build_meson_dep "pixman" "$PIXMAN_REPO" "$PIXMAN_REF" \
    -Dtests=disabled \
    -Ddemos=disabled \
    -Dgtk=disabled

# 8. seatd / libseat (static internal lib so Ubuntu 22.04 does not need libseat-dev)
build_meson_dep "seatd" "$SEATD_REPO" "$SEATD_REF" \
    -Ddefault_library=static \
    -Dserver=disabled \
    -Dexamples=disabled \
    -Dman-pages=disabled

# 9. Synthesize xwayland.pc if host distro (e.g. Ubuntu 22.04) ships /usr/bin/Xwayland without pkg-config metadata
if ! pkg-config --exists xwayland; then
    mkdir -p "$DEPS_PREFIX/share/pkgconfig"
    cat > "$DEPS_PREFIX/share/pkgconfig/xwayland.pc" <<'EOF'
prefix=/usr
xwayland=/usr/bin/Xwayland
have_listenfd=true
have_no_touch_pointer_emulation=true
have_force_xrandr_emulation=true
have_terminate_delay=true

Name: Xwayland
Description: X Server for Wayland
Version: 22.1.1
EOF
fi

echo "[deps] all staged into $DEPS_PREFIX"
