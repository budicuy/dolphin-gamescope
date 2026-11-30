//! Host environment and portable bundle health checks for `dolphin-gamescope doctor`.

use crate::env::detect_gpu_vendor;
use crate::runtime::find_executable_in_path;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ffi::CString;
use std::fs;
use std::path::{Path, PathBuf};

const MIN_GLIBC_VERSION: (u32, u32) = (2, 35);

unsafe extern "C" {
    fn gnu_get_libc_version() -> *const libc::c_char;
}

/// Outcome of a single diagnostic check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckStatus {
    Pass,
    Warn,
    Fail,
}

/// Single diagnostic check item reported by `dolphin-gamescope doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorCheck {
    pub id: String,
    pub status: CheckStatus,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
}

/// Aggregated report emitted by `dolphin-gamescope doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    pub checks: Vec<DoctorCheck>,
    pub ok: bool,
}

/// Parses a `major.minor[.patch]` glibc string into `(major, minor)`.
pub fn parse_glibc_version(raw: &str) -> Option<(u32, u32)> {
    let mut parts = raw.trim().split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    Some((major, minor))
}

/// Returns true if `(major, minor)` meets the `2.35` baseline floor.
pub fn is_glibc_supported(major: u32, minor: u32) -> bool {
    (major, minor) >= MIN_GLIBC_VERSION
}

/// Evaluates glibc version string against `MIN_GLIBC_VERSION`.
pub fn check_glibc_floor(raw: &str) -> DoctorCheck {
    match parse_glibc_version(raw) {
        Some((maj, min)) if is_glibc_supported(maj, min) => DoctorCheck {
            id: "host:glibc".to_string(),
            status: CheckStatus::Pass,
            detail: format!("glibc {raw} (>= {}.{})", MIN_GLIBC_VERSION.0, MIN_GLIBC_VERSION.1),
            remediation: None,
        },
        Some(_) => DoctorCheck {
            id: "host:glibc".to_string(),
            status: CheckStatus::Fail,
            detail: format!(
                "glibc {raw} is older than required {}.{}",
                MIN_GLIBC_VERSION.0, MIN_GLIBC_VERSION.1
            ),
            remediation: Some(
                "Upgrade to Ubuntu 22.04+, Debian 12+, Fedora 39+, Arch Linux, or openSUSE Tumbleweed."
                    .to_string(),
            ),
        },
        None => DoctorCheck {
            id: "host:glibc".to_string(),
            status: CheckStatus::Warn,
            detail: format!("could not parse host glibc version '{raw}'"),
            remediation: None,
        },
    }
}

/// Checks CPU ISA flags from `/proc/cpuinfo` content for `x86-64-v3`.
pub fn check_cpu_x86_64_v3(cpuinfo: &str) -> DoctorCheck {
    let Some(flags_line) = cpuinfo
        .lines()
        .find(|line| line.starts_with("flags") && line.contains(':'))
    else {
        return DoctorCheck {
            id: "cpu:x86-64-v3".to_string(),
            status: CheckStatus::Warn,
            detail: "could not parse CPU flags from /proc/cpuinfo".to_string(),
            remediation: None,
        };
    };

    let flags: HashSet<&str> = flags_line
        .split_once(':')
        .map(|(_, rhs)| rhs.split_whitespace().collect())
        .unwrap_or_default();

    const REQUIRED: &[&str] = &[
        "sse4_2", "popcnt", "avx", "avx2", "bmi1", "bmi2", "f16c", "fma", "movbe",
    ];
    let mut missing: Vec<&str> = REQUIRED
        .iter()
        .copied()
        .filter(|flag| !flags.contains(flag))
        .collect();
    if !flags.contains("abm") && !flags.contains("lzcnt") {
        missing.push("abm/lzcnt");
    }

    if missing.is_empty() {
        DoctorCheck {
            id: "cpu:x86-64-v3".to_string(),
            status: CheckStatus::Pass,
            detail: "x86-64-v3 supported (avx2, fma, bmi1, bmi2, f16c, movbe)".to_string(),
            remediation: None,
        }
    } else {
        DoctorCheck {
            id: "cpu:x86-64-v3".to_string(),
            status: CheckStatus::Fail,
            detail: format!("CPU lacks x86-64-v3 flags: {}", missing.join(", ")),
            remediation: Some(
                "Dolphin Gamescope binaries target x86-64-v3 (Intel Haswell 2013+ / AMD Excavator/Ryzen 2015+)."
                    .to_string(),
            ),
        }
    }
}

/// Checks that the portable bundle binaries, WSI layer, and relative manifest exist.
pub fn verify_bundle_integrity(bundle_root: &Path) -> DoctorCheck {
    for bin_name in ["gamescope", "gamescopereaper"] {
        let bin_path = bundle_root.join("files/bin").join(bin_name);
        if !bin_path.is_file() {
            return DoctorCheck {
                id: "bundle:integrity".to_string(),
                status: CheckStatus::Fail,
                detail: format!("missing {bin_name} binary at {}", bin_path.display()),
                remediation: Some(
                    "Build or reinstall the complete Dolphin Gamescope release bundle.".to_string(),
                ),
            };
        }
    }

    let wsi_so = bundle_root.join("files/lib/libVkLayer_FROG_gamescope_wsi_x86_64.so");
    if !wsi_so.is_file() {
        return DoctorCheck {
            id: "bundle:integrity".to_string(),
            status: CheckStatus::Fail,
            detail: format!("missing 64-bit Vulkan WSI layer at {}", wsi_so.display()),
            remediation: Some(
                "Ensure packaging bundled files/lib/libVkLayer_FROG_gamescope_wsi_x86_64.so."
                    .to_string(),
            ),
        };
    }

    let manifest_dir = bundle_root.join("files/share/vulkan/implicit_layer.d");
    let manifest_path = manifest_dir.join("VkLayer_FROG_gamescope_wsi.x86_64.json");
    let raw_manifest = match fs::read_to_string(&manifest_path) {
        Ok(text) => text,
        Err(err) => {
            return DoctorCheck {
                id: "bundle:integrity".to_string(),
                status: CheckStatus::Fail,
                detail: format!(
                    "missing or unreadable WSI layer JSON at {}: {err}",
                    manifest_path.display()
                ),
                remediation: None,
            };
        }
    };

    let parsed: serde_json::Value = match serde_json::from_str(&raw_manifest) {
        Ok(val) => val,
        Err(err) => {
            return DoctorCheck {
                id: "bundle:integrity".to_string(),
                status: CheckStatus::Fail,
                detail: format!("invalid JSON in {}: {err}", manifest_path.display()),
                remediation: None,
            };
        }
    };

    let Some(lib_path_str) = parsed["layer"]["library_path"].as_str() else {
        return DoctorCheck {
            id: "bundle:integrity".to_string(),
            status: CheckStatus::Fail,
            detail: "WSI manifest missing layer.library_path".to_string(),
            remediation: None,
        };
    };

    let lib_path = Path::new(lib_path_str);
    if lib_path_str.is_empty() || lib_path.is_absolute() {
        return DoctorCheck {
            id: "bundle:integrity".to_string(),
            status: CheckStatus::Fail,
            detail: format!("WSI manifest library_path must be relative, got '{lib_path_str}'"),
            remediation: None,
        };
    }

    let resolved = manifest_dir.join(lib_path);
    if !resolved.is_file() {
        return DoctorCheck {
            id: "bundle:integrity".to_string(),
            status: CheckStatus::Fail,
            detail: format!(
                "WSI manifest relative library_path '{}' does not resolve to an existing file",
                lib_path_str
            ),
            remediation: None,
        };
    }

    DoctorCheck {
        id: "bundle:integrity".to_string(),
        status: CheckStatus::Pass,
        detail: format!(
            "gamescope binary and portable 64-bit WSI layer verified at {}",
            bundle_root.display()
        ),
        remediation: None,
    }
}

/// Locates the `Xwayland` executable in `$PATH` or common system paths.
pub fn find_xwayland_bin() -> Option<PathBuf> {
    let path_env = std::env::var("PATH").ok();
    if let Some(found) = find_executable_in_path("Xwayland", path_env.as_deref()) {
        return Some(found);
    }
    for fallback in [
        "/usr/bin/Xwayland",
        "/usr/libexec/Xwayland",
        "/usr/lib/xorg/Xwayland",
    ] {
        let p = Path::new(fallback);
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    None
}

fn can_dlopen(lib_name: &str) -> bool {
    let Ok(c_name) = CString::new(lib_name) else {
        return false;
    };
    let handle = unsafe { libc::dlopen(c_name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
    if handle.is_null() {
        false
    } else {
        unsafe {
            libc::dlclose(handle);
        }
        true
    }
}

fn count_vulkan_icds() -> usize {
    let mut count = 0usize;
    for env_key in ["VK_ICD_FILENAMES", "VK_DRIVER_FILES"] {
        if let Ok(raw) = std::env::var(env_key) {
            for seg in raw.split(':').filter(|s| !s.is_empty()) {
                if Path::new(seg).is_file() {
                    count += 1;
                }
            }
        }
    }
    for dir in [
        "/usr/share/vulkan/icd.d",
        "/etc/vulkan/icd.d",
        "/run/opengl-driver/share/vulkan/icd.d",
    ] {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("json") {
                    count += 1;
                }
            }
        }
    }
    count
}

fn check_vulkan_host() -> DoctorCheck {
    let loader_ok = can_dlopen("libvulkan.so.1");
    let icd_count = count_vulkan_icds();
    let remedy = "Install Vulkan loader & GPU ICD: Arch (`sudo pacman -S vulkan-icd-loader`), Fedora (`sudo dnf install vulkan-loader mesa-vulkan-drivers`), Ubuntu/Debian (`sudo apt install libvulkan1 mesa-vulkan-drivers`), openSUSE (`sudo zypper install libvulkan1`).".to_string();

    if !loader_ok {
        DoctorCheck {
            id: "host:vulkan".to_string(),
            status: CheckStatus::Fail,
            detail: "libvulkan.so.1 not loadable from host dynamic linker".to_string(),
            remediation: Some(remedy),
        }
    } else if icd_count == 0 {
        DoctorCheck {
            id: "host:vulkan".to_string(),
            status: CheckStatus::Warn,
            detail: "libvulkan.so.1 found, but no GPU ICD JSON detected in standard icd.d directories"
                .to_string(),
            remediation: Some(remedy),
        }
    } else {
        DoctorCheck {
            id: "host:vulkan".to_string(),
            status: CheckStatus::Pass,
            detail: format!("libvulkan.so.1 loaded ({icd_count} Vulkan ICD entry/entries found)"),
            remediation: None,
        }
    }
}

/// Runs all host and bundle diagnostics.
pub fn run_doctor(bundle_root: &Path) -> DoctorReport {
    let mut checks = Vec::new();

    match fs::read_to_string("/proc/cpuinfo") {
        Ok(cpuinfo) => checks.push(check_cpu_x86_64_v3(&cpuinfo)),
        Err(err) => checks.push(DoctorCheck {
            id: "cpu:x86-64-v3".to_string(),
            status: CheckStatus::Warn,
            detail: format!("could not read /proc/cpuinfo: {err}"),
            remediation: None,
        }),
    }

    let glibc_raw = unsafe {
        let ptr = gnu_get_libc_version();
        if ptr.is_null() {
            String::new()
        } else {
            std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    };
    checks.push(check_glibc_floor(&glibc_raw));

    match find_xwayland_bin() {
        Some(path) => checks.push(DoctorCheck {
            id: "host:xwayland".to_string(),
            status: CheckStatus::Pass,
            detail: format!("found at {}", path.display()),
            remediation: None,
        }),
        None => checks.push(DoctorCheck {
            id: "host:xwayland".to_string(),
            status: CheckStatus::Fail,
            detail: "Xwayland binary not found in PATH or standard locations".to_string(),
            remediation: Some(
                "Install Xwayland: Arch (`sudo pacman -S xorg-xwayland`), Fedora (`sudo dnf install xorg-x11-server-Xwayland`), Ubuntu/Debian (`sudo apt install xwayland`), openSUSE (`sudo zypper install xwayland`)."
                    .to_string(),
            ),
        }),
    }

    checks.push(check_vulkan_host());

    let wayland_disp = std::env::var("WAYLAND_DISPLAY").ok().filter(|v| !v.is_empty());
    let x11_disp = std::env::var("DISPLAY").ok().filter(|v| !v.is_empty());
    let gpu = detect_gpu_vendor();
    let session_check = if wayland_disp.is_some() || x11_disp.is_some() {
        DoctorCheck {
            id: "host:session".to_string(),
            status: CheckStatus::Pass,
            detail: format!(
                "wayland={}, x11={}, gpu={}",
                wayland_disp.as_deref().unwrap_or("none"),
                x11_disp.as_deref().unwrap_or("none"),
                gpu.as_str()
            ),
            remediation: None,
        }
    } else {
        DoctorCheck {
            id: "host:session".to_string(),
            status: CheckStatus::Warn,
            detail: format!("no active WAYLAND_DISPLAY or DISPLAY detected (gpu={})", gpu.as_str()),
            remediation: None,
        }
    };
    checks.push(session_check);

    checks.push(verify_bundle_integrity(bundle_root));

    let ok = !checks.iter().any(|c| c.status == CheckStatus::Fail);
    DoctorReport { checks, ok }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn glibc_floor_accepts_2_35_and_rejects_2_34() {
        assert_eq!(parse_glibc_version("2.35"), Some((2, 35)));
        assert_eq!(parse_glibc_version("2.40.1"), Some((2, 40)));
        assert!(is_glibc_supported(2, 35));
        assert!(is_glibc_supported(2, 39));
        assert!(!is_glibc_supported(2, 34));
        assert!(!is_glibc_supported(1, 99));
    }

    #[test]
    fn bundle_integrity_detects_missing_wsi_layer_and_invalid_json_and_passes_valid_bundle() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        assert_eq!(verify_bundle_integrity(root).status, CheckStatus::Fail);

        fs::create_dir_all(root.join("files/bin")).unwrap();
        fs::create_dir_all(root.join("files/lib")).unwrap();
        fs::create_dir_all(root.join("files/share/vulkan/implicit_layer.d")).unwrap();
        fs::write(root.join("files/bin/gamescope"), b"bin").unwrap();
        fs::write(
            root.join("files/lib/libVkLayer_FROG_gamescope_wsi_x86_64.so"),
            b"so",
        )
        .unwrap();

        let manifest_path =
            root.join("files/share/vulkan/implicit_layer.d/VkLayer_FROG_gamescope_wsi.x86_64.json");
        fs::write(
            &manifest_path,
            r#"{"layer":{"library_path":"../../../lib/libVkLayer_FROG_gamescope_wsi_x86_64.so"}}"#,
        )
        .unwrap();
        assert_eq!(
            verify_bundle_integrity(root).status,
            CheckStatus::Fail,
            "missing gamescopereaper binary must fail integrity check"
        );

        fs::write(root.join("files/bin/gamescopereaper"), b"bin").unwrap();
        fs::write(
            &manifest_path,
            r#"{"layer":{"library_path":"/usr/lib/libVkLayer_FROG_gamescope_wsi_x86_64.so"}}"#,
        )
        .unwrap();
        assert_eq!(
            verify_bundle_integrity(root).status,
            CheckStatus::Fail,
            "absolute library_path must fail portability check"
        );

        fs::write(
            &manifest_path,
            r#"{"layer":{"library_path":"../../../lib/libVkLayer_FROG_gamescope_wsi_x86_64.so"}}"#,
        )
        .unwrap();
        let pass = verify_bundle_integrity(root);
        assert_eq!(pass.id, "bundle:integrity");
        assert_eq!(pass.status, CheckStatus::Pass);
    }

    #[test]
    fn cpu_check_validates_x86_64_v3_flags() {
        let ok_cpu = "processor\t: 0\nflags\t\t: sse4_2 popcnt avx avx2 bmi1 bmi2 f16c fma movbe abm\n";
        assert_eq!(check_cpu_x86_64_v3(ok_cpu).status, CheckStatus::Pass);

        let old_cpu = "processor\t: 0\nflags\t\t: sse4_2 popcnt avx\n";
        assert_eq!(check_cpu_x86_64_v3(old_cpu).status, CheckStatus::Fail);
    }
}
