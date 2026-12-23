//! Built-in engine on macOS (experimental): Docker Engine in a small Linux
//! virtual machine run by Lima (free and open source), so no Docker app has
//! to be installed.
//!
//! Lima is downloaded from its GitHub releases and checked against the
//! published SHA-256 sums. Everything lives in Portside's own folders: the
//! tools in Portside's tools folder and the virtual machine in
//! `~/.portside-lima` (a short path: macOS limits socket path lengths).
//! A Lima or Docker setup of your own is never touched: Portside only
//! points its own commands at its own Docker socket.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager};

use crate::error::{AppError, AppResult};
use crate::{installer, process};

/// The virtual machine Portside owns. Never any other.
pub const VM: &str = "portside";
const RELEASES: &str = "https://api.github.com/repos/lima-vm/lima/releases/latest";

static ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn active() -> bool {
    cfg!(target_os = "macos") && ACTIVE.load(Ordering::Relaxed)
}

pub fn set_active(on: bool) {
    ACTIVE.store(on, Ordering::Relaxed);
}

/// LIMA_HOME for Portside's virtual machine.
pub fn home() -> PathBuf {
    let h = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    h.join(".portside-lima")
}

/// The Docker socket Lima forwards from the virtual machine.
pub fn socket() -> PathBuf {
    home().join(VM).join("sock").join("docker.sock")
}

/// `DOCKER_HOST` for Portside's child processes while the engine is on.
pub fn docker_host() -> String {
    format!("unix://{}", socket().display())
}

fn limactl(app: &AppHandle) -> AppResult<PathBuf> {
    Ok(installer::tools_dir(app)?
        .join("lima")
        .join("bin")
        .join("limactl"))
}

/// The release file for this Mac, e.g. lima-1.2.1-Darwin-x86_64.tar.gz.
pub fn asset_name(tag: &str, arch: &str) -> Option<String> {
    let arch = match arch {
        "x86_64" => "x86_64",
        "aarch64" => "arm64",
        _ => return None,
    };
    let version = tag.strip_prefix('v')?;
    installer::valid_tag(tag).then(|| format!("lima-{version}-Darwin-{arch}.tar.gz"))
}

async fn run(app: &AppHandle, args: &[&str]) -> AppResult<process::Captured> {
    let bin = limactl(app)?;
    let out = process::capture_env(
        &bin,
        args,
        &[
            ("LIMA_HOME", &home().to_string_lossy()),
            ("LIMA_INSTANCE", VM),
        ],
    )
    .await?;
    if !out.success {
        log::warn!("limactl {}: {}", args.join(" "), out.stderr.trim());
    }
    Ok(out)
}

fn progress(app: &AppHandle, stage: &'static str) {
    log::info!("built-in engine (macOS): {stage}");
    let _ = app.emit(
        crate::wsl::EVENT_PROGRESS,
        serde_json::json!({ "stage": stage }),
    );
}

/// The virtual machine's state: "Running", "Stopped", or None when there
/// isn't one.
pub async fn vm_status(app: &AppHandle) -> Option<String> {
    let out = run(app, &["list", "--format", "{{.Name}} {{.Status}}"])
        .await
        .ok()?;
    out.stdout.lines().find_map(|l| {
        l.strip_prefix(&format!("{VM} "))
            .map(|s| s.trim().to_string())
    })
}

/// Docker's version inside the virtual machine, once it answers.
pub async fn docker_version(app: &AppHandle) -> Option<String> {
    let out = run(
        app,
        &[
            "shell",
            VM,
            "docker",
            "info",
            "--format",
            "{{.ServerVersion}}",
        ],
    )
    .await
    .ok()?;
    out.success
        .then(|| out.stdout.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Download Lima, create the virtual machine with Docker inside, start it
/// and remember that the engine is on.
pub async fn install(app: &AppHandle) -> AppResult<String> {
    if !cfg!(target_os = "macos") {
        return Err(AppError::Fix("This built-in engine is for macOS.".into()));
    }
    let http = installer::client()?;
    progress(app, "Finding the latest Lima");
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    let tag = http
        .get(RELEASES)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| {
            AppError::Fix(
                "Portside couldn't reach GitHub to download Lima. Check your internet connection."
                    .into(),
            )
        })?
        .json::<Release>()
        .await
        .map_err(|_| {
            AppError::Fix("GitHub's answer about Lima couldn't be read. Try again later.".into())
        })?
        .tag_name;
    let asset = asset_name(&tag, std::env::consts::ARCH)
        .ok_or_else(|| AppError::Fix("Lima isn't available for this Mac.".into()))?;
    let base = format!("https://github.com/lima-vm/lima/releases/download/{tag}");
    let sums = installer::get_text(&http, &format!("{base}/SHA256SUMS")).await?;
    let sha = installer::checksum_for(&sums, &asset).ok_or_else(|| {
        AppError::Fix("Lima's checksum list doesn't include this Mac's download.".into())
    })?;
    progress(app, "Downloading Lima");
    let data = installer::get_verified(&http, &format!("{base}/{asset}"), &sha).await?;
    let dest = installer::tools_dir(app)?.join("lima");
    let tmp = std::env::temp_dir().join(format!("portside-{asset}"));
    std::fs::write(&tmp, &data)?;
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::create_dir_all(&dest)?;
    let (from, to) = (tmp.clone(), dest.clone());
    tauri::async_runtime::spawn_blocking(move || crate::backup::extract(&from, &to, false))
        .await
        .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))??;
    let _ = std::fs::remove_file(&tmp);
    make_executable(&dest.join("bin"));
    std::fs::create_dir_all(home())?;
    log::info!("Lima {tag} installed in {}", dest.display());

    if vm_status(app).await.is_none() {
        progress(
            app,
            "Creating the virtual machine (downloads Linux; this can take several minutes)",
        );
        let out = run(
            app,
            &[
                "--tty=false",
                "create",
                &format!("--name={VM}"),
                "--vm-type=vz",
                "--mount-type=virtiofs",
                "--mount-writable",
                "--cpus=2",
                "--memory=4",
                "--disk=60",
                "template://docker",
            ],
        )
        .await?;
        if !out.success {
            return Err(AppError::Fix(format!(
                "The virtual machine couldn't be created: {}",
                first_line(&out.stderr)
            )));
        }
    }
    progress(app, "Starting Docker in the virtual machine");
    let out = run(app, &["--tty=false", "start", VM]).await?;
    if !out.success && docker_version(app).await.is_none() {
        return Err(AppError::Fix(format!(
            "The virtual machine didn't start: {}",
            first_line(&out.stderr)
        )));
    }
    remember(app, true)?;
    set_active(true);
    progress(app, "Ready");
    Ok("Portside's built-in engine is ready. Restart Portside once so DDEV uses it.".into())
}

/// Start the virtual machine if it's stopped (in the background at launch).
pub async fn ensure_running(app: AppHandle) {
    if matches!(vm_status(&app).await.as_deref(), Some("Stopped")) {
        let _ = run(&app, &["--tty=false", "start", VM]).await;
    }
}

/// Stop the engine; with `remove`, delete the virtual machine and Lima too
/// (including any sites and databases kept inside the virtual machine;
/// sites in your own folders stay).
pub async fn turn_off(app: &AppHandle, remove: bool) -> AppResult<String> {
    let _ = run(app, &["stop", "--force", VM]).await;
    if remove {
        let _ = run(app, &["delete", "--force", VM]).await;
        let _ = std::fs::remove_dir_all(home());
        if let Ok(dir) = installer::tools_dir(app) {
            let _ = std::fs::remove_dir_all(dir.join("lima"));
        }
    }
    remember(app, false)?;
    set_active(false);
    Ok(if remove {
        "The built-in engine was removed.".into()
    } else {
        "The built-in engine is off. Turn it on again from Health.".into()
    })
}

fn remember(app: &AppHandle, on: bool) -> AppResult<()> {
    let state = app.state::<crate::settings::SettingsState>();
    let updated = {
        let mut s = state
            .0
            .lock()
            .map_err(|_| AppError::Fix("Settings are busy.".into()))?;
        s.builtin_engine = on;
        s.clone()
    };
    crate::settings::save(app, &updated)
}

fn make_executable(dir: &Path) {
    #[cfg(unix)]
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(e.path(), std::fs::Permissions::from_mode(0o755));
    }
    #[cfg(not(unix))]
    let _ = dir;
}

fn first_line(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("no details")
        .chars()
        .take(300)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lima_assets_and_paths() {
        assert_eq!(
            asset_name("v1.2.1", "x86_64").as_deref(),
            Some("lima-1.2.1-Darwin-x86_64.tar.gz")
        );
        assert_eq!(
            asset_name("v2.0.0", "aarch64").as_deref(),
            Some("lima-2.0.0-Darwin-arm64.tar.gz")
        );
        assert!(asset_name("v1.2.1", "riscv64").is_none());
        assert!(asset_name("latest", "x86_64").is_none());
        assert!(docker_host().starts_with("unix://"));
        // Path comparison, so it holds on every OS's separators.
        assert!(socket().ends_with(".portside-lima/portside/sock/docker.sock"));
    }
}
