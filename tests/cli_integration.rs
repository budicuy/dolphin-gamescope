use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::Mutex;

static IO_SPAWN_MUTEX: Mutex<()> = Mutex::new(());

fn run_cmd(cmd: &mut Command) -> Output {
    let _guard = IO_SPAWN_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    cmd.output().unwrap()
}

fn write_mock_executable(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, body).unwrap();
    let mut perms = fs::metadata(path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).unwrap();
}

fn create_valid_mock_bundle(capture_file: &Path) -> tempfile::TempDir {
    let _guard = IO_SPAWN_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();

    let real_bin = Path::new(env!("CARGO_BIN_EXE_dolphin-gamescope"));
    fs::copy(real_bin, root.join("dolphin-gamescope")).unwrap();

    fs::write(
        root.join("dolphin-gamescope.json"),
        format!(
            r#"{{"schema_version":1,"name":"Dolphin Gamescope","version":"dolphin-gamescope-{}","components":{{"gamescope":"3.17.0"}}}}"#,
            env!("CARGO_PKG_VERSION")
        ),
    )
    .unwrap();
    fs::write(
        root.join("version"),
        format!("dolphin-gamescope-{}\n", env!("CARGO_PKG_VERSION")),
    )
    .unwrap();

    write_mock_executable(
        &root.join("files/bin/gamescope"),
        &format!(
            "#!/bin/sh\nprintf 'VK=%s\\nVK_IMP=%s\\nPW=%s\\nARGS=%s\\n' \"$VK_ADD_LAYER_PATH\" \"$VK_ADD_IMPLICIT_LAYER_PATH\" \"$PROTON_ENABLE_WAYLAND\" \"$*\" > \"{}\"\n",
            capture_file.display()
        ),
    );
    write_mock_executable(&root.join("files/bin/gamescopereaper"), "#!/bin/sh\nexit 0\n");
    fs::create_dir_all(root.join("files/lib")).unwrap();
    fs::write(
        root.join("files/lib/libVkLayer_FROG_gamescope_wsi_x86_64.so"),
        b"mock",
    )
    .unwrap();
    fs::create_dir_all(root.join("files/share/vulkan/implicit_layer.d")).unwrap();
    fs::write(
        root.join("files/share/vulkan/implicit_layer.d/VkLayer_FROG_gamescope_wsi.x86_64.json"),
        r#"{"layer":{"library_path":"../../../lib/libVkLayer_FROG_gamescope_wsi_x86_64.so"}}"#,
    )
    .unwrap();

    temp
}

#[test]
fn cli_version_and_presets_exit_zero_with_expected_output() {
    let bin = env!("CARGO_BIN_EXE_dolphin-gamescope");

    let ver = run_cmd(Command::new(bin).arg("version"));
    assert!(ver.status.success(), "version should exit 0");
    let ver_stdout = String::from_utf8_lossy(&ver.stdout);
    assert!(
        ver_stdout.contains(env!("CARGO_PKG_VERSION")),
        "stdout: {ver_stdout}"
    );

    let presets = run_cmd(Command::new(bin).arg("presets"));
    assert!(presets.status.success(), "presets should exit 0");
    let presets_stdout = String::from_utf8_lossy(&presets.stdout);
    for expected in [
        "native",
        "fsr-quality",
        "fsr-balanced",
        "fsr-performance",
        "nis-quality",
        "nis-balanced",
    ] {
        assert!(presets_stdout.contains(expected), "missing {expected}");
    }
}

#[test]
fn cli_doctor_json_outputs_valid_json_with_expected_check_ids() {
    let out_temp = tempfile::tempdir().unwrap();
    let capture = out_temp.path().join("capture.txt");
    let bundle = create_valid_mock_bundle(&capture);

    let out = run_cmd(Command::new(bundle.path().join("dolphin-gamescope")).args(["doctor", "--json"]));

    let stdout = String::from_utf8_lossy(&out.stdout);
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout).expect("doctor --json must emit valid JSON");
    let checks = parsed["checks"].as_array().expect("checks array");
    let ids: Vec<&str> = checks.iter().filter_map(|c| c["id"].as_str()).collect();
    for expected_id in [
        "cpu:x86-64-v3",
        "host:glibc",
        "host:xwayland",
        "host:vulkan",
        "host:session",
        "bundle:integrity",
    ] {
        assert!(ids.contains(&expected_id), "missing {expected_id} in {ids:?}");
    }
}

#[test]
fn cli_end_to_end_preset_and_passthrough_against_mock_gamescope() {
    let out_temp = tempfile::tempdir().unwrap();
    let capture = out_temp.path().join("capture.txt");
    let bundle = create_valid_mock_bundle(&capture);
    let exe = bundle.path().join("dolphin-gamescope");

    // 1. Preset launch with explicit --output
    let st_preset = run_cmd(Command::new(&exe).args([
        "--preset",
        "fsr-balanced",
        "--output",
        "1920x1080",
        "--",
        "proton",
        "run",
        "Game.exe",
    ]));
    assert!(st_preset.status.success());
    let rec1 = fs::read_to_string(&capture).unwrap();
    assert!(
        rec1.lines()
            .any(|l| l.starts_with("VK=") && l.contains("implicit_layer.d")),
        "rec1 missing VK_ADD_LAYER_PATH: {rec1}"
    );
    assert!(
        rec1.lines()
            .any(|l| l.starts_with("VK_IMP=") && l.contains("implicit_layer.d")),
        "rec1 missing VK_ADD_IMPLICIT_LAYER_PATH: {rec1}"
    );
    assert!(rec1.contains("-W 1920 -H 1080 -w 1280 -h 720 -F fsr -f"), "rec1: {rec1}");
    assert!(rec1.contains("-- proton run Game.exe"), "rec1: {rec1}");

    // 2. Raw passthrough without --preset must NOT force -f
    let st_raw = run_cmd(Command::new(&exe).args(["-w", "1280", "-h", "720", "--", "wine", "game.exe"]));
    assert!(st_raw.status.success());
    let rec2 = fs::read_to_string(&capture).unwrap();
    assert!(rec2.contains("-w 1280 -h 720"), "rec2: {rec2}");
    assert!(!rec2.contains(" -f "), "raw passthrough must not force -f: {rec2}");

    // 3. Scaling preset without --output degrades gracefully when DRM env/monitors absent/ambiguous
    let st_degrade = run_cmd(
        Command::new(&exe)
            .env_remove("DOLPHIN_GAMESCOPE_OUTPUT")
            .args(["--preset", "fsr-quality", "--", "game.exe"]),
    );
    assert!(
        st_degrade.status.success(),
        "degraded preset launch must still succeed"
    );

    // 4. PROTON_ENABLE_WAYLAND=1 is cleared by default and preserved only with --expose-wayland
    let st_clear_pw = run_cmd(
        Command::new(&exe)
            .env("PROTON_ENABLE_WAYLAND", "1")
            .args(["--", "game.exe"]),
    );
    assert!(st_clear_pw.status.success());
    let rec_clear = fs::read_to_string(&capture).unwrap();
    assert!(rec_clear.contains("PW=\n"), "expected PROTON_ENABLE_WAYLAND cleared: {rec_clear}");
    assert!(String::from_utf8_lossy(&st_clear_pw.stderr).contains("PROTON_ENABLE_WAYLAND"));

    let st_keep_pw = run_cmd(
        Command::new(&exe)
            .env("PROTON_ENABLE_WAYLAND", "1")
            .args(["--expose-wayland", "--", "game.exe"]),
    );
    assert!(st_keep_pw.status.success());
    let rec_keep = fs::read_to_string(&capture).unwrap();
    assert!(rec_keep.contains("PW=1\n"), "expected PROTON_ENABLE_WAYLAND preserved: {rec_keep}");
}
