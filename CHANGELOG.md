# Changelog

All notable changes to Dolphin Gamescope are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.3] - 2026-12-01

NVIDIA explicit-sync crash fix verified directly with Honkai: Star Rail + DXVK under Dolphin Proton.

### Fixed
- **Automatic NVIDIA explicit-sync guard (`gamescope_drm_debug_disable_explicit_sync=true`):** When `GpuVendor::Nvidia` is detected on the host and `gamescope_drm_debug_disable_explicit_sync` is unset, `dolphin-gamescope` now exports `gamescope_drm_debug_disable_explicit_sync=true`. This prevents `SyncobjFdToHandle` / `vkImportSemaphoreFdKHR` failures and preemptive-upscale segfaults on NVIDIA proprietary drivers (while keeping explicit sync active on AMD/Intel and allowing explicit user override).

## [0.1.2] - 2026-12-01

Portable Vulkan WSI layer activation fix verified against live Vulkan Loader trace diagnostics.

### Fixed
- **Automatic portable WSI layer injection (`VK_ADD_IMPLICIT_LAYER_PATH`):** Injected `files/share/vulkan/implicit_layer.d` into `VK_ADD_IMPLICIT_LAYER_PATH` (alongside `VK_ADD_LAYER_PATH` fallback), allowing Khronos Vulkan Loader (`>= 1.3.234`) to register `VK_LAYER_FROG_gamescope_wsi_x86_64` as an implicit layer and activate it automatically when Gamescope exports `ENABLE_GAMESCOPE_WSI=1` to child game processes without polluting the compositor's own Vulkan instance.

## [0.1.1] - 2026-12-01

Runtime and graphics compatibility hotfix verified against real desktop Linux + Wayland + NVIDIA hardware.

### Fixed
- **Bundled `gamescopereaper` helper & `PATH` injection:** Included `gamescopereaper` in `files/bin/` (with `$ORIGIN/../lib` relocation and GLIBC/libstdc++ audits), verified its presence in `dolphin-gamescope doctor` (`bundle:integrity`), and prepended `files/bin` to `PATH` inside `dolphin-gamescope` so launching child commands after `--` never fails with `Failed to start process "gamescopereaper": No such file or directory`.
- **DRM render FD & explicit sync (`-Ddrm_backend=enabled`):** Built Gamescope with DRM render support enabled while still explicitly selecting `--backend wayland` or `--backend sdl` in nested desktop launches, fixing missing `drmRenderFd()` / `wlr_drm` / `wp_linux_drm_syncobj` explicit sync and dropping four `HAVE_DRM=0` source workarounds.
- **`libxkbcommon` X11 compose & keymap lookup:** Configured `libxkbcommon` with `-Dxkb-config-root=/usr/share/X11/xkb` and `-Dx-locale-root=/usr/share/X11/locale` (plus `XLOCALEDIR` fallback in `dolphin-gamescope`), eliminating runtime `couldn't find a Compose file` errors caused by CI staging prefix paths.

## [0.1.0] - 2026-12-01

First public release of Dolphin Gamescope (`x86_64_v3`), a portable 64-bit nested Gamescope micro-compositor bundle and Rust CLI wrapper for DirectX 11 and DirectX 12 games running on Linux desktops (`glibc >= 2.35`).

### Upstream Components

| Component | Version / Ref | Notes |
| :--- | :--- | :--- |
| Gamescope (`ValveSoftware/gamescope`) | `3.17.0` | Nested 64-bit build, Meson feature pruning, no C++ fork patches |
| `wayland` / `wayland-protocols` | `1.25.0` / `1.47` | Bundled internal compositor server libraries |
| Khronos `Vulkan-Headers` | `v1.4.369` | Build-time WSI layer headers |
| `libdrm` / `libxkbcommon` / `pixman` | `2.4.134` / `1.9.2` / `0.46.4` | Pinned compositor build dependencies |
| `seatd` / `libxcb` | `0.9.3` / `1.17.0` | Static `libseat` and `xcb-xfixes >= 1.15` support for `wlroots 0.20` |
| Toolchain | Clang 23 + `lld` ThinLTO | `-march=x86-64-v3 -mtune=generic -Wl,-O2`, compiled on Ubuntu 22.04 |

### Added

#### Build Pruning and Portable Bundling
- Trimmed Gamescope build via official Meson options (`-Ddrm_backend=disabled`, `-Denable_openvr_support=false`, `-Dpipewire=disabled`, `-Davif_screenshots=disabled`, `-Dinput_emulation=disabled`, `-Denable_zenity=false`, `-Denable_tests=false`, `-Dbenchmark=disabled`, `-Drt_cap=disabled`) while preserving zero-conflict upstream upgrades through `versions.env`.
- Portable 64-bit Vulkan WSI layer (`libVkLayer_FROG_gamescope_wsi_x86_64.so`) linked with `-static-libstdc++`, `--exclude-libs,ALL`, and a linker version script (`packaging/wsi-layer.version`) restricting dynamic exports to Vulkan layer entry points, paired with a relative `VK_ADD_LAYER_PATH` JSON manifest.
- Automated removal of handheld display Lua scripts (`displays/*.lua`) during packaging, `RUNPATH=$ORIGIN/../lib` relocation via `patchelf`, `glibc <= 2.35` symbol audits, and host-library allowlist verification.
- Release packaging producing `Dolphin-Gamescope-x86_64_v3-v0.1.0-20261201.tar.zst`, `.sha256` checksums, and `latest.json` (`schema_version: 1`).

#### Rust CLI Wrapper and Diagnostics
- Baseline `x86-64` Rust CLI wrapper (`dolphin-gamescope`) supporting `doctor [--json]`, `version`, `presets`, and full `--` command execution.
- Built-in DX11/DX12 scaling presets (`native`, `fsr-quality`, `fsr-balanced`, `fsr-performance`, `nis-quality`, `nis-balanced`) with even-aligned dimension calculation and safe degradation when monitor resolution auto-detection is unavailable or ambiguous.
- Full raw Gamescope flag passthrough preserving Gamescope's native windowed behavior unless `--preset` or explicit fullscreen/borderless flags are passed.
- Proton and GPU environment alignment: deduplicated `VK_ADD_LAYER_PATH` injection, `LD_LIBRARY_PATH` `steam-runtime` cleanup preserving `LD_PRELOAD`, automatic `PROTON_ENABLE_WAYLAND` clearing inside nested XWayland unless `--expose-wayland` is set, `DXVK_HDR` / `ENABLE_HDR_WSI` alignment, `WLR_XWAYLAND` / `GAMESCOPE_SCRIPT_PATH` injection, and `SIGINT`/`SIGTERM` process-group forwarding.
- `dolphin-gamescope doctor` checking `x86-64-v3` CPU ISA support, `glibc >= 2.35`, `Xwayland`, host Vulkan loader and ICD entries, active Wayland/X11 session, and bundle WSI integrity.

#### CI and Licensing
- GitHub Actions CI (`ci.yml`) and release workflow (`release.yml`) on Ubuntu 22.04 with Clang 23.
- MIT license for original wrapper, build, and packaging code alongside `THIRD_PARTY_NOTICES.md` and verbatim upstream license texts in `licenses/`.

[0.1.0]: https://github.com/budicuy/dolphin-gamescope/releases/tag/v0.1.0
