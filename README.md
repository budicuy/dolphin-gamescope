# Dolphin Gamescope

Portable 64-bit nested Gamescope micro-compositor bundle built for desktop Linux (`x86-64-v3`, `glibc >= 2.35`), trimmed for 64-bit DirectX 11 and DirectX 12 games under Proton and wrapped in a Rust CLI.

## Overview

- **Upstream Gamescope `3.17.0` with Official Meson Pruning:** Built cleanly from upstream sources without invasive C++ forks, disabling OpenVR, PipeWire capture, AVIF screenshots, `libei` input emulation, Zenity popups, and test/benchmark targets (while keeping `drm_backend=enabled` for Vulkan DRM render FD / `wp_linux_drm_syncobj` explicit sync and running nested Wayland/SDL by default), plus stripping handheld display Lua profiles (`displays/*.lua`) during packaging.
- **`x86-64-v3` & Clang-23 ThinLTO:** Compiled for 64-bit `x86-64-v3` with Clang 23 + `lld` ThinLTO against Ubuntu 22.04 (`glibc 2.35`), while keeping the `dolphin-gamescope` Rust wrapper on baseline `x86-64` so `dolphin-gamescope doctor` can report unsupported CPUs cleanly.
- **Portable 64-bit Vulkan WSI Layer:** Bundles `libVkLayer_FROG_gamescope_wsi_x86_64.so` (with isolated symbol visibility so internal C++ symbols never leak) and injects `<bundle>/files/share/vulkan/implicit_layer.d` into `VK_ADD_IMPLICIT_LAYER_PATH` (and `VK_ADD_LAYER_PATH` fallback) without requiring root installation to `/usr`.
- **Rust DX11/DX12 Wrapper & Proton Hygiene:**
  - Built-in scaling presets (`native`, `fsr-quality`, `fsr-balanced`, `fsr-performance`, `nis-quality`, `nis-balanced`) with even-aligned render resolution math and automatic monitor detection fallback.
  - Full raw Gamescope passthrough (`--`) where explicit flags always take precedence and raw invocations never force fullscreen or cursor grab.
  - Unsets `PROTON_ENABLE_WAYLAND` inside nested XWayland sessions unless `--expose-wayland` is requested, automatically applies `gamescope_drm_debug_disable_explicit_sync=true` on NVIDIA GPUs (unless overridden) to prevent driver syncobj crashes, aligns `DXVK_HDR` and `ENABLE_HDR_WSI` when HDR is enabled, strips leaked `steam-runtime` segments from `LD_LIBRARY_PATH` while keeping `LD_PRELOAD`, sets `WLR_XWAYLAND` and `GAMESCOPE_SCRIPT_PATH`, and forwards `SIGINT`/`SIGTERM` cleanly to the child process group.
- **Cross-Distro Dependency Isolation:** Version-sensitive compositor libraries (`wayland-server`, `libxkbcommon`, `libxcb-xfixes`, `pixman`, `SDL2`, `LuaJIT`, `lcms2`, `libseat`) are statically linked or bundled under `files/lib/` (`RUNPATH=$ORIGIN/../lib`), while core system libraries and `Xwayland` use the host.

## System Requirements

| Component | Minimum | Recommended |
| :--- | :--- | :--- |
| **CPU** | 64-bit **`x86-64-v3`** processor (`AVX2`, `FMA`, `BMI1`, `BMI2`, `F16C`, `MOVBE`) | 4+ physical cores |
| **OS & `glibc`** | 64-bit Linux with **`glibc >= 2.35`** | Modern rolling or LTS Linux |
| **Display & Vulkan** | Vulkan 1.3+ host loader & GPU ICD (`vulkan-radeon`, `vulkan-intel`, or NVIDIA driver) + **`Xwayland`** | Wayland or X11 desktop session |

## Host Dependencies per Distro

Only the host Vulkan loader, GPU driver, and `Xwayland` binary are required:

- **Arch Linux / CachyOS / EndeavourOS:**
  ```bash
  sudo pacman -S --needed xorg-xwayland vulkan-icd-loader
  ```
- **Fedora / Nobara / Bazzite:**
  ```bash
  sudo dnf install xorg-x11-server-Xwayland vulkan-loader
  ```
- **Ubuntu 22.04+ / Debian 12+ / Linux Mint 21+:**
  ```bash
  sudo apt install xwayland libvulkan1
  ```
- **openSUSE Tumbleweed:**
  ```bash
  sudo zypper install xwayland libvulkan1
  ```

## Usage

### Run Host Diagnostics

```bash
dolphin-gamescope doctor
dolphin-gamescope doctor --json
```

### Launch with Built-in Presets

```bash
# 1080p FSR Balanced (~67% = 1280x720 -> 1920x1080), 15 FPS when unfocused, borderless
dolphin-gamescope --preset fsr-balanced --output 1920x1080 --window-mode borderless --unfocused-fps 15 -- proton run Game.exe

# Native isolation with HDR enabled
dolphin-gamescope --preset native --output 2560x1440 --hdr -- proton run Game.exe
```

### Raw Gamescope Passthrough

```bash
dolphin-gamescope -W 1920 -H 1080 -w 1280 -h 720 -F fsr -b -- wine Game.exe
```

### Environment Overrides

| Variable | Effect |
| :--- | :--- |
| `DOLPHIN_GAMESCOPE_PRESET` | Default preset name (`native`, `fsr-quality`, `fsr-balanced`, `fsr-performance`, `nis-quality`, `nis-balanced`) |
| `DOLPHIN_GAMESCOPE_OUTPUT` | Explicit `WxH` output resolution override |
| `DOLPHIN_GAMESCOPE_RENDER` | Explicit `WxH` internal render resolution override |
| `DOLPHIN_GAMESCOPE_REFRESH` | Nested refresh limit (`-r`) |
| `DOLPHIN_GAMESCOPE_UNFOCUSED_FPS` | Unfocused FPS limit (`-o`) |
| `DOLPHIN_GAMESCOPE_WINDOW_MODE` | `fullscreen`, `borderless`, or `windowed` |
| `DOLPHIN_GAMESCOPE_SHARPNESS` | Upscaler sharpness override (`0..20`) |
| `DOLPHIN_GAMESCOPE_HDR` | Enable HDR output (`1`/`true`/`yes`) |
| `DOLPHIN_GAMESCOPE_VRR` | Enable adaptive sync (`1`/`true`/`yes`) |
| `DOLPHIN_GAMESCOPE_GRAB_CURSOR` | Override cursor grab (`1`/`true`/`yes` or `0`/`false`/`no`) |
| `DOLPHIN_GAMESCOPE_MANGOAPP` | Enable `--mangoapp` overlay if installed (`1`/`true`/`yes`) |
| `DOLPHIN_GAMESCOPE_EXPOSE_WAYLAND` | Keep `PROTON_ENABLE_WAYLAND` and pass `--expose-wayland` (`1`/`true`/`yes`) |
| `DOLPHIN_GAMESCOPE_BACKEND` | Force Gamescope nested backend (`wayland` or `sdl`) |
| `DOLPHIN_GAMESCOPE_KEEP_STEAM_RUNTIME_LD=1` | Keep `steam-runtime` segments inside `LD_LIBRARY_PATH` |

## Build & Packaging

```bash
# Run Rust tests and Clippy
cargo test --locked
cargo clippy --all-targets -- -D warnings

# Build wrapper, pinned compositor dependencies, and Gamescope
./scripts/build.sh

# Package portable directory, ELF audit, tarball, checksum, and latest.json
./scripts/package-bundle.sh
./scripts/generate-release-manifest.sh --tarball dist/Dolphin-Gamescope-x86_64_v3-v0.1.3-20261201.tar.zst --tag v0.1.3

# Install locally to ~/.local/share/dolphin-launcher/tools/Dolphin-Gamescope/current
./scripts/install-local.sh
```

## License & Credits

Original Dolphin Gamescope source code (`src/`, `tests/`, `scripts/`, `packaging/`) is licensed under the **MIT License** ([`LICENSE`](LICENSE)).

Bundled upstream components (Valve Gamescope under BSD-2-Clause / BSD-3-Clause, `wlroots`, `vkroots`, `libdisplay-info`, `libliftoff`, `wayland`, `libdrm`, `libxkbcommon`, `pixman`, `seatd`, `libxcb`, `LuaJIT`, `lcms2`, `SDL2`, and Khronos headers) remain under their respective open-source licenses. Full verbatim license texts (`licenses/`) and attributions are provided in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).
