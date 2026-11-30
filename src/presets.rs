//! DX11/DX12 scaling presets and active monitor resolution detection.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::fs;
use std::path::Path;

/// Pixel dimensions for output or internal render resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

impl Resolution {
    /// Parses a `WxH` resolution string (e.g. `1920x1080`).
    pub fn parse(s: &str) -> Result<Self, String> {
        let trimmed = s.trim();
        let (w_str, h_str) = trimmed
            .split_once(['x', 'X'])
            .ok_or_else(|| format!("invalid resolution '{s}' (expected WxH, e.g. 1920x1080)"))?;

        let width: u32 = w_str
            .trim()
            .parse()
            .map_err(|_| format!("invalid width in resolution '{s}'"))?;
        let height: u32 = h_str
            .trim()
            .parse()
            .map_err(|_| format!("invalid height in resolution '{s}'"))?;

        if width == 0 || height == 0 {
            return Err(format!("resolution dimensions must be positive: '{s}'"));
        }

        Ok(Self { width, height })
    }
}

impl fmt::Display for Resolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width, self.height)
    }
}

/// Built-in DX11/DX12 scaling and presentation presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetKind {
    Native,
    FsrQuality,
    FsrBalanced,
    FsrPerformance,
    NisQuality,
    NisBalanced,
}

impl PresetKind {
    /// Parses a preset name (case-insensitive).
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "native" => Ok(Self::Native),
            "fsr-quality" => Ok(Self::FsrQuality),
            "fsr-balanced" => Ok(Self::FsrBalanced),
            "fsr-performance" => Ok(Self::FsrPerformance),
            "nis-quality" => Ok(Self::NisQuality),
            "nis-balanced" => Ok(Self::NisBalanced),
            _ => Err(format!(
                "unknown preset '{s}' (expected: native, fsr-quality, fsr-balanced, fsr-performance, nis-quality, nis-balanced)"
            )),
        }
    }

    /// Returns all available presets in display order.
    pub fn all() -> &'static [Self] {
        &[
            Self::Native,
            Self::FsrQuality,
            Self::FsrBalanced,
            Self::FsrPerformance,
            Self::NisQuality,
            Self::NisBalanced,
        ]
    }

    /// Returns the canonical CLI name for this preset.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Native => "native",
            Self::FsrQuality => "fsr-quality",
            Self::FsrBalanced => "fsr-balanced",
            Self::FsrPerformance => "fsr-performance",
            Self::NisQuality => "nis-quality",
            Self::NisBalanced => "nis-balanced",
        }
    }

    /// Returns a human-readable description of the preset.
    pub fn description(&self) -> &'static str {
        match self {
            Self::Native => "100% native resolution (frame pacing, isolation, cursor grab)",
            Self::FsrQuality => "AMD FSR 1.0 Quality (~77% render scale)",
            Self::FsrBalanced => "AMD FSR 1.0 Balanced (~67% render scale)",
            Self::FsrPerformance => "AMD FSR 1.0 Performance (~59% render scale)",
            Self::NisQuality => "NVIDIA Image Scaling Quality (~77% render scale)",
            Self::NisBalanced => "NVIDIA Image Scaling Balanced (~67% render scale)",
        }
    }

    /// Returns the Gamescope `-F` upscaler flag value, if any.
    pub fn scaler_flag(&self) -> Option<&'static str> {
        match self {
            Self::Native => None,
            Self::FsrQuality | Self::FsrBalanced | Self::FsrPerformance => Some("fsr"),
            Self::NisQuality | Self::NisBalanced => Some("nis"),
        }
    }

    /// Returns true if this preset downscales internal render resolution.
    pub fn is_scaling(&self) -> bool {
        !matches!(self, Self::Native)
    }

    /// Computes the even-aligned internal render resolution for a given output resolution.
    pub fn compute_render_resolution(&self, output: Resolution) -> Resolution {
        let factor = match self {
            Self::Native => return output,
            Self::FsrQuality | Self::NisQuality => 0.77_f32,
            Self::FsrBalanced | Self::NisBalanced => 2.0_f32 / 3.0_f32,
            Self::FsrPerformance => 0.59_f32,
        };

        Resolution {
            width: scale_even_dimension(output.width, factor),
            height: scale_even_dimension(output.height, factor),
        }
    }
}

fn scale_even_dimension(dim: u32, factor: f32) -> u32 {
    let rounded = (dim as f32 * factor).round() as u32;
    (rounded & !1).max(2)
}

/// Resolves the active output resolution from an optional env override and DRM modes.
/// Returns `None` if no override is set and DRM modes are empty or ambiguous.
pub fn detect_output_resolution_from_env_and_sysfs(
    env_override: Option<&str>,
    drm_modes: &[Resolution],
) -> Option<Resolution> {
    if let Some(raw) = env_override {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Resolution::parse(trimmed).ok();
        }
    }

    let mut unique: Vec<Resolution> = Vec::new();
    for mode in drm_modes {
        if !unique.contains(mode) {
            unique.push(*mode);
        }
    }

    if unique.len() == 1 {
        Some(unique[0])
    } else {
        None
    }
}

/// Detects the active monitor resolution from `DOLPHIN_GAMESCOPE_OUTPUT` or `/sys/class/drm`.
pub fn detect_active_monitor_resolution() -> Option<Resolution> {
    let env_override = std::env::var("DOLPHIN_GAMESCOPE_OUTPUT").ok();
    let drm_modes = read_drm_connected_modes(Path::new("/sys/class/drm"));
    detect_output_resolution_from_env_and_sysfs(env_override.as_deref(), &drm_modes)
}

fn read_drm_connected_modes(drm_root: &Path) -> Vec<Resolution> {
    let Ok(entries) = fs::read_dir(drm_root) else {
        return Vec::new();
    };

    let mut modes = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if !name_str.starts_with("card") || !name_str.contains('-') {
            continue;
        }

        let path = entry.path();
        if let Ok(status) = fs::read_to_string(path.join("status"))
            && status.trim() != "connected"
        {
            continue;
        }

        let Ok(raw_modes) = fs::read_to_string(path.join("modes")) else {
            continue;
        };

        if let Some(first_valid) = raw_modes
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .find_map(|line| Resolution::parse(line).ok())
        {
            modes.push(first_valid);
        }
    }

    modes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_parse_validates_format_and_positive_bounds() {
        assert_eq!(
            Resolution::parse("1920x1080").unwrap(),
            Resolution {
                width: 1920,
                height: 1080
            }
        );
        assert_eq!(
            Resolution::parse(" 2560X1440 ").unwrap(),
            Resolution {
                width: 2560,
                height: 1440
            }
        );
        assert!(Resolution::parse("1920").is_err());
        assert!(Resolution::parse("0x1080").is_err());
        assert!(Resolution::parse("1920x0").is_err());
        assert!(Resolution::parse("abcxdef").is_err());
    }

    #[test]
    fn scaling_presets_produce_even_dimensions_for_1080p_and_1440p() {
        let p1080 = Resolution {
            width: 1920,
            height: 1080,
        };
        let p1440 = Resolution {
            width: 2560,
            height: 1440,
        };

        assert_eq!(
            PresetKind::FsrQuality.compute_render_resolution(p1080),
            Resolution {
                width: 1478,
                height: 832
            }
        );
        assert_eq!(
            PresetKind::FsrQuality.compute_render_resolution(p1440),
            Resolution {
                width: 1970,
                height: 1108
            }
        );
        assert_eq!(
            PresetKind::FsrBalanced.compute_render_resolution(p1080),
            Resolution {
                width: 1280,
                height: 720
            }
        );
        assert_eq!(
            PresetKind::FsrBalanced.compute_render_resolution(p1440),
            Resolution {
                width: 1706,
                height: 960
            }
        );
        assert_eq!(
            PresetKind::FsrPerformance.compute_render_resolution(p1080),
            Resolution {
                width: 1132,
                height: 636
            }
        );
        let perf_1440 = PresetKind::FsrPerformance.compute_render_resolution(p1440);
        assert_eq!(perf_1440.width % 2, 0);
        assert_eq!(perf_1440.height % 2, 0);
        assert_eq!(PresetKind::Native.compute_render_resolution(p1080), p1080);
        assert_eq!(PresetKind::Native.scaler_flag(), None);
        assert_eq!(PresetKind::FsrQuality.scaler_flag(), Some("fsr"));
        assert_eq!(PresetKind::NisQuality.scaler_flag(), Some("nis"));
        assert_eq!(PresetKind::NisBalanced.scaler_flag(), Some("nis"));
    }

    #[test]
    fn detect_resolution_returns_none_when_multiple_distinct_monitors_are_ambiguous() {
        let modes = vec![
            Resolution {
                width: 1920,
                height: 1080,
            },
            Resolution {
                width: 2560,
                height: 1440,
            },
        ];
        assert_eq!(detect_output_resolution_from_env_and_sysfs(None, &modes), None);
        assert_eq!(
            detect_output_resolution_from_env_and_sysfs(Some("2560x1440"), &modes),
            Some(Resolution {
                width: 2560,
                height: 1440
            })
        );
    }

    #[test]
    fn detect_resolution_succeeds_for_single_or_identical_modes() {
        let single = vec![Resolution {
            width: 1920,
            height: 1080,
        }];
        let duplicated = vec![
            Resolution {
                width: 1920,
                height: 1080,
            },
            Resolution {
                width: 1920,
                height: 1080,
            },
        ];
        assert_eq!(
            detect_output_resolution_from_env_and_sysfs(None, &single),
            Some(single[0])
        );
        assert_eq!(
            detect_output_resolution_from_env_and_sysfs(None, &duplicated),
            Some(single[0])
        );
        assert_eq!(detect_output_resolution_from_env_and_sysfs(None, &[]), None);
    }

    #[test]
    fn read_drm_connected_modes_reads_only_connected_cards() {
        let temp = tempfile::tempdir().unwrap();
        let dp1 = temp.path().join("card0-DP-1");
        let hdmi1 = temp.path().join("card0-HDMI-A-1");
        fs::create_dir_all(&dp1).unwrap();
        fs::create_dir_all(&hdmi1).unwrap();

        fs::write(dp1.join("status"), "connected\n").unwrap();
        fs::write(dp1.join("modes"), "2560x1440\n1920x1080\n").unwrap();

        fs::write(hdmi1.join("status"), "disconnected\n").unwrap();
        fs::write(hdmi1.join("modes"), "1920x1080\n").unwrap();

        let modes = read_drm_connected_modes(temp.path());
        assert_eq!(
            modes,
            vec![Resolution {
                width: 2560,
                height: 1440
            }]
        );
    }
}
