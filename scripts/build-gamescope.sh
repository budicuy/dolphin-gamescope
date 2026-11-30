#!/usr/bin/env bash
set -euo pipefail

SCRIPTS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPTS_DIR/common.sh"

detect_clang_toolchain

DEPS_PREFIX="$STAGE_DIR/deps/usr"
GS_SRC="$SRC_DIR/gamescope"
GS_BLD="$BUILD_DIR/build-gamescope"
GS_STAGE="$STAGE_DIR/gamescope"
VERSION_SCRIPT="$REPO_ROOT/packaging/wsi-layer.version"

[[ -f "$VERSION_SCRIPT" ]] || { echo "Missing version script: $VERSION_SCRIPT" >&2; exit 1; }

STAMP_VAL="gamescope-${GAMESCOPE_REF}-${DOLPHIN_MARCH}-${DOLPHIN_CC}-hdmi-wlserver-dmabuf-sdl2-drmlink-guard-$(sha256sum "$VERSION_SCRIPT" | awk '{print $1}')"
if stamp_matches "gamescope" "$STAMP_VAL"; then
    echo "[gamescope] up-to-date ($GAMESCOPE_REF)"
    exit 0
fi

echo "[gamescope] checking out $GAMESCOPE_REF..."
ensure_git_checkout "$GAMESCOPE_REPO" "$GAMESCOPE_REF" "$GS_SRC"

# Upstream gamescope 3.17.0 portability/header-guard fixes for Ubuntu 22.04
# (Linux 5.15 UAPI headers, SDL 2.0.20) and -Ddrm_backend=disabled (HAVE_DRM=0):
# 1) src/drm_include.h includes <drm_mode.h> unconditionally while src/hdmi.h
#    guards <drm_mode.h> behind `#if HAVE_DRM`, causing struct redefinitions.
# 2) src/wlserver.cpp guards `#include <wlr/backend/libinput.h>` behind
#    `#if HAVE_DRM`, even though wlserver_touch_associate_connector() calls
#    wlr_libinput_get_device_handle / libinput_device_* / udev_device_*
#    unconditionally (and libinput_dep + udev_dep are linked unconditionally).
# 3) src/Timeline.cpp uses DMA_BUF_IOCTL_EXPORT_SYNC_FILE (Linux 6.0+ UAPI),
#    absent from Ubuntu 22.04's 5.15 <linux/dma-buf.h>.
# 4) src/Backends/SDLBackend.cpp already guards SDL_GetWindowSizeInPixels with
#    `#if SDL_VERSION_ATLEAST(2, 26, 0)` but calls SDL_{Set,Get}PrimarySelectionText
#    (also added in SDL 2.26) unguarded against Ubuntu 22.04 SDL 2.0.20.
# 5) src/wlserver.cpp and src/steamcompmgr.cpp reference 3 symbols defined only
#    in Backends/DRMBackend.cpp without `#if HAVE_DRM` guards when linking.
python3 - "$GS_SRC/src/hdmi.h" "$GS_SRC/src/wlserver.cpp" "$GS_SRC/src/Timeline.cpp" "$GS_SRC/src/Backends/SDLBackend.cpp" "$GS_SRC/src/steamcompmgr.cpp" <<'PY'
import sys

hdmi_path, wlserver_path, timeline_path, sdl_path, scm_path = sys.argv[1:6]

hdmi_text = open(hdmi_path, "r", encoding="utf-8").read()
hdmi_old = "#if HAVE_DRM\n#include <drm_mode.h>"
hdmi_new = "#if 1\n#include <drm_mode.h>"
if hdmi_old in hdmi_text:
    open(hdmi_path, "w", encoding="utf-8").write(hdmi_text.replace(hdmi_old, hdmi_new, 1))
    print("[gamescope] applied hdmi.h <drm_mode.h> header guard for drm_backend=disabled")
elif hdmi_new not in hdmi_text:
    raise SystemExit(f"unexpected hdmi.h include guard layout in {hdmi_path}")

wls_orig = open(wlserver_path, "r", encoding="utf-8").read()
wls_text = wls_orig
wls_old = "#if HAVE_DRM\n#include <wlr/backend/libinput.h>\n#endif"
wls_new = "#include <wlr/backend/libinput.h>\n#include <libudev.h>"
if wls_new in wls_text:
    pass
elif wls_old in wls_text:
    wls_text = wls_text.replace(wls_old, wls_new, 1)
    print("[gamescope] un-gated wlserver.cpp <wlr/backend/libinput.h> and added <libudev.h>")
else:
    raise SystemExit(f"unexpected wlserver.cpp libinput include guard layout in {wlserver_path}")

wls_sync_old = "extern gamescope::ConVar<bool> cv_drm_debug_disable_explicit_sync;"
wls_sync_new = (
    "#if HAVE_DRM\n"
    "extern gamescope::ConVar<bool> cv_drm_debug_disable_explicit_sync;\n"
    "#else\n"
    "static constexpr bool cv_drm_debug_disable_explicit_sync = false;\n"
    "#endif"
)
if wls_sync_new in wls_text:
    pass
elif wls_sync_old in wls_text:
    wls_text = wls_text.replace(wls_sync_old, wls_sync_new, 1)
    print("[gamescope] guarded wlserver.cpp cv_drm_debug_disable_explicit_sync for HAVE_DRM=0")
else:
    raise SystemExit(f"unexpected wlserver.cpp explicit-sync convar layout in {wlserver_path}")

wls_sleep_old = "void drm_sleep_screen( gamescope::GamescopeScreenType eType, bool bSleep );"
wls_sleep_new = (
    "#if HAVE_DRM\n"
    "void drm_sleep_screen( gamescope::GamescopeScreenType eType, bool bSleep );\n"
    "#else\n"
    "static inline void drm_sleep_screen( gamescope::GamescopeScreenType, bool ) {}\n"
    "#endif"
)
if wls_sleep_new in wls_text:
    pass
elif wls_sleep_old in wls_text:
    wls_text = wls_text.replace(wls_sleep_old, wls_sleep_new, 1)
    print("[gamescope] guarded wlserver.cpp drm_sleep_screen for HAVE_DRM=0")
else:
    raise SystemExit(f"unexpected wlserver.cpp drm_sleep_screen layout in {wlserver_path}")

if wls_text != wls_orig:
    open(wlserver_path, "w", encoding="utf-8").write(wls_text)

tl_text = open(timeline_path, "r", encoding="utf-8").read()
tl_old = "#include <linux/dma-buf.h>"
tl_new = """#include <linux/dma-buf.h>
#ifndef DMA_BUF_IOCTL_EXPORT_SYNC_FILE
struct dma_buf_export_sync_file {
\t__u32 flags;
\t__s32 fd;
};
#define DMA_BUF_IOCTL_EXPORT_SYNC_FILE _IOWR(DMA_BUF_BASE, 2, struct dma_buf_export_sync_file)
#endif"""
if "DMA_BUF_IOCTL_EXPORT_SYNC_FILE _IOWR" in tl_text:
    pass
elif tl_old in tl_text:
    open(timeline_path, "w", encoding="utf-8").write(tl_text.replace(tl_old, tl_new, 1))
    print("[gamescope] added Linux 6.0 dma-buf sync_file UAPI fallback in Timeline.cpp")
else:
    raise SystemExit(f"unexpected Timeline.cpp header layout in {timeline_path}")

sdl_text = open(sdl_path, "r", encoding="utf-8").read()
sdl_set_old = "\t\telse if (eSelection == GAMESCOPE_SELECTION_PRIMARY)\n\t\t\tSDL_SetPrimarySelectionText(szContents->c_str());"
sdl_set_new = (
    "#if SDL_VERSION_ATLEAST(2, 26, 0)\n"
    "\t\telse if (eSelection == GAMESCOPE_SELECTION_PRIMARY)\n"
    "\t\t\tSDL_SetPrimarySelectionText(szContents->c_str());\n"
    "#endif"
)
sdl_get_old = (
    "\t\t\t\t\tchar *pClipBoard = SDL_GetClipboardText();\n"
    "\t\t\t\t\tchar *pPrimarySelection = SDL_GetPrimarySelectionText();\n\n"
    "\t\t\t\t\tgamescope_set_selection(pClipBoard, GAMESCOPE_SELECTION_CLIPBOARD);\n"
    "\t\t\t\t\tgamescope_set_selection(pPrimarySelection, GAMESCOPE_SELECTION_PRIMARY);\n\n"
    "\t\t\t\t\tSDL_free(pClipBoard);\n"
    "\t\t\t\t\tSDL_free(pPrimarySelection);"
)
sdl_get_new = (
    "\t\t\t\t\tchar *pClipBoard = SDL_GetClipboardText();\n"
    "\t\t\t\t\tgamescope_set_selection(pClipBoard, GAMESCOPE_SELECTION_CLIPBOARD);\n"
    "\t\t\t\t\tSDL_free(pClipBoard);\n"
    "#if SDL_VERSION_ATLEAST(2, 26, 0)\n"
    "\t\t\t\t\tchar *pPrimarySelection = SDL_GetPrimarySelectionText();\n"
    "\t\t\t\t\tgamescope_set_selection(pPrimarySelection, GAMESCOPE_SELECTION_PRIMARY);\n"
    "\t\t\t\t\tSDL_free(pPrimarySelection);\n"
    "#endif"
)
if sdl_set_new in sdl_text and sdl_get_new in sdl_text:
    pass
elif sdl_text.count(sdl_set_old) == 2 and sdl_get_old in sdl_text:
    sdl_updated = sdl_text.replace(sdl_set_old, sdl_set_new).replace(sdl_get_old, sdl_get_new, 1)
    open(sdl_path, "w", encoding="utf-8").write(sdl_updated)
    print("[gamescope] guarded SDL 2.26 primary selection calls with SDL_VERSION_ATLEAST")
else:
    raise SystemExit(f"unexpected SDLBackend.cpp primary selection layout in {sdl_path}")

scm_text = open(scm_path, "r", encoding="utf-8").read()
scm_old = "extern int g_nDynamicRefreshHz;"
scm_new = (
    "#if HAVE_DRM\n"
    "extern int g_nDynamicRefreshHz;\n"
    "#else\n"
    "static constexpr int g_nDynamicRefreshHz = 0;\n"
    "#endif"
)
if scm_new in scm_text:
    pass
elif scm_old in scm_text:
    open(scm_path, "w", encoding="utf-8").write(scm_text.replace(scm_old, scm_new, 1))
    print("[gamescope] guarded steamcompmgr.cpp g_nDynamicRefreshHz for HAVE_DRM=0")
else:
    raise SystemExit(f"unexpected steamcompmgr.cpp g_nDynamicRefreshHz layout in {scm_path}")
PY

(
    cd "$GS_SRC"
    meson subprojects download || true
)

export PATH="$DEPS_PREFIX/bin:$PATH"
export PKG_CONFIG_PATH="$DEPS_PREFIX/lib/pkgconfig:$DEPS_PREFIX/lib/x86_64-linux-gnu/pkgconfig:$DEPS_PREFIX/share/pkgconfig:${PKG_CONFIG_PATH:-}"
export CMAKE_PREFIX_PATH="$DEPS_PREFIX:${CMAKE_PREFIX_PATH:-}"
export LD_LIBRARY_PATH="$DEPS_PREFIX/lib:${LD_LIBRARY_PATH:-}"

# Wrapper for C++ link step: applies -static-libstdc++ globally, and adds
# --version-script + --exclude-libs,ALL specifically when linking the WSI layer .so
# so C++ stdlib symbols never leak into host Vulkan/game processes.
WSI_CXX_WRAPPER="$BUILD_DIR/gamescope-cxx-wrapper.sh"
cat > "$WSI_CXX_WRAPPER" <<EOF
#!/usr/bin/env bash
set -euo pipefail
args=("\$@")
is_wsi=0
for arg in "\${args[@]}"; do
    if [[ "\$arg" == *"libVkLayer_FROG_gamescope_wsi"* ]]; then
        is_wsi=1
        break
    fi
done
if [[ "\$is_wsi" -eq 1 ]]; then
    exec "$DOLPHIN_CXX" "\${args[@]}" -static-libstdc++ -Wl,--version-script="$VERSION_SCRIPT" -Wl,--exclude-libs,ALL
else
    exec "$DOLPHIN_CXX" "\${args[@]}"
fi
EOF
chmod +x "$WSI_CXX_WRAPPER"

NATIVE_FILE="$BUILD_DIR/meson-clang-gamescope.ini"
write_meson_clang_native_file \
    "$NATIVE_FILE" \
    "$DOLPHIN_CC" \
    "$WSI_CXX_WRAPPER" \
    "'-isystem', '${DEPS_PREFIX}/include'" \
    "'-L${DEPS_PREFIX}/lib', '-Wl,-rpath-link,${DEPS_PREFIX}/lib'" \
    "'-static-libstdc++'"

rm -rf "$GS_BLD" "$GS_STAGE"
meson setup "$GS_BLD" "$GS_SRC" \
    --native-file "$NATIVE_FILE" \
    --prefix=/usr \
    --libdir=lib \
    -Dbuildtype=release \
    -Dwerror=false \
    -Dwlroots:werror=false \
    -Ddrm_backend=disabled \
    -Dsdl2_backend=enabled \
    -Denable_gamescope=true \
    -Denable_gamescope_wsi_layer=true \
    -Denable_openvr_support=false \
    -Dpipewire=disabled \
    -Davif_screenshots=disabled \
    -Dinput_emulation=disabled \
    -Denable_zenity=false \
    -Denable_tests=false \
    -Dbenchmark=disabled \
    -Drt_cap=disabled

meson compile -C "$GS_BLD" -j "$(nproc)"
DESTDIR="$GS_STAGE" meson install -C "$GS_BLD" --no-rebuild
write_stamp "gamescope" "$STAMP_VAL"
echo "[gamescope] staged into $GS_STAGE"
