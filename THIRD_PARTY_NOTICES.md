# Third-Party Notices and Credits

Dolphin Gamescope bundles open-source components built from upstream repositories pinned in `versions.env`. Original Dolphin Gamescope code (Rust wrapper and build/packaging scripts) is licensed under the MIT License (see `LICENSE`). Each bundled component remains under its own upstream license listed below.

Full verbatim license texts are included in the `licenses/` directory of both the repository and every release tarball.

## Bundled Upstream Components

| Component | Version / Ref | License | Upstream Repository | License File |
| :--- | :--- | :--- | :--- | :--- |
| Gamescope | `3.17.0` | BSD-2-Clause | https://github.com/ValveSoftware/gamescope | `licenses/BSD-2-CLAUSE-GAMESCOPE.txt` |
| OpenColorIO 3D LUT / ReShade effects compiler (bundled in Gamescope) | `3.17.0` | BSD-3-Clause | https://github.com/ValveSoftware/gamescope | `licenses/BSD-3-CLAUSE-RESHADE.txt` |
| `wlroots` (Gamescope subproject) | Bundled in `3.17.0` | MIT | https://gitlab.freedesktop.org/wlroots/wlroots | `licenses/MIT.txt` |
| `vkroots` (Gamescope subproject) | Bundled in `3.17.0` | Apache-2.0 OR MIT | https://github.com/Joshua-Ashton/vkroots | `licenses/APACHE-2.0-VULKAN.txt`, `licenses/MIT.txt` |
| `libdisplay-info` (Gamescope subproject) | Bundled in `3.17.0` | MIT | https://gitlab.freedesktop.org/emersion/libdisplay-info | `licenses/MIT.txt` |
| `libliftoff` (Gamescope subproject) | Bundled in `3.17.0` | MIT | https://gitlab.freedesktop.org/emersion/libliftoff | `licenses/MIT.txt` |
| `SDL2` | Bundled / build dependency | Zlib | https://github.com/libsdl-org/SDL | `licenses/ZLIB-SDL2.txt` |
| `LuaJIT` | Bundled / build dependency | MIT | https://github.com/LuaJIT/LuaJIT | `licenses/MIT.txt` |
| `lcms2` (Little CMS) | Bundled / build dependency | MIT | https://github.com/mm2/Little-CMS | `licenses/MIT.txt` |
| `wayland` / `wayland-protocols` | `1.25.0` / `1.47` | MIT | https://gitlab.freedesktop.org/wayland/wayland | `licenses/MIT.txt` |
| Khronos `Vulkan-Headers` | `v1.4.369` | Apache-2.0 OR MIT | https://github.com/KhronosGroup/Vulkan-Headers | `licenses/APACHE-2.0-VULKAN.txt`, `licenses/MIT.txt` |
| `libdrm` | `libdrm-2.4.134` | MIT | https://gitlab.freedesktop.org/mesa/drm | `licenses/MIT.txt` |
| `xkbcommon` (`libxkbcommon`) | `xkbcommon-1.9.2` | MIT | https://github.com/xkbcommon/libxkbcommon | `licenses/MIT.txt` |
| `pixman` | `pixman-0.46.4` | MIT | https://gitlab.freedesktop.org/pixman/pixman | `licenses/MIT.txt` |
| `seatd` (`libseat`) | `0.9.3` | MIT | https://git.sr.ht/~kennylevinsen/seatd | `licenses/MIT.txt` |
| `libxcb` / `xcb-proto` (`libxcb-xfixes`) | `libxcb-1.17.0` | MIT | https://gitlab.freedesktop.org/xorg/lib/libxcb | `licenses/MIT.txt` |

## Rust Runtime Dependencies (Compiled into `dolphin-gamescope`)

The following crates from `Cargo.lock` are compiled into the `dolphin-gamescope` executable. Dual-licensed `MIT OR Apache-2.0` and `Unlicense OR MIT` crates are used under their MIT terms.

| Crate | Version | License | Upstream Repository |
| :--- | :--- | :--- | :--- |
| `itoa` | `1.0.19` | MIT OR Apache-2.0 | https://github.com/dtolnay/itoa |
| `libc` | `0.2.191` | MIT OR Apache-2.0 | https://github.com/rust-lang/libc |
| `memchr` | `2.8.3` | Unlicense OR MIT | https://github.com/BurntSushi/memchr |
| `proc-macro2` | `1.0.107` | MIT OR Apache-2.0 | https://github.com/dtolnay/proc-macro2 |
| `quote` | `1.0.47` | MIT OR Apache-2.0 | https://github.com/dtolnay/quote |
| `serde` | `1.0.229` | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_core` | `1.0.229` | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_derive` | `1.0.229` | MIT OR Apache-2.0 | https://github.com/serde-rs/serde |
| `serde_json` | `1.0.154` | MIT OR Apache-2.0 | https://github.com/serde-rs/json |
| `syn` | `3.0.10` | MIT OR Apache-2.0 | https://github.com/dtolnay/syn |
| `unicode-ident` | `1.0.27` | (MIT OR Apache-2.0) AND Unicode-3.0 | https://github.com/dtolnay/unicode-ident |
| `zmij` | `1.0.23` | MIT | https://github.com/dtolnay/zmij |

Development-only crates (`tempfile`, `rustix`, `linux-raw-sys`, `getrandom`, `fastrand`, `bitflags`, `cfg-if`, `once_cell`) are used only during `cargo test` and are not included in release binaries.

## Dynamically Linked Host Libraries (Not Bundled)

Dolphin Gamescope links dynamically at runtime against core system libraries installed on the user's Linux distribution (`glibc`, `libgcc_s.so.1`, `libvulkan.so.1`, `libwayland-client.so.0`, `libdrm.so.2`, core `X11`/`xcb` runtime libraries, `libudev`, and the system `Xwayland` binary). Version-sensitive dependencies used internally by the compositor (`wayland-server`, `libxkbcommon`, `libxcb-xfixes`, `pixman`, `SDL2`, `LuaJIT`, `lcms2`) are linked statically or bundled inside `files/lib/`.

## Credits

Dolphin Gamescope is made possible by Valve Corporation and the Gamescope contributors, the `wlroots`, `vkroots`, and `seatd` contributors, Joshua Ashton, Patrick Mours (ReShade), the OpenColorIO contributors, the Wayland, `libdrm`, `libxkbcommon`, `libxcb`, `pixman`, `SDL2`, `LuaJIT`, and `lcms2` contributors, the Khronos Group, and the Rust ecosystem contributors.

### Attribution and License Corrections

Every bundled component in this project is intended to comply with its upstream license. If you are a copyright holder or maintainer and notice any missing attribution or inaccurate license text, please open an issue at https://github.com/budicuy/dolphin-gamescope/issues so it can be corrected promptly.
