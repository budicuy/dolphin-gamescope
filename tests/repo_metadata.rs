use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn parse_versions_env() -> BTreeMap<String, String> {
    let path = repo_root().join("versions.env");
    let content = fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
    let mut vars = BTreeMap::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim();
        if let Some((key, value)) = line.split_once('=') {
            let clean_val = value.trim().trim_matches('"').trim_matches('\'').to_string();
            vars.insert(key.trim().to_string(), clean_val);
        }
    }
    vars
}

#[test]
fn versions_env_defines_required_upstream_pins() {
    let vars = parse_versions_env();

    let expected_bundle_version = format!("dolphin-gamescope-{}", env!("CARGO_PKG_VERSION"));
    let expected_release_tag = format!("v{}", env!("CARGO_PKG_VERSION"));

    assert_eq!(
        vars.get("DOLPHIN_GAMESCOPE_VERSION").map(String::as_str),
        Some(expected_bundle_version.as_str())
    );
    assert_eq!(
        vars.get("DOLPHIN_GAMESCOPE_RELEASE_TAG").map(String::as_str),
        Some(expected_release_tag.as_str())
    );
    assert!(
        vars.get("DOLPHIN_GAMESCOPE_RELEASE_DATE")
            .is_some_and(|d| d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit())),
        "DOLPHIN_GAMESCOPE_RELEASE_DATE must be YYYYMMDD"
    );

    let required_keys = [
        "GAMESCOPE_REPO",
        "GAMESCOPE_REF",
        "WAYLAND_REPO",
        "WAYLAND_REF",
        "WAYLAND_PROTOCOLS_REPO",
        "WAYLAND_PROTOCOLS_REF",
        "VULKAN_HEADERS_REPO",
        "VULKAN_HEADERS_REF",
        "LIBDRM_REPO",
        "LIBDRM_REF",
        "LIBXKBCOMMON_REPO",
        "LIBXKBCOMMON_REF",
        "PIXMAN_REPO",
        "PIXMAN_REF",
        "SEATD_REPO",
        "SEATD_REF",
        "XCB_PROTO_REPO",
        "XCB_PROTO_REF",
        "LIBXCB_REPO",
        "LIBXCB_REF",
    ];

    for key in required_keys {
        let value = vars
            .get(key)
            .unwrap_or_else(|| panic!("missing key {key} in versions.env"));
        assert!(
            !value.trim().is_empty(),
            "key {key} in versions.env must be non-empty"
        );
    }
}

#[test]
fn license_and_third_party_notices_are_complete() {
    let root = repo_root();

    let license = fs::read_to_string(root.join("LICENSE"))
        .expect("LICENSE must exist in repository root");
    assert!(
        license.contains("MIT License"),
        "LICENSE must contain 'MIT License'"
    );
    assert!(
        license.contains("Scope Note"),
        "LICENSE must contain 'Scope Note'"
    );

    let notices = fs::read_to_string(root.join("THIRD_PARTY_NOTICES.md"))
        .expect("THIRD_PARTY_NOTICES.md must exist in repository root");
    let required_notice_terms = [
        "ValveSoftware/gamescope",
        "BSD-2-Clause",
        "BSD-3-Clause",
        "wlroots",
        "vkroots",
        "SDL2",
        "LuaJIT",
        "lcms2",
        "wayland",
        "libdisplay-info",
        "libdrm",
        "xkbcommon",
        "pixman",
        "seatd",
        "libxcb",
        "Vulkan-Headers",
        "Rust Runtime",
        "Dynamically Linked Host Libraries",
    ];
    for term in required_notice_terms {
        assert!(
            notices.contains(term),
            "THIRD_PARTY_NOTICES.md must document '{term}'"
        );
    }

    let required_license_files = [
        "BSD-2-CLAUSE-GAMESCOPE.txt",
        "BSD-3-CLAUSE-RESHADE.txt",
        "MIT.txt",
        "ZLIB-SDL2.txt",
        "APACHE-2.0-VULKAN.txt",
    ];
    for file_name in required_license_files {
        let path = root.join("licenses").join(file_name);
        let content = fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("missing license file {}: {err}", path.display()));
        assert!(
            !content.trim().is_empty(),
            "license file {} must not be empty",
            path.display()
        );
    }
}
