//! Signal-safe process execution and bundle path resolution for Gamescope.

use crate::env::EnvironmentPlan;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicI32, Ordering};

static ACTIVE_CHILD_PGID: AtomicI32 = AtomicI32::new(0);
static RECEIVED_SIGNAL: AtomicI32 = AtomicI32::new(0);

extern "C" fn handle_termination_signal(sig: libc::c_int) {
    RECEIVED_SIGNAL.store(sig, Ordering::SeqCst);
    let pgid = ACTIVE_CHILD_PGID.load(Ordering::SeqCst);
    if pgid > 0 {
        unsafe {
            libc::killpg(pgid, sig);
        }
    }
}

struct SignalGuard {
    prev_sigint: libc::sigaction,
    prev_sigterm: libc::sigaction,
}

impl SignalGuard {
    fn install() -> Self {
        RECEIVED_SIGNAL.store(0, Ordering::SeqCst);
        unsafe {
            let mut prev_sigint: libc::sigaction = std::mem::zeroed();
            let mut prev_sigterm: libc::sigaction = std::mem::zeroed();
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = handle_termination_signal as *const () as usize;
            sa.sa_flags = 0;
            libc::sigemptyset(&mut sa.sa_mask);
            libc::sigaction(libc::SIGINT, &sa, &mut prev_sigint);
            libc::sigaction(libc::SIGTERM, &sa, &mut prev_sigterm);
            Self {
                prev_sigint,
                prev_sigterm,
            }
        }
    }
}

impl Drop for SignalGuard {
    fn drop(&mut self) {
        ACTIVE_CHILD_PGID.store(0, Ordering::SeqCst);
        unsafe {
            libc::sigaction(libc::SIGINT, &self.prev_sigint, std::ptr::null_mut());
            libc::sigaction(libc::SIGTERM, &self.prev_sigterm, std::ptr::null_mut());
        }
    }
}

/// Resolves the bundle root directory from the current executable path.
pub fn resolve_bundle_root(current_exe: &Path) -> PathBuf {
    current_exe
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

/// Searches `path_env` (`:`-separated) for an executable named `name`.
pub fn find_executable_in_path(name: &str, path_env: Option<&str>) -> Option<PathBuf> {
    let raw = path_env?;
    for dir in raw.split(':').filter(|d| !d.is_empty()) {
        let candidate = Path::new(dir).join(name);
        if let Ok(meta) = std::fs::metadata(&candidate)
            && meta.is_file()
            && (meta.permissions().mode() & 0o111) != 0
        {
            return Some(candidate);
        }
    }
    None
}

/// Spawns `<bundle_root>/files/bin/gamescope` in its own process group, forwards
/// `SIGINT`/`SIGTERM` cleanly to `-pgid`, and returns the exact exit code (or `128 + sig`).
pub fn exec_gamescope(
    bundle_root: &Path,
    gamescope_args: &[String],
    command: &[String],
    env_plan: &EnvironmentPlan,
) -> Result<i32, String> {
    let gs_bin = bundle_root.join("files/bin/gamescope");
    if !gs_bin.is_file() {
        return Err(format!(
            "bundled gamescope executable not found at {}",
            gs_bin.display()
        ));
    }

    let mut cmd = Command::new(&gs_bin);
    cmd.args(gamescope_args);
    if !command.is_empty() {
        cmd.arg("--").args(command);
    }
    for key in &env_plan.unset_vars {
        cmd.env_remove(key);
    }
    for (key, val) in &env_plan.set_vars {
        cmd.env(key, val);
    }

    unsafe {
        cmd.pre_exec(|| {
            if libc::setpgid(0, 0) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }

    let _sig_guard = SignalGuard::install();
    let mut child = cmd
        .spawn()
        .map_err(|err| format!("failed to launch {}: {err}", gs_bin.display()))?;

    let pgid = child.id() as libc::pid_t;
    ACTIVE_CHILD_PGID.store(pgid, Ordering::SeqCst);
    let early_sig = RECEIVED_SIGNAL.load(Ordering::SeqCst);
    if early_sig != 0 {
        unsafe {
            libc::killpg(pgid, early_sig);
        }
    }

    let status = loop {
        match child.wait() {
            Ok(st) => break st,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => {
                unsafe {
                    libc::killpg(pgid, libc::SIGTERM);
                }
                return Err(format!("failed waiting for {}: {err}", gs_bin.display()));
            }
        }
    };

    let sig = RECEIVED_SIGNAL.load(Ordering::SeqCst);
    if sig != 0 {
        unsafe {
            libc::killpg(pgid, sig);
        }
        return Ok(128 + sig);
    }

    Ok(status
        .code()
        .or_else(|| status.signal().map(|s| 128 + s))
        .unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn create_mock_gamescope_bundle(exit_code: i32, out_file: &Path) -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        let bin_dir = temp.path().join("files/bin");
        fs::create_dir_all(&bin_dir).unwrap();

        let script_path = bin_dir.join("gamescope");
        let script = format!(
            "#!/bin/sh\nprintf 'VK=%s\\nARGS=%s\\n' \"$VK_ADD_LAYER_PATH\" \"$*\" > \"{}\"\nexit {}\n",
            out_file.display(),
            exit_code
        );
        fs::write(&script_path, script).unwrap();
        let mut perms = fs::metadata(&script_path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&script_path, perms).unwrap();

        temp
    }

    #[test]
    fn exec_gamescope_forwards_exit_code_and_applies_env_plan() {
        let out_temp = tempfile::tempdir().unwrap();
        let out_zero = out_temp.path().join("out_zero.txt");
        let bundle_zero = create_mock_gamescope_bundle(0, &out_zero);

        let env_plan = EnvironmentPlan {
            set_vars: vec![(
                "VK_ADD_LAYER_PATH".to_string(),
                "/bundle/files/share/vulkan/implicit_layer.d".to_string(),
            )],
            unset_vars: Vec::new(),
            chosen_backend: Some("wayland".to_string()),
            notes: Vec::new(),
        };
        let gs_args = vec!["-W".to_string(), "1920".to_string(), "-H".to_string(), "1080".to_string()];
        let cmd = vec!["game.exe".to_string(), "--windowed".to_string()];

        let code_zero = exec_gamescope(bundle_zero.path(), &gs_args, &cmd, &env_plan)
            .expect("exec_gamescope should succeed");
        assert_eq!(code_zero, 0);

        let recorded = fs::read_to_string(&out_zero).unwrap();
        assert!(recorded.contains("VK=/bundle/files/share/vulkan/implicit_layer.d"));
        assert!(recorded.contains("ARGS=-W 1920 -H 1080 -- game.exe --windowed"));

        let out_42 = out_temp.path().join("out_42.txt");
        let bundle_42 = create_mock_gamescope_bundle(42, &out_42);
        let code_42 = exec_gamescope(bundle_42.path(), &gs_args, &cmd, &env_plan)
            .expect("exec_gamescope should propagate non-zero exit code");
        assert_eq!(code_42, 42);
    }

    #[test]
    fn resolve_bundle_root_returns_parent_directory_of_exe() {
        let root = resolve_bundle_root(Path::new("/opt/dolphin-gamescope/dolphin-gamescope"));
        assert_eq!(root, PathBuf::from("/opt/dolphin-gamescope"));
    }

    #[test]
    fn find_executable_in_path_finds_executable_file_only() {
        let temp = tempfile::tempdir().unwrap();
        let non_exec = temp.path().join("not_exec");
        fs::write(&non_exec, "#!/bin/sh\n").unwrap();

        let exec = temp.path().join("mangoapp");
        fs::write(&exec, "#!/bin/sh\n").unwrap();
        let mut perms = fs::metadata(&exec).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&exec, perms).unwrap();

        let path_str = temp.path().display().to_string();
        assert_eq!(find_executable_in_path("not_exec", Some(&path_str)), None);
        assert_eq!(
            find_executable_in_path("mangoapp", Some(&path_str)),
            Some(exec)
        );
    }
}
