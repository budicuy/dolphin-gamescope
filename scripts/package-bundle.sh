#!/usr/bin/env bash
set -euo pipefail

SCRIPTS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPTS_DIR/common.sh"

ARG_STAGE_DIR="$STAGE_DIR"
ARG_OUT_DIR="$DIST_DIR"
WRAPPER_BIN="$REPO_ROOT/target/release/dolphin-gamescope"
SKIP_ELF_AUDIT=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --stage-dir)
            ARG_STAGE_DIR="${2:?missing value for --stage-dir}"
            shift 2
            ;;
        --out-dir)
            ARG_OUT_DIR="${2:?missing value for --out-dir}"
            shift 2
            ;;
        --wrapper-bin)
            WRAPPER_BIN="${2:?missing value for --wrapper-bin}"
            shift 2
            ;;
        --skip-elf-audit)
            SKIP_ELF_AUDIT=1
            shift
            ;;
        -h|--help)
            echo "Usage: $0 [--stage-dir <dir>] [--out-dir <dir>] [--wrapper-bin <path>] [--skip-elf-audit]"
            exit 0
            ;;
        *)
            echo "Unknown argument: $1" >&2
            exit 2
            ;;
    esac
done

[[ -x "$WRAPPER_BIN" ]] || { echo "Missing executable wrapper binary: $WRAPPER_BIN" >&2; exit 1; }

GS_USR="$ARG_STAGE_DIR/gamescope/usr"
[[ -x "$GS_USR/bin/gamescope" ]] || { echo "Missing staged gamescope binary in $GS_USR/bin" >&2; exit 1; }

# Locate WSI layer .so in staged gamescope lib directories
WSI_SO=""
for candidate in \
    "$GS_USR/lib/libVkLayer_FROG_gamescope_wsi_x86_64.so" \
    "$GS_USR/lib/x86_64-linux-gnu/libVkLayer_FROG_gamescope_wsi_x86_64.so" \
    "$GS_USR/lib64/libVkLayer_FROG_gamescope_wsi_x86_64.so"; do
    if [[ -f "$candidate" ]]; then
        WSI_SO="$candidate"
        break
    fi
done
[[ -n "$WSI_SO" ]] || { echo "Missing staged libVkLayer_FROG_gamescope_wsi_x86_64.so in $GS_USR" >&2; exit 1; }

is_host_core_lib() {
    local name="$1"
    case "$name" in
        linux-vdso.so.*|\
        ld-linux-x86-64.so.*|\
        libc.so.*|\
        libm.so.*|\
        libdl.so.*|\
        libpthread.so.*|\
        librt.so.*|\
        libutil.so.*|\
        libresolv.so.*|\
        libgcc_s.so.*|\
        libstdc++.so.*|\
        libvulkan.so.*|\
        libwayland-client.so.*|\
        libdrm.so.*|\
        libX11.so.*|\
        libX11-xcb.so.*|\
        libxcb.so.*|\
        libxcb-composite.so.*|\
        libxcb-ewmh.so.*|\
        libxcb-icccm.so.*|\
        libxcb-render.so.*|\
        libxcb-res.so.*|\
        libxcb-shm.so.*|\
        libxcb-dri*.so.*|\
        libxcb-present.so.*|\
        libxcb-sync.so.*|\
        libxcb-randr.so.*|\
        libxcb-glx.so.*|\
        libxcb-shape.so.*|\
        libXext.so.*|\
        libXrender.so.*|\
        libXfixes.so.*|\
        libXi.so.*|\
        libXcursor.so.*|\
        libXrandr.so.*|\
        libXdamage.so.*|\
        libXcomposite.so.*|\
        libXtst.so.*|\
        libXxf86vm.so.*|\
        libXinerama.so.*|\
        libXau.so.*|\
        libXdmcp.so.*|\
        libGL*.so.*|\
        libEGL*.so.*|\
        libgbm.so.*|\
        libudev.so.*|\
        libdbus-1.so.*|\
        libsystemd.so.*|\
        libcap.so.*|\
        libz.so.*|\
        libexpat.so.*|\
        libffi.so.*)
            return 0
            ;;
        *)
            return 1
            ;;
    esac
}

BUNDLE_DIR="$ARG_OUT_DIR/$DOLPHIN_GAMESCOPE_VERSION"
rm -rf "$BUNDLE_DIR"
mkdir -p \
    "$BUNDLE_DIR/files/bin" \
    "$BUNDLE_DIR/files/lib" \
    "$BUNDLE_DIR/files/share/vulkan/implicit_layer.d"

install -Dm755 "$WRAPPER_BIN" "$BUNDLE_DIR/dolphin-gamescope"
printf '%s\n' "$DOLPHIN_GAMESCOPE_VERSION" > "$BUNDLE_DIR/version"

install -Dm644 "$REPO_ROOT/LICENSE" "$BUNDLE_DIR/LICENSE"
install -Dm644 "$REPO_ROOT/THIRD_PARTY_NOTICES.md" "$BUNDLE_DIR/THIRD_PARTY_NOTICES.md"
if [[ -d "$REPO_ROOT/licenses" ]]; then
    cp -a "$REPO_ROOT/licenses" "$BUNDLE_DIR/licenses"
fi

cat > "$BUNDLE_DIR/dolphin-gamescope.json" <<EOF
{
  "schema_version": 1,
  "name": "Dolphin Gamescope",
  "version": "$DOLPHIN_GAMESCOPE_VERSION",
  "arch": "x86_64_v3",
  "min_glibc": "2.35",
  "components": {
    "gamescope": "${GAMESCOPE_REF}",
    "wayland": "${WAYLAND_REF}",
    "wayland_protocols": "${WAYLAND_PROTOCOLS_REF}",
    "vulkan_headers": "${VULKAN_HEADERS_REF}"
  }
}
EOF

cp -a "$GS_USR/bin/gamescope" "$BUNDLE_DIR/files/bin/gamescope"
chmod 755 "$BUNDLE_DIR/files/bin/gamescope"
cp -a "$WSI_SO" "$BUNDLE_DIR/files/lib/libVkLayer_FROG_gamescope_wsi_x86_64.so"

# Copy Gamescope runtime scripts (common/) while strictly stripping handheld displays/*.lua
GS_SCRIPTS_SRC="$GS_USR/share/gamescope/scripts/00-gamescope"
if [[ -d "$GS_SCRIPTS_SRC/common" ]]; then
    mkdir -p "$BUNDLE_DIR/files/share/gamescope/scripts/00-gamescope"
    cp -a "$GS_SCRIPTS_SRC/common" "$BUNDLE_DIR/files/share/gamescope/scripts/00-gamescope/"
fi
rm -rf "$BUNDLE_DIR/files/share/gamescope/scripts/00-gamescope/displays"

# Copy non-host-core shared libraries from staged trees into files/lib/
for lib_root in \
    "$GS_USR/lib" \
    "$GS_USR/lib/x86_64-linux-gnu" \
    "$GS_USR/lib64" \
    "$ARG_STAGE_DIR/deps/usr/lib" \
    "$ARG_STAGE_DIR/deps/usr/lib/x86_64-linux-gnu" \
    "$ARG_STAGE_DIR/deps/usr/lib64"; do
    [[ -d "$lib_root" ]] || continue
    while IFS= read -r -d '' so_path; do
        so_name="$(basename "$so_path")"
        [[ "$so_name" == "libVkLayer_FROG_gamescope_wsi_x86_64.so" ]] && continue
        if ! is_host_core_lib "$so_name"; then
            cp -an "$so_path" "$BUNDLE_DIR/files/lib/"
        fi
    done < <(find "$lib_root" -maxdepth 1 \( -type f -o -type l \) -name '*.so*' -print0)
done

# Write portable relative WSI layer manifest JSON
cat > "$BUNDLE_DIR/files/share/vulkan/implicit_layer.d/VkLayer_FROG_gamescope_wsi.x86_64.json" <<'EOF'
{
  "file_format_version": "1.0.0",
  "layer": {
    "name": "VK_LAYER_FROG_gamescope_wsi_x86_64",
    "type": "GLOBAL",
    "library_path": "../../../lib/libVkLayer_FROG_gamescope_wsi_x86_64.so",
    "api_version": "1.3.221",
    "implementation_version": "1",
    "description": "Gamescope WSI (Window System Integration) Layer",
    "functions": {
      "vkNegotiateLoaderLayerInterfaceVersion": "vkNegotiateLoaderLayerInterfaceVersion"
    },
    "disable_environment": {
      "DISABLE_LAYER_GAMESCOPE_WSI_1": "1"
    }
  }
}
EOF

# Set RUNPATH=$ORIGIN/../lib and run ELF audits unless --skip-elf-audit
if [[ "$SKIP_ELF_AUDIT" -eq 0 ]]; then
    command -v patchelf >/dev/null 2>&1 || { echo "ERROR: patchelf is required for bundling" >&2; exit 1; }
    command -v readelf >/dev/null 2>&1 || { echo "ERROR: readelf is required for ELF audit" >&2; exit 1; }
    command -v nm >/dev/null 2>&1 || { echo "ERROR: nm is required for WSI symbol audit" >&2; exit 1; }

    # Resolve any additional non-host-core shared libs via ldd before patching RPATH
    if command -v ldd >/dev/null 2>&1; then
        LD_LIBRARY_PATH="$BUNDLE_DIR/files/lib:${LD_LIBRARY_PATH:-}" ldd "$BUNDLE_DIR/files/bin/gamescope" 2>/dev/null \
            | awk '/=> \// {print $1, $3}' \
            | while read -r soname sopath; do
                if [[ -f "$sopath" ]] && ! is_host_core_lib "$soname" && [[ ! -e "$BUNDLE_DIR/files/lib/$soname" ]]; then
                    cp -aL "$sopath" "$BUNDLE_DIR/files/lib/$soname"
                fi
            done
    fi

    patchelf --set-rpath '$ORIGIN/../lib' "$BUNDLE_DIR/files/bin/gamescope"
    while IFS= read -r -d '' so_file; do
        if [[ -f "$so_file" && ! -L "$so_file" ]]; then
            patchelf --set-rpath '$ORIGIN' "$so_file"
        fi
    done < <(find "$BUNDLE_DIR/files/lib" -maxdepth 1 -name '*.so*' -print0)

    # Strip debug symbols from real ELF binaries
    if [[ "${DOLPHIN_GAMESCOPE_NO_STRIP:-0}" != "1" ]] && command -v strip >/dev/null 2>&1; then
        strip --strip-unneeded "$BUNDLE_DIR/dolphin-gamescope" 2>/dev/null || true
        strip --strip-unneeded "$BUNDLE_DIR/files/bin/gamescope" 2>/dev/null || true
        find "$BUNDLE_DIR/files/lib" -maxdepth 1 -type f -name '*.so*' -exec strip --strip-unneeded {} + 2>/dev/null || true
    fi

    # Audit 1: GLIBC <= 2.35 across all bundled ELF files
    while IFS= read -r -d '' elf; do
        [[ -L "$elf" ]] && continue
        if readelf -V "$elf" 2>/dev/null | grep -Eq 'GLIBC_2\.(3[6-9]|[4-9][0-9])'; then
            echo "ERROR: ELF requires GLIBC > 2.35: $elf" >&2
            readelf -V "$elf" | grep -E 'GLIBC_2\.(3[6-9]|[4-9][0-9])' >&2
            exit 1
        fi
    done < <(find "$BUNDLE_DIR/files/bin" "$BUNDLE_DIR/files/lib" -maxdepth 1 -type f -print0)

    # Audit 2: WSI layer must not export C++ stdlib / mangled _Z* symbols
    if nm -D --defined-only "$BUNDLE_DIR/files/lib/libVkLayer_FROG_gamescope_wsi_x86_64.so" \
        | awk '{print $NF}' | grep -Eq '^(_Z|std::)'; then
        echo "ERROR: WSI layer exports leaked C++ symbols:" >&2
        nm -D --defined-only "$BUNDLE_DIR/files/lib/libVkLayer_FROG_gamescope_wsi_x86_64.so" \
            | awk '{print $NF}' | grep -E '^(_Z|std::)' >&2
        exit 1
    fi

    # Audit 3: NEEDED libraries must be either bundled in files/lib/ or in host core allowlist
    while IFS= read -r -d '' elf; do
        [[ -L "$elf" ]] && continue
        while IFS= read -r needed; do
            if [[ ! -e "$BUNDLE_DIR/files/lib/$needed" ]] && ! is_host_core_lib "$needed"; then
                echo "ERROR: $elf depends on non-allowlisted host library '$needed' not present in files/lib/" >&2
                exit 1
            fi
        done < <(readelf -d "$elf" 2>/dev/null | sed -n 's/.*Shared library: \[\(.*\)\].*/\1/p')
    done < <(find "$BUNDLE_DIR/files/bin" "$BUNDLE_DIR/files/lib" -maxdepth 1 -type f -print0)
fi

TARBALL="$ARG_OUT_DIR/${DOLPHIN_GAMESCOPE_TARBALL_NAME}"
if command -v zstd >/dev/null 2>&1; then
    tar -C "$ARG_OUT_DIR" --zstd -cf "$TARBALL" "$DOLPHIN_GAMESCOPE_VERSION"
    echo "[package] created $TARBALL"
else
    echo "[package] zstd not found; skipped tarball creation"
fi

echo "[package] assembled $BUNDLE_DIR"
