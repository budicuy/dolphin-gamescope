use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn write_executable(path: &Path, content: &[u8]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent dirs");
    }
    fs::write(path, content).expect("write file");
    let mut perms = fs::metadata(path).expect("metadata").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).expect("chmod 755");
}

#[test]
fn all_shell_scripts_pass_bash_syntax_check() {
    let expected_scripts = [
        "scripts/common.sh",
        "scripts/build-wayland.sh",
        "scripts/build-gamescope.sh",
        "scripts/build.sh",
        "scripts/package-bundle.sh",
        "scripts/generate-release-manifest.sh",
        "scripts/install-local.sh",
    ];

    let root = repo_root();
    for rel in expected_scripts {
        let path = root.join(rel);
        assert!(path.is_file(), "expected script missing: {}", path.display());

        let mode = fs::metadata(&path)
            .expect("script metadata")
            .permissions()
            .mode();
        assert_ne!(mode & 0o111, 0, "script is not executable: {}", path.display());

        let output = Command::new("bash")
            .arg("-n")
            .arg(&path)
            .output()
            .expect("run bash -n");
        assert!(
            output.status.success(),
            "bash -n failed for {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn package_bundle_creates_portable_layout_strips_handheld_lua_and_writes_relative_wsi_json() {
    let root = repo_root();
    let temp = TempDir::new().expect("tempdir");
    let stage_dir = temp.path().join("stage");
    let out_dir = temp.path().join("dist");
    let wrapper_bin = temp.path().join("dolphin-gamescope");

    write_executable(&wrapper_bin, b"#!/usr/bin/env bash\nexit 0\n");

    let gs_usr = stage_dir.join("gamescope/usr");
    write_executable(&gs_usr.join("bin/gamescope"), b"#!/usr/bin/env bash\nexit 0\n");
    write_executable(
        &gs_usr.join("bin/gamescopereaper"),
        b"#!/usr/bin/env bash\nexit 0\n",
    );
    write_executable(
        &gs_usr.join("lib/libVkLayer_FROG_gamescope_wsi_x86_64.so"),
        b"\x7fELFmock-wsi",
    );

    let scripts_base = gs_usr.join("share/gamescope/scripts/00-gamescope");
    fs::create_dir_all(scripts_base.join("common")).expect("create common lua dir");
    fs::write(scripts_base.join("common/util.lua"), b"-- common util\n")
        .expect("write common lua");
    fs::create_dir_all(scripts_base.join("displays")).expect("create displays lua dir");
    fs::write(
        scripts_base.join("displays/valve.steamdeck.lcd.lua"),
        b"-- handheld profile\n",
    )
    .expect("write handheld lua");

    let output = Command::new("bash")
        .arg(root.join("scripts/package-bundle.sh"))
        .arg("--stage-dir")
        .arg(&stage_dir)
        .arg("--out-dir")
        .arg(&out_dir)
        .arg("--wrapper-bin")
        .arg(&wrapper_bin)
        .arg("--skip-elf-audit")
        .current_dir(&root)
        .output()
        .expect("run package-bundle.sh");

    assert!(
        output.status.success(),
        "package-bundle.sh failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let pkg_ver = env!("CARGO_PKG_VERSION");
    let bundle_name = format!("dolphin-gamescope-{pkg_ver}");
    let release_tag = format!("v{pkg_ver}");
    let bundle_dir = out_dir.join(&bundle_name);
    assert!(bundle_dir.join("dolphin-gamescope").is_file());
    assert!(bundle_dir.join("version").is_file());
    assert!(bundle_dir.join("LICENSE").is_file());
    assert!(bundle_dir.join("THIRD_PARTY_NOTICES.md").is_file());
    assert!(bundle_dir.join("licenses").is_dir());
    assert!(bundle_dir.join("files/bin/gamescope").is_file());
    assert!(bundle_dir.join("files/bin/gamescopereaper").is_file());
    assert!(
        bundle_dir
            .join("files/lib/libVkLayer_FROG_gamescope_wsi_x86_64.so")
            .is_file()
    );

    // Common scripts preserved, handheld display scripts stripped
    assert!(
        bundle_dir
            .join("files/share/gamescope/scripts/00-gamescope/common/util.lua")
            .is_file()
    );
    assert!(
        !bundle_dir
            .join("files/share/gamescope/scripts/00-gamescope/displays")
            .exists(),
        "handheld displays/*.lua directory must be stripped"
    );

    // Metadata JSON check
    let meta_raw = fs::read_to_string(bundle_dir.join("dolphin-gamescope.json"))
        .expect("read dolphin-gamescope.json");
    let meta: Value = serde_json::from_str(&meta_raw).expect("parse dolphin-gamescope.json");
    assert_eq!(meta["schema_version"], 1);
    assert_eq!(meta["version"], bundle_name);

    // Relative WSI layer JSON check matching upstream Gamescope environment gates
    let wsi_json_path =
        bundle_dir.join("files/share/vulkan/implicit_layer.d/VkLayer_FROG_gamescope_wsi.x86_64.json");
    let wsi_raw = fs::read_to_string(&wsi_json_path).expect("read WSI layer JSON");
    let wsi: Value = serde_json::from_str(&wsi_raw).expect("parse WSI layer JSON");
    assert_eq!(
        wsi["layer"]["library_path"],
        "../../../lib/libVkLayer_FROG_gamescope_wsi_x86_64.so"
    );
    assert_eq!(
        wsi["layer"]["enable_environment"]["ENABLE_GAMESCOPE_WSI"],
        "1"
    );
    assert_eq!(
        wsi["layer"]["disable_environment"]["DISABLE_GAMESCOPE_WSI"],
        "1"
    );

    // Tarball created
    let tarball = out_dir.join(format!(
        "Dolphin-Gamescope-x86_64_v3-{release_tag}-20261201.tar.zst"
    ));
    assert!(tarball.is_file(), "expected tarball at {}", tarball.display());
}

#[test]
fn generate_release_manifest_writes_dolphin_proton_compatible_latest_json() {
    let root = repo_root();
    let temp = TempDir::new().expect("tempdir");
    let out_dir = temp.path().join("release");
    fs::create_dir_all(&out_dir).expect("create out_dir");

    let release_tag = format!("v{}", env!("CARGO_PKG_VERSION"));
    let tarball_name = format!("Dolphin-Gamescope-x86_64_v3-{release_tag}-20261201.tar.zst");
    let tarball = out_dir.join(&tarball_name);
    fs::write(&tarball, b"dummy-zstd-tarball-payload-for-manifest-test").expect("write tarball");

    let output = Command::new("bash")
        .arg(root.join("scripts/generate-release-manifest.sh"))
        .arg("--tarball")
        .arg(&tarball)
        .arg("--tag")
        .arg(&release_tag)
        .arg("--repo")
        .arg("budicuy/dolphin-gamescope")
        .arg("--out-dir")
        .arg(&out_dir)
        .arg("--release-notes")
        .arg("Test release notes")
        .current_dir(&root)
        .output()
        .expect("run generate-release-manifest.sh");

    assert!(
        output.status.success(),
        "generate-release-manifest.sh failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let sha_file = out_dir.join(format!("{tarball_name}.sha256"));
    let sha_content = fs::read_to_string(&sha_file).expect("read .sha256");
    let sha_expected = sha_content
        .split_whitespace()
        .next()
        .expect("sha256 token")
        .to_string();
    assert_eq!(sha_expected.len(), 64);

    let latest_raw = fs::read_to_string(out_dir.join("latest.json")).expect("read latest.json");
    let latest: Value = serde_json::from_str(&latest_raw).expect("parse latest.json");

    assert_eq!(latest["schema_version"], 1);
    assert_eq!(latest["min_glibc"], "2.35");
    assert_eq!(latest["tag"], release_tag);
    assert_eq!(latest["asset_name"], tarball_name);
    assert_eq!(
        latest["download_url"],
        format!("https://github.com/budicuy/dolphin-gamescope/releases/download/{release_tag}/{tarball_name}")
    );
    assert_eq!(latest["sha256"], sha_expected);
    assert!(
        latest["size_bytes"].as_u64().unwrap_or(0) > 0,
        "size_bytes must be > 0"
    );
    assert_eq!(latest["release_notes"], "Test release notes");
}

#[test]
fn wsi_version_script_exports_only_vulkan_layer_entrypoints() {
    let path = repo_root().join("packaging/wsi-layer.version");
    let content = fs::read_to_string(&path).expect("read packaging/wsi-layer.version");

    assert!(content.contains("global:"), "missing global: section");
    assert!(
        content.contains("vkNegotiateLoaderLayerInterfaceVersion;"),
        "missing vkNegotiateLoaderLayerInterfaceVersion;"
    );
    assert!(
        !content.contains("vkGetInstanceProcAddr") && !content.contains("vkGetDeviceProcAddr"),
        "lld --no-undefined-version rejects undefined static WSI symbols in global:"
    );
    assert!(content.contains("local:"), "missing local: section");
    assert!(content.contains("*;"), "missing local wildcard '*;'");
}
