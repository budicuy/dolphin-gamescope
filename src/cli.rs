//! CLI argument parser and Gamescope flag builder.

use crate::presets::{PresetKind, Resolution};

/// Window presentation mode for nested Gamescope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowMode {
    Fullscreen,
    Borderless,
    Windowed,
}

impl WindowMode {
    /// Parses a window mode string (`fullscreen`, `borderless`, `windowed`).
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fullscreen" => Ok(Self::Fullscreen),
            "borderless" => Ok(Self::Borderless),
            "windowed" => Ok(Self::Windowed),
            _ => Err(format!(
                "unknown window mode '{s}' (expected: fullscreen, borderless, windowed)"
            )),
        }
    }
}

/// Parsed wrapper + passthrough configuration for launching a game inside Gamescope.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LaunchConfig {
    pub preset: Option<PresetKind>,
    pub output: Option<Resolution>,
    pub render: Option<Resolution>,
    pub refresh_hz: Option<u32>,
    pub unfocused_fps: Option<u32>,
    pub window_mode: Option<WindowMode>,
    pub sharpness: Option<u8>,
    pub hdr: bool,
    pub vrr: bool,
    pub grab_cursor: Option<bool>,
    pub mangoapp: bool,
    pub expose_wayland: bool,
    pub raw_gamescope_args: Vec<String>,
    pub command: Vec<String>,
}

/// Top-level CLI command mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandMode {
    Doctor { json: bool },
    Version,
    Presets,
    Help,
    Launch(LaunchConfig),
}

/// Returns the CLI usage text.
pub fn help_text() -> &'static str {
    "\
Usage:
  dolphin-gamescope doctor [--json]
  dolphin-gamescope version
  dolphin-gamescope presets
  dolphin-gamescope [WRAPPER_FLAGS] [GAMESCOPE_FLAGS] -- <COMMAND...>

Wrapper flags:
  --preset <name>          native | fsr-quality | fsr-balanced | fsr-performance | nis-quality | nis-balanced
  --output <WxH>           Output display resolution (e.g. 1920x1080)
  --render <WxH>           Explicit internal render resolution override
  --refresh <Hz>           Nested refresh rate limit (-r)
  --unfocused-fps <Hz>     Unfocused refresh rate limit (-o)
  --window-mode <mode>     fullscreen | borderless | windowed
  --sharpness <0..20>      Upscaler sharpness
  --hdr                    Enable HDR output (--hdr-enabled + DXVK_HDR=1 + ENABLE_HDR_WSI=1)
  --vrr                    Enable adaptive sync (--adaptive-sync)
  --grab-cursor            Force cursor grab (--force-grab-cursor)
  --no-grab-cursor         Disable preset default cursor grab
  --mangoapp               Enable mangoapp overlay if available in PATH
  --expose-wayland         Preserve PROTON_ENABLE_WAYLAND and pass --expose-wayland"
}

/// Parses CLI arguments (including `argv[0]`) and `DOLPHIN_GAMESCOPE_*` env defaults.
pub fn parse_args<I, S>(args: I) -> Result<CommandMode, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    parse_args_with_env(args, |key| std::env::var(key).ok())
}

fn parse_args_with_env<I, S, F>(args: I, env_get: F) -> Result<CommandMode, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
    F: Fn(&str) -> Option<String>,
{
    let items: Vec<String> = args
        .into_iter()
        .skip(1)
        .map(|s| s.as_ref().to_string())
        .collect();

    if items.is_empty() {
        return Ok(CommandMode::Help);
    }

    match items[0].as_str() {
        "help" | "--help" => return Ok(CommandMode::Help),
        "version" | "--version" => return Ok(CommandMode::Version),
        "presets" => return Ok(CommandMode::Presets),
        "doctor" => {
            let mut json = false;
            for arg in &items[1..] {
                match arg.as_str() {
                    "--json" => json = true,
                    other => return Err(format!("unknown doctor flag '{other}'")),
                }
            }
            return Ok(CommandMode::Doctor { json });
        }
        _ => {}
    }

    let mut cfg = LaunchConfig::default();
    apply_env_defaults(&mut cfg, &env_get)?;

    let mut idx = 0;
    while idx < items.len() {
        let arg = &items[idx];
        if arg == "--" {
            cfg.command = items[idx + 1..].to_vec();
            break;
        }

        if let Some((flag, inline_val)) = split_eq_flag(arg) {
            match flag {
                "--preset" => cfg.preset = Some(PresetKind::parse(inline_val)?),
                "--output" => cfg.output = Some(Resolution::parse(inline_val)?),
                "--render" => cfg.render = Some(Resolution::parse(inline_val)?),
                "--refresh" => cfg.refresh_hz = Some(parse_positive_u32(inline_val, "--refresh")?),
                "--unfocused-fps" => {
                    cfg.unfocused_fps = Some(parse_positive_u32(inline_val, "--unfocused-fps")?)
                }
                "--window-mode" => cfg.window_mode = Some(WindowMode::parse(inline_val)?),
                "--sharpness" => cfg.sharpness = Some(parse_sharpness(inline_val)?),
                _ => cfg.raw_gamescope_args.push(arg.clone()),
            }
            idx += 1;
            continue;
        }

        match arg.as_str() {
            "--help" => return Ok(CommandMode::Help),
            "--preset" => {
                let val = take_next_value(&items, &mut idx, "--preset")?;
                cfg.preset = Some(PresetKind::parse(&val)?);
            }
            "--output" => {
                let val = take_next_value(&items, &mut idx, "--output")?;
                cfg.output = Some(Resolution::parse(&val)?);
            }
            "--render" => {
                let val = take_next_value(&items, &mut idx, "--render")?;
                cfg.render = Some(Resolution::parse(&val)?);
            }
            "--refresh" => {
                let val = take_next_value(&items, &mut idx, "--refresh")?;
                cfg.refresh_hz = Some(parse_positive_u32(&val, "--refresh")?);
            }
            "--unfocused-fps" => {
                let val = take_next_value(&items, &mut idx, "--unfocused-fps")?;
                cfg.unfocused_fps = Some(parse_positive_u32(&val, "--unfocused-fps")?);
            }
            "--window-mode" => {
                let val = take_next_value(&items, &mut idx, "--window-mode")?;
                cfg.window_mode = Some(WindowMode::parse(&val)?);
            }
            "--sharpness" => {
                let val = take_next_value(&items, &mut idx, "--sharpness")?;
                cfg.sharpness = Some(parse_sharpness(&val)?);
            }
            "--hdr" => cfg.hdr = true,
            "--vrr" => cfg.vrr = true,
            "--grab-cursor" => cfg.grab_cursor = Some(true),
            "--no-grab-cursor" => cfg.grab_cursor = Some(false),
            "--mangoapp" => cfg.mangoapp = true,
            "--expose-wayland" => {
                cfg.expose_wayland = true;
                cfg.raw_gamescope_args.push(arg.clone());
            }
            "--hdr-enabled" => {
                cfg.hdr = true;
                cfg.raw_gamescope_args.push(arg.clone());
            }
            _ => cfg.raw_gamescope_args.push(arg.clone()),
        }
        idx += 1;
    }

    Ok(CommandMode::Launch(cfg))
}

fn apply_env_defaults<F>(cfg: &mut LaunchConfig, env_get: &F) -> Result<(), String>
where
    F: Fn(&str) -> Option<String>,
{
    if let Some(val) = non_empty_env(env_get, "DOLPHIN_GAMESCOPE_PRESET") {
        cfg.preset = Some(PresetKind::parse(&val)?);
    }
    if let Some(val) = non_empty_env(env_get, "DOLPHIN_GAMESCOPE_OUTPUT") {
        cfg.output = Some(Resolution::parse(&val)?);
    }
    if let Some(val) = non_empty_env(env_get, "DOLPHIN_GAMESCOPE_RENDER") {
        cfg.render = Some(Resolution::parse(&val)?);
    }
    if let Some(val) = non_empty_env(env_get, "DOLPHIN_GAMESCOPE_REFRESH") {
        cfg.refresh_hz = Some(parse_positive_u32(&val, "DOLPHIN_GAMESCOPE_REFRESH")?);
    }
    if let Some(val) = non_empty_env(env_get, "DOLPHIN_GAMESCOPE_UNFOCUSED_FPS") {
        cfg.unfocused_fps = Some(parse_positive_u32(&val, "DOLPHIN_GAMESCOPE_UNFOCUSED_FPS")?);
    }
    if let Some(val) = non_empty_env(env_get, "DOLPHIN_GAMESCOPE_WINDOW_MODE") {
        cfg.window_mode = Some(WindowMode::parse(&val)?);
    }
    if let Some(val) = non_empty_env(env_get, "DOLPHIN_GAMESCOPE_SHARPNESS") {
        cfg.sharpness = Some(parse_sharpness(&val)?);
    }
    if parse_bool_env(env_get, "DOLPHIN_GAMESCOPE_HDR") {
        cfg.hdr = true;
    }
    if parse_bool_env(env_get, "DOLPHIN_GAMESCOPE_VRR") {
        cfg.vrr = true;
    }
    if let Some(val) = non_empty_env(env_get, "DOLPHIN_GAMESCOPE_GRAB_CURSOR") {
        cfg.grab_cursor = Some(matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "yes"));
    }
    if parse_bool_env(env_get, "DOLPHIN_GAMESCOPE_MANGOAPP") {
        cfg.mangoapp = true;
    }
    if parse_bool_env(env_get, "DOLPHIN_GAMESCOPE_EXPOSE_WAYLAND") {
        cfg.expose_wayland = true;
    }

    Ok(())
}

fn non_empty_env<F>(env_get: &F, key: &str) -> Option<String>
where
    F: Fn(&str) -> Option<String>,
{
    env_get(key).and_then(|v| {
        let trimmed = v.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn parse_bool_env<F>(env_get: &F, key: &str) -> bool
where
    F: Fn(&str) -> Option<String>,
{
    non_empty_env(env_get, key)
        .is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
}

fn split_eq_flag(arg: &str) -> Option<(&str, &str)> {
    if !arg.starts_with("--") {
        return None;
    }
    arg.split_once('=')
}

fn take_next_value(items: &[String], idx: &mut usize, flag: &str) -> Result<String, String> {
    let next = *idx + 1;
    if next >= items.len() || items[next] == "--" {
        return Err(format!("missing value for flag '{flag}'"));
    }
    *idx = next;
    Ok(items[next].clone())
}

fn parse_positive_u32(raw: &str, flag: &str) -> Result<u32, String> {
    let val: u32 = raw
        .trim()
        .parse()
        .map_err(|_| format!("invalid integer for {flag}: '{raw}'"))?;
    if val == 0 {
        return Err(format!("{flag} must be greater than 0"));
    }
    Ok(val)
}

fn parse_sharpness(raw: &str) -> Result<u8, String> {
    let val: u8 = raw
        .trim()
        .parse()
        .map_err(|_| format!("invalid sharpness '{raw}' (expected 0..=20)"))?;
    if val > 20 {
        return Err(format!("sharpness {val} out of range (expected 0..=20)"));
    }
    Ok(val)
}

fn has_raw_flag(raw_args: &[String], flags: &[&str]) -> bool {
    raw_args.iter().any(|arg| {
        flags.iter().any(|&flag| {
            arg == flag
                || arg.starts_with(&format!("{flag}="))
                || (flag.len() == 2 && flag.starts_with('-') && arg.starts_with(flag))
        })
    })
}

/// Builds the final Gamescope argument list and returns `(args, warnings)`.
pub fn build_gamescope_args(
    cfg: &LaunchConfig,
    detected_output: Option<Resolution>,
    chosen_backend: Option<&str>,
    mangoapp_available: bool,
) -> (Vec<String>, Vec<String>) {
    let mut args = Vec::new();
    let mut warnings = Vec::new();
    let raw = &cfg.raw_gamescope_args;

    let has_w_out = has_raw_flag(raw, &["-W", "--output-width"]);
    let has_h_out = has_raw_flag(raw, &["-H", "--output-height"]);
    let has_w_in = has_raw_flag(raw, &["-w", "--nested-width"]);
    let has_h_in = has_raw_flag(raw, &["-h", "--nested-height"]);
    let has_filter = has_raw_flag(raw, &["-F", "--filter"]);
    let has_window = has_raw_flag(raw, &["-f", "--fullscreen", "-b", "--borderless"]);
    let has_refresh = has_raw_flag(raw, &["-r", "--nested-refresh"]);
    let has_unfocused = has_raw_flag(raw, &["-o", "--nested-unfocused-refresh"]);
    let has_grab = has_raw_flag(raw, &["--force-grab-cursor"]);
    let has_sharpness = has_raw_flag(raw, &["--sharpness", "--fsr-sharpness"]);
    let has_hdr = has_raw_flag(raw, &["--hdr-enabled"]);
    let has_vrr = has_raw_flag(raw, &["--adaptive-sync"]);
    let has_backend = has_raw_flag(raw, &["--backend"]);
    let has_mangoapp = has_raw_flag(raw, &["--mangoapp"]);
    let has_expose_wayland = has_raw_flag(raw, &["--expose-wayland"]);

    let effective_output = cfg
        .output
        .or_else(|| if cfg.preset.is_some() { detected_output } else { None });

    if let Some(preset) = cfg.preset
        && preset.is_scaling()
        && cfg.output.is_none()
        && detected_output.is_none()
        && cfg.render.is_none()
        && !(has_w_out && has_h_out)
    {
        warnings.push(format!(
            "warning: could not uniquely detect output resolution for preset '{}'; launching without forced -W/-H/-w/-h (pass --output WxH to enable exact render scaling)",
            preset.as_str()
        ));
    }

    if let Some(out) = effective_output {
        if !has_w_out {
            args.push("-W".to_string());
            args.push(out.width.to_string());
        }
        if !has_h_out {
            args.push("-H".to_string());
            args.push(out.height.to_string());
        }
    }

    let effective_render = cfg.render.or_else(|| {
        effective_output.and_then(|out| cfg.preset.map(|p| p.compute_render_resolution(out)))
    });

    if let Some(ren) = effective_render {
        if !has_w_in {
            args.push("-w".to_string());
            args.push(ren.width.to_string());
        }
        if !has_h_in {
            args.push("-h".to_string());
            args.push(ren.height.to_string());
        }
    }

    if let Some(preset) = cfg.preset
        && let Some(scaler) = preset.scaler_flag()
        && !has_filter
    {
        args.push("-F".to_string());
        args.push(scaler.to_string());
    }

    if !has_window {
        let effective_window = cfg.window_mode.or(if cfg.preset.is_some() {
            Some(WindowMode::Fullscreen)
        } else {
            None
        });
        match effective_window {
            Some(WindowMode::Fullscreen) => args.push("-f".to_string()),
            Some(WindowMode::Borderless) => args.push("-b".to_string()),
            Some(WindowMode::Windowed) | None => {}
        }
    }

    if let Some(hz) = cfg.refresh_hz
        && !has_refresh
    {
        args.push("-r".to_string());
        args.push(hz.to_string());
    }

    if let Some(ufps) = cfg.unfocused_fps
        && !has_unfocused
    {
        args.push("-o".to_string());
        args.push(ufps.to_string());
    }

    if let Some(sharpness) = cfg.sharpness
        && !has_sharpness
    {
        args.push("--sharpness".to_string());
        args.push(sharpness.to_string());
    }

    if cfg.hdr && !has_hdr {
        args.push("--hdr-enabled".to_string());
    }

    if cfg.vrr && !has_vrr {
        args.push("--adaptive-sync".to_string());
    }

    let effective_grab = cfg.grab_cursor.unwrap_or(cfg.preset.is_some());
    if effective_grab && !has_grab {
        args.push("--force-grab-cursor".to_string());
    }

    if let Some(backend) = chosen_backend
        && !has_backend
    {
        args.push("--backend".to_string());
        args.push(backend.to_string());
    }

    if cfg.mangoapp && !has_mangoapp {
        if mangoapp_available {
            args.push("--mangoapp".to_string());
        } else {
            warnings.push(
                "warning: --mangoapp requested but 'mangoapp' was not found in PATH; continuing without mangoapp"
                    .to_string(),
            );
        }
    }

    if cfg.expose_wayland && !has_expose_wayland {
        args.push("--expose-wayland".to_string());
    }

    args.extend(raw.iter().cloned());

    (args, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn raw_passthrough_without_preset_does_not_force_fullscreen_or_grab_cursor() {
        let mode = parse_args_with_env(
            [
                "dolphin-gamescope",
                "-w",
                "1280",
                "-h",
                "720",
                "--",
                "wine",
                "game.exe",
            ],
            |_| None,
        )
        .expect("parse should succeed");

        let CommandMode::Launch(cfg) = mode else {
            panic!("expected Launch mode");
        };
        assert_eq!(cfg.command, vec!["wine", "game.exe"]);

        let (args, warnings) = build_gamescope_args(&cfg, None, Some("wayland"), true);
        assert!(warnings.is_empty());
        assert!(!args.iter().any(|a| a == "-f" || a == "--fullscreen"));
        assert!(!args.iter().any(|a| a == "--force-grab-cursor"));
        assert!(args.windows(2).any(|w| w == ["-w", "1280"]));
        assert!(args.windows(2).any(|w| w == ["-h", "720"]));
        assert!(args.windows(2).any(|w| w == ["--backend", "wayland"]));
    }

    #[test]
    fn preset_applies_fullscreen_grab_cursor_and_explicit_overrides_win() {
        let mode = parse_args_with_env(
            [
                "dolphin-gamescope",
                "--preset",
                "fsr-balanced",
                "--output",
                "1920x1080",
                "--window-mode",
                "borderless",
                "--unfocused-fps",
                "15",
                "--",
                "proton",
                "run",
                "Game.exe",
            ],
            |_| None,
        )
        .expect("parse should succeed");

        let CommandMode::Launch(cfg) = mode else {
            panic!("expected Launch mode");
        };
        let (args, warnings) = build_gamescope_args(&cfg, None, None, true);
        assert!(warnings.is_empty());
        assert!(args.windows(2).any(|w| w == ["-W", "1920"]));
        assert!(args.windows(2).any(|w| w == ["-H", "1080"]));
        assert!(args.windows(2).any(|w| w == ["-w", "1280"]));
        assert!(args.windows(2).any(|w| w == ["-h", "720"]));
        assert!(args.windows(2).any(|w| w == ["-F", "fsr"]));
        assert!(args.iter().any(|a| a == "-b"));
        assert!(!args.iter().any(|a| a == "-f"));
        assert!(args.windows(2).any(|w| w == ["-o", "15"]));
        assert!(args.iter().any(|a| a == "--force-grab-cursor"));
    }

    #[test]
    fn explicit_raw_flags_override_preset_defaults() {
        let mode = parse_args_with_env(
            [
                "dolphin-gamescope",
                "--preset",
                "fsr-quality",
                "--output",
                "1920x1080",
                "-F",
                "nis",
                "-b",
                "--backend",
                "sdl",
                "--",
                "game.exe",
            ],
            |_| None,
        )
        .unwrap();

        let CommandMode::Launch(cfg) = mode else {
            panic!("expected Launch mode");
        };
        let (args, _) = build_gamescope_args(&cfg, None, Some("wayland"), true);
        assert_eq!(args.iter().filter(|a| *a == "-F").count(), 1);
        assert!(args.windows(2).any(|w| w == ["-F", "nis"]));
        assert!(!args.iter().any(|a| a == "-f"));
        assert_eq!(args.iter().filter(|a| *a == "-b").count(), 1);
        assert_eq!(args.iter().filter(|a| *a == "--backend").count(), 1);
        assert!(args.windows(2).any(|w| w == ["--backend", "sdl"]));
    }

    #[test]
    fn scaling_preset_without_output_degrades_gracefully_with_warning_when_detection_fails() {
        let mode = parse_args_with_env(
            [
                "dolphin-gamescope",
                "--preset",
                "fsr-quality",
                "--",
                "proton",
                "run",
                "Game.exe",
            ],
            |_| None,
        )
        .expect("parse should succeed");

        let CommandMode::Launch(cfg) = mode else {
            panic!("expected Launch mode");
        };
        let (args, warnings) = build_gamescope_args(&cfg, None, None, true);
        assert!(!warnings.is_empty(), "expected warning suggesting --output WxH");
        assert!(warnings.iter().any(|w| w.contains("--output")));
        assert!(
            !args
                .iter()
                .any(|a| matches!(a.as_str(), "-W" | "-H" | "-w" | "-h"))
        );
        assert!(args.windows(2).any(|w| w == ["-F", "fsr"]));
        assert!(args.iter().any(|a| a == "-f"));
    }

    #[test]
    fn mangoapp_missing_emits_warning_and_omits_flag() {
        let mode =
            parse_args_with_env(["dolphin-gamescope", "--mangoapp", "--", "game.exe"], |_| None)
                .unwrap();
        let CommandMode::Launch(cfg) = mode else {
            panic!("expected Launch mode");
        };
        let (args, warnings) = build_gamescope_args(&cfg, None, None, false);
        assert!(!args.iter().any(|a| a == "--mangoapp"));
        assert!(warnings.iter().any(|w| w.contains("mangoapp")));
    }

    #[test]
    fn env_defaults_and_expose_wayland_raw_flag_are_respected() {
        let mut env = BTreeMap::new();
        env.insert("DOLPHIN_GAMESCOPE_PRESET", "nis-balanced");
        env.insert("DOLPHIN_GAMESCOPE_HDR", "1");

        let mode = parse_args_with_env(
            ["dolphin-gamescope", "--expose-wayland", "--", "game.exe"],
            |k| env.get(k).map(|v| (*v).to_string()),
        )
        .unwrap();
        let CommandMode::Launch(cfg) = mode else {
            panic!("expected Launch mode");
        };
        assert_eq!(cfg.preset, Some(PresetKind::NisBalanced));
        assert!(cfg.hdr);
        assert!(cfg.expose_wayland);
    }

    #[test]
    fn subcommands_doctor_version_and_presets_parse_cleanly() {
        assert_eq!(
            parse_args_with_env(["dolphin-gamescope", "doctor"], |_| None).unwrap(),
            CommandMode::Doctor { json: false }
        );
        assert_eq!(
            parse_args_with_env(["dolphin-gamescope", "doctor", "--json"], |_| None).unwrap(),
            CommandMode::Doctor { json: true }
        );
        assert_eq!(
            parse_args_with_env(["dolphin-gamescope", "version"], |_| None).unwrap(),
            CommandMode::Version
        );
        assert_eq!(
            parse_args_with_env(["dolphin-gamescope", "presets"], |_| None).unwrap(),
            CommandMode::Presets
        );
        assert_eq!(
            parse_args_with_env(["dolphin-gamescope"], |_| None).unwrap(),
            CommandMode::Help
        );
    }
}
