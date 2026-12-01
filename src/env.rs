//! Proton, DX11/DX12, and GPU environment hygiene for nested Gamescope.

use crate::cli::LaunchConfig;
use std::collections::BTreeMap;
use std::path::Path;

use std::fs;

/// Detected primary GPU vendor on the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Unknown,
}

impl GpuVendor {
    /// Returns a human-readable vendor label.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Nvidia => "nvidia",
            Self::Amd => "amd",
            Self::Intel => "intel",
            Self::Unknown => "unknown",
        }
    }
}

/// Planned environment mutations and backend selection for launching Gamescope.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EnvironmentPlan {
    pub set_vars: Vec<(String, String)>,
    pub unset_vars: Vec<String>,
    pub chosen_backend: Option<String>,
    pub notes: Vec<String>,
}

/// Detects the host GPU vendor from `/dev/nvidiactl` and `/sys/bus/pci/devices`.
pub fn detect_gpu_vendor() -> GpuVendor {
    if Path::new("/dev/nvidiactl").exists() {
        return GpuVendor::Nvidia;
    }

    let Ok(entries) = fs::read_dir("/sys/bus/pci/devices") else {
        return GpuVendor::Unknown;
    };

    let mut fallback = GpuVendor::Unknown;
    for entry in entries.flatten() {
        let dev = entry.path();
        let Ok(class) = fs::read_to_string(dev.join("class")) else {
            continue;
        };
        if !class.trim().to_ascii_lowercase().starts_with("0x03") {
            continue;
        }
        let Ok(vendor) = fs::read_to_string(dev.join("vendor")) else {
            continue;
        };
        match vendor.trim().to_ascii_lowercase().as_str() {
            "0x10de" => return GpuVendor::Nvidia,
            "0x1002" => return GpuVendor::Amd,
            "0x8086" => fallback = GpuVendor::Intel,
            _ => {}
        }
    }

    fallback
}

/// Prepends `entry` to a `:`-separated path variable without duplicating entries.
pub fn prepend_colon_path(existing: Option<&str>, entry: &Path) -> String {
    let target = entry.to_string_lossy();
    let mut parts: Vec<String> = vec![target.to_string()];

    if let Some(raw) = existing {
        for seg in raw.split(':').map(str::trim).filter(|s| !s.is_empty()) {
            if seg != target.as_ref() && !parts.iter().any(|p| p == seg) {
                parts.push(seg.to_string());
            }
        }
    }

    parts.join(":")
}

/// Prepends `bundle_layer_dir` to `VK_ADD_LAYER_PATH` without duplicating entries.
pub fn merge_vk_layer_path(existing: Option<&str>, bundle_layer_dir: &Path) -> String {
    prepend_colon_path(existing, bundle_layer_dir)
}

fn is_steam_runtime_segment(seg: &str) -> bool {
    seg.contains("steam-runtime") || seg.contains("ubuntu12_")
}

/// Strips `steam-runtime` and `ubuntu12_` segments from `LD_LIBRARY_PATH`.
pub fn sanitize_ld_library_path(raw: &str) -> String {
    raw.split(':')
        .map(str::trim)
        .filter(|seg| !seg.is_empty() && !is_steam_runtime_segment(seg))
        .collect::<Vec<_>>()
        .join(":")
}

fn has_non_empty_env(host_env: &BTreeMap<String, String>, key: &str) -> bool {
    host_env.get(key).is_some_and(|v| !v.trim().is_empty())
}

fn is_truthy_env(host_env: &BTreeMap<String, String>, key: &str) -> bool {
    host_env.get(key).is_some_and(|raw| {
        let trimmed = raw.trim();
        !trimmed.is_empty() && trimmed != "0" && !trimmed.eq_ignore_ascii_case("false")
    })
}

/// Builds the environment plan and backend choice for nested Gamescope.
pub fn build_environment_plan(
    bundle_root: &Path,
    cfg: &LaunchConfig,
    host_env: &BTreeMap<String, String>,
    gpu_vendor: GpuVendor,
    xwayland_bin: Option<&Path>,
) -> EnvironmentPlan {
    let mut plan = EnvironmentPlan::default();

    let layer_dir = bundle_root.join("files/share/vulkan/implicit_layer.d");
    // VK_ADD_IMPLICIT_LAYER_PATH lets modern Vulkan loaders activate the layer
    // automatically when Gamescope exports ENABLE_GAMESCOPE_WSI=1 for children;
    // keep VK_ADD_LAYER_PATH as fallback for older loaders.
    for env_key in ["VK_ADD_IMPLICIT_LAYER_PATH", "VK_ADD_LAYER_PATH"] {
        let merged = merge_vk_layer_path(host_env.get(env_key).map(String::as_str), &layer_dir);
        plan.set_vars.push((env_key.to_string(), merged));
    }

    let keep_steam_rt = is_truthy_env(host_env, "DOLPHIN_GAMESCOPE_KEEP_STEAM_RUNTIME_LD");
    if !keep_steam_rt
        && let Some(raw_ld) = host_env.get("LD_LIBRARY_PATH")
        && raw_ld.split(':').any(is_steam_runtime_segment)
    {
        let sanitized = sanitize_ld_library_path(raw_ld);
        if sanitized.is_empty() {
            plan.unset_vars.push("LD_LIBRARY_PATH".to_string());
        } else {
            plan.set_vars
                .push(("LD_LIBRARY_PATH".to_string(), sanitized));
        }
    }

    let expose_wayland = cfg.expose_wayland
        || cfg
            .raw_gamescope_args
            .iter()
            .any(|arg| arg == "--expose-wayland");
    if is_truthy_env(host_env, "PROTON_ENABLE_WAYLAND") && !expose_wayland {
        plan.unset_vars.push("PROTON_ENABLE_WAYLAND".to_string());
        plan.notes.push(
            "info: disabled PROTON_ENABLE_WAYLAND inside nested Gamescope (pass --expose-wayland to keep it)"
                .to_string(),
        );
    }

    if cfg.hdr {
        if !has_non_empty_env(host_env, "DXVK_HDR") {
            plan.set_vars
                .push(("DXVK_HDR".to_string(), "1".to_string()));
        }
        if !has_non_empty_env(host_env, "ENABLE_HDR_WSI") {
            plan.set_vars
                .push(("ENABLE_HDR_WSI".to_string(), "1".to_string()));
        }
    }

    let bin_dir = bundle_root.join("files/bin");
    if bin_dir.is_dir() {
        let merged_path = prepend_colon_path(host_env.get("PATH").map(String::as_str), &bin_dir);
        plan.set_vars.push(("PATH".to_string(), merged_path));
    }

    let x11_locale = Path::new("/usr/share/X11/locale");
    if x11_locale.is_dir() && !has_non_empty_env(host_env, "XLOCALEDIR") {
        plan.set_vars
            .push(("XLOCALEDIR".to_string(), x11_locale.display().to_string()));
    }

    let scripts_dir = bundle_root.join("files/share/gamescope/scripts");
    if scripts_dir.is_dir() && !has_non_empty_env(host_env, "GAMESCOPE_SCRIPT_PATH") {
        plan.set_vars.push((
            "GAMESCOPE_SCRIPT_PATH".to_string(),
            scripts_dir.display().to_string(),
        ));
    }

    if let Some(xw) = xwayland_bin
        && !has_non_empty_env(host_env, "WLR_XWAYLAND")
    {
        plan.set_vars
            .push(("WLR_XWAYLAND".to_string(), xw.display().to_string()));
    }

    if gpu_vendor == GpuVendor::Nvidia
        && !has_non_empty_env(host_env, "gamescope_drm_debug_disable_explicit_sync")
    {
        plan.set_vars.push((
            "gamescope_drm_debug_disable_explicit_sync".to_string(),
            "true".to_string(),
        ));
        plan.notes.push(
            "info: enabled gamescope_drm_debug_disable_explicit_sync=true for NVIDIA explicit-sync compatibility"
                .to_string(),
        );
    }

    plan.chosen_backend = host_env
        .get("DOLPHIN_GAMESCOPE_BACKEND")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| {
            if has_non_empty_env(host_env, "WAYLAND_DISPLAY") {
                Some("wayland".to_string())
            } else if has_non_empty_env(host_env, "DISPLAY") {
                Some("sdl".to_string())
            } else {
                None
            }
        });

    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn vk_add_layer_path_prepends_bundle_and_deduplicates_existing() {
        let bundle_dir = Path::new("/bundle/files/share/vulkan/implicit_layer.d");
        assert_eq!(
            merge_vk_layer_path(
                Some("/opt/layers:/bundle/files/share/vulkan/implicit_layer.d"),
                bundle_dir,
            ),
            "/bundle/files/share/vulkan/implicit_layer.d:/opt/layers"
        );
        assert_eq!(
            merge_vk_layer_path(None, bundle_dir),
            "/bundle/files/share/vulkan/implicit_layer.d"
        );
    }

    #[test]
    fn sanitize_ld_library_path_strips_steam_runtime_and_preserves_custom_and_ld_preload() {
        let raw = "/home/user/.steam/ubuntu12_32/steam-runtime/lib/x86_64-linux-gnu:/usr/local/lib:/opt/steam-runtime/usr/lib:/opt/custom/lib";
        assert_eq!(
            sanitize_ld_library_path(raw),
            "/usr/local/lib:/opt/custom/lib"
        );

        let mut host_env = BTreeMap::new();
        host_env.insert("LD_LIBRARY_PATH".to_string(), raw.to_string());
        host_env.insert(
            "LD_PRELOAD".to_string(),
            "/usr/lib/libMangoHud.so".to_string(),
        );

        let plan = build_environment_plan(
            Path::new("/bundle"),
            &LaunchConfig::default(),
            &host_env,
            GpuVendor::Amd,
            None,
        );

        assert!(!plan.unset_vars.iter().any(|k| k == "LD_PRELOAD"));
        assert!(
            plan.set_vars
                .iter()
                .any(|(k, v)| k == "LD_LIBRARY_PATH" && v == "/usr/local/lib:/opt/custom/lib")
        );
    }

    #[test]
    fn sanitize_ld_library_path_can_be_kept_with_opt_out_env() {
        let raw = "/home/user/.steam/ubuntu12_32/steam-runtime/lib:/usr/local/lib";
        let mut host_env = BTreeMap::new();
        host_env.insert("LD_LIBRARY_PATH".to_string(), raw.to_string());
        host_env.insert(
            "DOLPHIN_GAMESCOPE_KEEP_STEAM_RUNTIME_LD".to_string(),
            "1".to_string(),
        );

        let plan = build_environment_plan(
            Path::new("/bundle"),
            &LaunchConfig::default(),
            &host_env,
            GpuVendor::Intel,
            None,
        );

        assert!(!plan.unset_vars.iter().any(|k| k == "LD_LIBRARY_PATH"));
        assert!(!plan.set_vars.iter().any(|(k, _)| k == "LD_LIBRARY_PATH"));
    }

    #[test]
    fn proton_enable_wayland_unset_by_default_and_preserved_when_expose_wayland_set() {
        let mut host_env = BTreeMap::new();
        host_env.insert("PROTON_ENABLE_WAYLAND".to_string(), "1".to_string());

        let plan_default = build_environment_plan(
            Path::new("/bundle"),
            &LaunchConfig::default(),
            &host_env,
            GpuVendor::Nvidia,
            None,
        );
        assert!(
            plan_default
                .unset_vars
                .iter()
                .any(|k| k == "PROTON_ENABLE_WAYLAND")
        );
        assert!(
            plan_default
                .notes
                .iter()
                .any(|n| n.contains("PROTON_ENABLE_WAYLAND"))
        );

        let cfg_expose = LaunchConfig {
            expose_wayland: true,
            ..LaunchConfig::default()
        };
        let plan_expose = build_environment_plan(
            Path::new("/bundle"),
            &cfg_expose,
            &host_env,
            GpuVendor::Nvidia,
            None,
        );
        assert!(
            !plan_expose
                .unset_vars
                .iter()
                .any(|k| k == "PROTON_ENABLE_WAYLAND")
        );

        let cfg_raw_expose = LaunchConfig {
            raw_gamescope_args: vec!["--expose-wayland".to_string()],
            ..LaunchConfig::default()
        };
        let plan_raw_expose = build_environment_plan(
            Path::new("/bundle"),
            &cfg_raw_expose,
            &host_env,
            GpuVendor::Nvidia,
            None,
        );
        assert!(
            !plan_raw_expose
                .unset_vars
                .iter()
                .any(|k| k == "PROTON_ENABLE_WAYLAND")
        );
    }

    #[test]
    fn hdr_sets_dxvk_and_wsi_vars_without_overriding_user_values() {
        let cfg = LaunchConfig {
            hdr: true,
            ..LaunchConfig::default()
        };
        let mut host_env = BTreeMap::new();
        host_env.insert("DXVK_HDR".to_string(), "0".to_string());

        let plan = build_environment_plan(
            Path::new("/bundle"),
            &cfg,
            &host_env,
            GpuVendor::Amd,
            None,
        );

        assert!(!plan.set_vars.iter().any(|(k, _)| k == "DXVK_HDR"));
        assert!(
            plan.set_vars
                .iter()
                .any(|(k, v)| k == "ENABLE_HDR_WSI" && v == "1")
        );
    }

    #[test]
    fn backend_selection_prefers_wayland_on_wayland_session_and_sdl_on_x11() {
        let mut wayland_env = BTreeMap::new();
        wayland_env.insert("WAYLAND_DISPLAY".to_string(), "wayland-0".to_string());
        wayland_env.insert("DISPLAY".to_string(), ":0".to_string());
        let plan_wl = build_environment_plan(
            Path::new("/bundle"),
            &LaunchConfig::default(),
            &wayland_env,
            GpuVendor::Unknown,
            None,
        );
        assert_eq!(plan_wl.chosen_backend.as_deref(), Some("wayland"));

        let mut x11_env = BTreeMap::new();
        x11_env.insert("DISPLAY".to_string(), ":0".to_string());
        let plan_x11 = build_environment_plan(
            Path::new("/bundle"),
            &LaunchConfig::default(),
            &x11_env,
            GpuVendor::Unknown,
            None,
        );
        assert_eq!(plan_x11.chosen_backend.as_deref(), Some("sdl"));

        let mut override_env = wayland_env;
        override_env.insert(
            "DOLPHIN_GAMESCOPE_BACKEND".to_string(),
            "sdl".to_string(),
        );
        let plan_override = build_environment_plan(
            Path::new("/bundle"),
            &LaunchConfig::default(),
            &override_env,
            GpuVendor::Unknown,
            None,
        );
        assert_eq!(plan_override.chosen_backend.as_deref(), Some("sdl"));
    }

    #[test]
    fn script_path_and_wlr_xwayland_are_set_when_present_and_not_overridden() {
        let temp = tempfile::tempdir().unwrap();
        let bin_dir = temp.path().join("files/bin");
        let scripts_dir = temp.path().join("files/share/gamescope/scripts");
        fs::create_dir_all(&bin_dir).unwrap();
        fs::create_dir_all(&scripts_dir).unwrap();

        let mut host_env = BTreeMap::new();
        host_env.insert("PATH".to_string(), "/usr/bin:/bin".to_string());
        let plan = build_environment_plan(
            temp.path(),
            &LaunchConfig::default(),
            &host_env,
            GpuVendor::Amd,
            Some(Path::new("/usr/bin/Xwayland")),
        );

        assert!(plan.set_vars.iter().any(|(k, v)| {
            k == "VK_ADD_IMPLICIT_LAYER_PATH"
                && v == &temp
                    .path()
                    .join("files/share/vulkan/implicit_layer.d")
                    .display()
                    .to_string()
        }));
        assert!(plan.set_vars.iter().any(|(k, v)| {
            k == "PATH" && v == &format!("{}:/usr/bin:/bin", bin_dir.display())
        }));
        assert!(plan.set_vars.iter().any(|(k, v)| {
            k == "GAMESCOPE_SCRIPT_PATH" && v == &scripts_dir.display().to_string()
        }));
        assert!(
            plan.set_vars
                .iter()
                .any(|(k, v)| k == "WLR_XWAYLAND" && v == "/usr/bin/Xwayland")
        );
    }

    #[test]
    fn nvidia_disables_explicit_sync_unless_overridden() {
        let empty = BTreeMap::new();
        let plan_nv = build_environment_plan(
            Path::new("/bundle"),
            &LaunchConfig::default(),
            &empty,
            GpuVendor::Nvidia,
            None,
        );
        assert!(plan_nv.set_vars.iter().any(|(k, v)| {
            k == "gamescope_drm_debug_disable_explicit_sync" && v == "true"
        }));

        let plan_amd = build_environment_plan(
            Path::new("/bundle"),
            &LaunchConfig::default(),
            &empty,
            GpuVendor::Amd,
            None,
        );
        assert!(
            !plan_amd
                .set_vars
                .iter()
                .any(|(k, _)| k == "gamescope_drm_debug_disable_explicit_sync")
        );

        let mut override_env = BTreeMap::new();
        override_env.insert(
            "gamescope_drm_debug_disable_explicit_sync".to_string(),
            "false".to_string(),
        );
        let plan_override = build_environment_plan(
            Path::new("/bundle"),
            &LaunchConfig::default(),
            &override_env,
            GpuVendor::Nvidia,
            None,
        );
        assert!(
            !plan_override
                .set_vars
                .iter()
                .any(|(k, _)| k == "gamescope_drm_debug_disable_explicit_sync")
        );
    }
}
