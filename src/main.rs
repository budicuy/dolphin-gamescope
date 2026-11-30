use dolphin_gamescope::cli::{self, CommandMode};
use dolphin_gamescope::doctor::{self, CheckStatus};
use dolphin_gamescope::env;
use dolphin_gamescope::presets::{self, PresetKind};
use dolphin_gamescope::runtime;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn print_version(bundle_root: &Path) {
    let manifest_path = bundle_root.join("dolphin-gamescope.json");
    if let Ok(raw) = fs::read_to_string(&manifest_path)
        && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(ver) = parsed["version"].as_str()
    {
        if let Some(gs) = parsed["components"]["gamescope"].as_str() {
            println!("{ver} (gamescope {gs})");
        } else {
            println!("{ver}");
        }
        return;
    }

    if let Ok(raw) = fs::read_to_string(bundle_root.join("version")) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            println!("{trimmed}");
            return;
        }
    }

    println!("dolphin-gamescope-{}", env!("CARGO_PKG_VERSION"));
}

fn print_presets() {
    for preset in PresetKind::all() {
        println!("{:<18} {}", preset.as_str(), preset.description());
    }
}

fn run_doctor_cmd(bundle_root: &Path, json: bool) -> ExitCode {
    let report = doctor::run_doctor(bundle_root);
    if json {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(err) => {
                eprintln!("dolphin-gamescope: failed to serialize report: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        for check in &report.checks {
            let tag = match check.status {
                CheckStatus::Pass => "PASS",
                CheckStatus::Warn => "WARN",
                CheckStatus::Fail => "FAIL",
            };
            println!("[{tag}] {}: {}", check.id, check.detail);
            if let Some(remedy) = &check.remediation {
                println!("       fix: {remedy}");
            }
        }
    }

    if report.ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn main() -> ExitCode {
    let mode = match cli::parse_args(std::env::args()) {
        Ok(mode) => mode,
        Err(err) => {
            eprintln!("dolphin-gamescope: {err}");
            return ExitCode::from(2);
        }
    };

    let current_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("dolphin-gamescope"));
    let bundle_root = runtime::resolve_bundle_root(&current_exe);

    match mode {
        CommandMode::Help => {
            println!("{}", cli::help_text());
            ExitCode::SUCCESS
        }
        CommandMode::Version => {
            print_version(&bundle_root);
            ExitCode::SUCCESS
        }
        CommandMode::Presets => {
            print_presets();
            ExitCode::SUCCESS
        }
        CommandMode::Doctor { json } => run_doctor_cmd(&bundle_root, json),
        CommandMode::Launch(cfg) => {
            if cfg.command.is_empty() && cfg.raw_gamescope_args.is_empty() {
                eprintln!(
                    "dolphin-gamescope: no child command specified after '--' (run 'dolphin-gamescope --help' for usage)"
                );
                return ExitCode::from(2);
            }

            let host_env: BTreeMap<String, String> = std::env::vars().collect();
            let gpu_vendor = env::detect_gpu_vendor();
            let xwayland_bin = doctor::find_xwayland_bin();
            let env_plan = env::build_environment_plan(
                &bundle_root,
                &cfg,
                &host_env,
                gpu_vendor,
                xwayland_bin.as_deref(),
            );

            let detected_output = if cfg.preset.is_some() && cfg.output.is_none() {
                presets::detect_active_monitor_resolution()
            } else {
                None
            };

            let mangoapp_available = if cfg.mangoapp {
                runtime::find_executable_in_path(
                    "mangoapp",
                    host_env.get("PATH").map(String::as_str),
                )
                .is_some()
            } else {
                false
            };

            let (gs_args, warnings) = cli::build_gamescope_args(
                &cfg,
                detected_output,
                env_plan.chosen_backend.as_deref(),
                mangoapp_available,
            );

            for note in &env_plan.notes {
                eprintln!("{note}");
            }
            for warning in &warnings {
                eprintln!("{warning}");
            }

            match runtime::exec_gamescope(&bundle_root, &gs_args, &cfg.command, &env_plan) {
                Ok(code) => ExitCode::from((code & 0xff) as u8),
                Err(err) => {
                    eprintln!("dolphin-gamescope: {err}");
                    ExitCode::from(1)
                }
            }
        }
    }
}
