//! Built-in engine on Windows: Docker Engine inside Portside's own small WSL
//! system, so no Docker app has to be installed.
//!
//! Portside imports a tiny Alpine Linux system (a few MB) as the WSL distro
//! "Portside", installs Docker Engine and DDEV inside it, and runs DDEV
//! there. Windows paths are translated both ways, so sites can live in the
//! WSL system (fastest) or in a normal Windows folder. Nothing else on the
//! computer changes, and removing the distro removes all of it.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

use crate::error::{AppError, AppResult};
use crate::{installer, process};

/// The WSL distro Portside owns. Never any other.
pub const DISTRO: &str = "Portside";
/// The account DDEV runs as inside the distro (DDEV refuses to run as root).
pub const USER: &str = "portside";
/// DDEV inside the distro. Commands for this path run through WSL.
pub const DDEV: &str = "/usr/local/bin/ddev";
/// Sandbox folder inside the distro for development builds.
pub const SANDBOX: &str = "/home/portside/.ddev-sandbox";

const ALPINE: &str = "https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/x86_64";
pub const EVENT_PROGRESS: &str = "engine://progress";

static ACTIVE: AtomicBool = AtomicBool::new(false);
static KEEPALIVE: Mutex<Option<tokio::process::Child>> = Mutex::new(None);

/// Is the built-in engine in use (Windows only)?
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

pub fn set_active(on: bool) {
    ACTIVE.store(on && cfg!(windows), Ordering::Relaxed);
}

/// Is this the DDEV inside Portside's WSL system?
/// Only on Windows with the built-in engine on: `/usr/local/bin/ddev` is
/// also where Homebrew puts DDEV on Intel Macs and where Linux installs it.
pub fn is_wsl_ddev(program: &Path) -> bool {
    active() && program == Path::new(DDEV)
}

/// Windows path to a folder inside the distro, e.g. `/home/portside`.
pub fn unc(linux: &str) -> PathBuf {
    let rest = linux.trim_start_matches('/').replace('/', "\\");
    PathBuf::from(format!(r"\\wsl.localhost\{DISTRO}\{rest}"))
}

/// A Windows path as the distro sees it: `C:\Users\x` is `/mnt/c/Users/x`,
/// `\\wsl.localhost\Portside\home\x` is `/home/x`.
pub fn to_linux(p: &Path) -> Option<String> {
    let s = p.to_string_lossy().replace('\\', "/");
    for prefix in [
        format!("//wsl.localhost/{DISTRO}"),
        format!("//wsl$/{DISTRO}"),
    ] {
        if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(&prefix) {
            let rest = &s[prefix.len()..];
            return Some(if rest.is_empty() {
                "/".into()
            } else {
                rest.into()
            });
        }
    }
    let b = s.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        let drive = (b[0] as char).to_ascii_lowercase();
        let rest = s[2..].trim_end_matches('/');
        return Some(format!("/mnt/{drive}{rest}"));
    }
    if s.starts_with('/') && !s.starts_with("//") {
        return Some(s);
    }
    None
}

/// A path DDEV printed inside the distro, as a Windows path.
pub fn to_windows(linux: &str) -> PathBuf {
    let b = linux.as_bytes();
    let drive_mount = linux.starts_with("/mnt/")
        && b.len() >= 6
        && b[5].is_ascii_alphabetic()
        && (b.len() == 6 || b[6] == b'/');
    if drive_mount {
        let drive = (b[5] as char).to_ascii_uppercase();
        let rest = linux[6..].replace('/', "\\");
        return PathBuf::from(format!(
            "{drive}:{}",
            if rest.is_empty() { "\\" } else { &rest }
        ));
    }
    unc(linux)
}

/// Does `wsl --list --quiet` (already decoded) include Portside's distro?
pub fn distro_listed(list: &str) -> bool {
    list.lines()
        .any(|l| l.trim().trim_matches('\0').eq_ignore_ascii_case(DISTRO))
}

/// The minirootfs file and its SHA-256 from Alpine's latest-releases.yaml.
pub fn parse_minirootfs(yaml: &str) -> Option<(String, String)> {
    let mut in_entry = false;
    let mut file = None;
    let mut sha = None;
    for line in yaml.lines() {
        let t = line.trim().trim_start_matches("- ").trim();
        if line.trim_start().starts_with('-') {
            if in_entry {
                if let (Some(f), Some(s)) = (file.take(), sha.take()) {
                    return Some((f, s));
                }
            }
            in_entry = false;
            file = None;
            sha = None;
        }
        if let Some(v) = t.strip_prefix("flavor:") {
            in_entry = v.trim() == "alpine-minirootfs";
        } else if let Some(v) = t.strip_prefix("file:") {
            file = Some(v.trim().to_string());
        } else if let Some(v) = t.strip_prefix("sha256:") {
            sha = Some(v.trim().to_string());
        }
    }
    match (in_entry, file, sha) {
        (true, Some(f), Some(s)) => Some((f, s)),
        _ => None,
    }
}

/// Root setup inside the new distro. Fixed text: nothing from outside is
/// put into it. `$1` is the folder (as the distro sees it) holding DDEV.
pub const PROVISION: &str = r#"set -eu
apk update
apk add --no-cache docker docker-cli-buildx docker-cli-compose bash ca-certificates
id portside >/dev/null 2>&1 || adduser -D -s /bin/sh portside
addgroup portside docker
for f in ddev ddev-hostname mkcert; do
  [ -f "$1/$f" ] && install -m 755 "$1/$f" /usr/local/bin/$f
done
cat > /usr/local/bin/portside-engine <<'EOF'
#!/bin/sh
# Runs Docker while Portside is open. Started by Portside.
mkdir -p /var/log
pgrep -x dockerd >/dev/null && exec tail -f /dev/null
exec dockerd >/var/log/dockerd.log 2>&1
EOF
chmod 755 /usr/local/bin/portside-engine
cat > /etc/wsl.conf <<'EOF'
[user]
default = portside
[interop]
appendWindowsPath = false
EOF
mkdir -p /home/portside/Sites
chown -R portside:portside /home/portside
"#;

fn wsl_exe() -> PathBuf {
    PathBuf::from(r"C:\Windows\System32\wsl.exe")
}

/// Run wsl.exe and read its (often UTF-16) output.
async fn wsl(args: &[&str]) -> AppResult<process::Captured> {
    Ok(process::capture(&wsl_exe(), args).await?)
}

/// Is Portside's distro set up?
pub async fn installed() -> bool {
    if !cfg!(windows) || !wsl_exe().exists() {
        return false;
    }
    wsl(&["--list", "--quiet"])
        .await
        .map(|o| distro_listed(&o.stdout))
        .unwrap_or(false)
}

/// Keep Docker running inside the distro while Portside is open. WSL stops
/// a distro once nothing is running in it, so Portside holds one process.
pub fn start_keepalive() {
    let Ok(mut slot) = KEEPALIVE.lock() else {
        return;
    };
    if let Some(child) = slot.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            return;
        }
    }
    let mut cmd = process::command(&wsl_exe());
    cmd.args([
        "-d",
        DISTRO,
        "-u",
        "root",
        "--exec",
        "/usr/local/bin/portside-engine",
    ])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    match cmd.spawn() {
        Ok(child) => {
            log::info!("built-in engine: Docker started in WSL distro {DISTRO}");
            *slot = Some(child);
        }
        Err(e) => log::warn!("built-in engine: couldn't start Docker: {e}"),
    }
}

/// Docker inside the distro answers.
pub async fn docker_ready() -> bool {
    wsl(&[
        "-d",
        DISTRO,
        "-u",
        USER,
        "--exec",
        "docker",
        "info",
        "--format",
        "{{.ServerVersion}}",
    ])
    .await
    .map(|o| o.success)
    .unwrap_or(false)
}

/// Docker's version inside the distro, once it answers.
pub async fn docker_version() -> Option<String> {
    let o = wsl(&[
        "-d",
        DISTRO,
        "-u",
        USER,
        "--exec",
        "docker",
        "info",
        "--format",
        "{{.ServerVersion}}",
    ])
    .await
    .ok()?;
    o.success.then(|| o.stdout.trim().to_string())
}

#[derive(Clone, Serialize)]
struct Progress {
    stage: &'static str,
}

/// Set up the built-in engine: download Alpine (verified), import it as the
/// "Portside" WSL distro, install Docker Engine and DDEV inside, start it.
pub async fn install(app: &AppHandle) -> AppResult<String> {
    if !cfg!(windows) {
        return Err(AppError::Fix("The built-in engine is for Windows.".into()));
    }
    let emit = |stage: &'static str| {
        log::info!("built-in engine: {stage}");
        let _ = app.emit(EVENT_PROGRESS, Progress { stage });
    };
    let base = app.path().app_local_data_dir()?.join("wsl");
    let disk = base.join("disk");
    let download = base.join("download");
    std::fs::create_dir_all(&disk)?;
    std::fs::create_dir_all(&download)?;

    // The Linux system and DDEV download at the same time.
    let system = async {
        if installed().await {
            return Ok(());
        }
        emit("downloading");
        let http = installer::client()?;
        let yaml = installer::get_text(&http, &format!("{ALPINE}/latest-releases.yaml")).await?;
        let (file, sha) = parse_minirootfs(&yaml).ok_or_else(|| {
            AppError::Fix("Couldn't find the Linux system to download. Try again later.".into())
        })?;
        let data = installer::get_verified(&http, &format!("{ALPINE}/{file}"), &sha).await?;
        let rootfs = download.join("alpine-minirootfs.tar.gz");
        std::fs::write(&rootfs, &data)?;

        emit("importing");
        let out = wsl(&[
            "--import",
            DISTRO,
            &disk.to_string_lossy(),
            &rootfs.to_string_lossy(),
            "--version",
            "2",
        ])
        .await?;
        let _ = std::fs::remove_file(&rootfs);
        if !out.success {
            return Err(AppError::Fix(wsl_problem(&format!(
                "{}\n{}",
                out.stdout, out.stderr
            ))));
        }
        Ok(())
    };
    let ddev = installer::install_ddev_for(app, &download, "linux");
    let (system, ddev) = tokio::join!(system, ddev);
    system?;
    ddev?;

    emit("docker");
    let tools = to_linux(&download).unwrap_or_default();
    let out = wsl(&[
        "-d",
        DISTRO,
        "-u",
        "root",
        "--exec",
        "sh",
        "-c",
        PROVISION,
        "provision",
        &tools,
    ])
    .await?;
    if !out.success {
        log::warn!("built-in engine provision failed: {}", out.stderr);
        return Err(AppError::Fix(
            "Setting up Docker inside Portside's Linux system didn't work. Check the internet connection and try again.".into(),
        ));
    }
    // wsl.conf changes apply on the next start.
    let _ = wsl(&["--terminate", DISTRO]).await;

    emit("starting");
    set_active(true);
    start_keepalive();
    for _ in 0..30 {
        if docker_ready().await {
            emit("done");
            return Ok("Docker is set up and running. Your sites can start now.".into());
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    Err(AppError::Fix(
        "Docker was set up but didn't start. Restart Portside and try again.".into(),
    ))
}

/// Plain English for wsl.exe errors.
pub fn wsl_problem(text: &str) -> String {
    let t = text.to_lowercase();
    if t.contains("0x80370102")
        || t.contains("virtual machine platform")
        || t.contains("virtualization")
    {
        "Windows can't start Linux systems yet: virtualisation is switched off. Health shows how to turn it on.".into()
    } else if t.contains("already exists") {
        "Portside's Linux system is already set up.".into()
    } else if t.contains("not installed") || t.contains("--install") {
        "WSL isn't turned on yet. Use \"Turn on WSL\" on the Health page first.".into()
    } else {
        "Windows couldn't set up Portside's Linux system. Restart the computer and try again."
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_both_ways() {
        assert_eq!(
            to_linux(Path::new(r"C:\Users\Luke\Sites")).as_deref(),
            Some("/mnt/c/Users/Luke/Sites")
        );
        assert_eq!(to_linux(Path::new(r"D:\")).as_deref(), Some("/mnt/d"));
        assert_eq!(
            to_linux(Path::new(r"\\wsl.localhost\Portside\home\portside\Sites")).as_deref(),
            Some("/home/portside/Sites")
        );
        assert_eq!(
            to_linux(Path::new(r"\\wsl$\portside\home")).as_deref(),
            Some("/home")
        );
        assert_eq!(
            to_linux(Path::new(r"\\wsl.localhost\Ubuntu\home")),
            None,
            "other distros aren't ours"
        );
        assert_eq!(
            to_windows("/mnt/c/Users/Luke/Sites"),
            PathBuf::from(r"C:\Users\Luke\Sites")
        );
        assert_eq!(to_windows("/mnt/d"), PathBuf::from(r"D:\"));
        assert_eq!(
            to_windows("/home/portside/Sites/blog"),
            PathBuf::from(r"\\wsl.localhost\Portside\home\portside\Sites\blog")
        );
        assert_eq!(
            to_windows("/mnt/data"),
            unc("/mnt/data"),
            "not a drive letter"
        );
    }

    #[test]
    fn homebrew_ddev_is_not_wsl() {
        // The built-in engine is never active in tests (or off Windows).
        assert!(!is_wsl_ddev(Path::new("/usr/local/bin/ddev")));
    }

    #[test]
    fn distro_list() {
        assert!(distro_listed("Ubuntu\r\nPortside\r\n"));
        assert!(distro_listed("portside"));
        assert!(!distro_listed("Ubuntu\nPortsideOld\n"));
        assert!(!distro_listed(""));
    }

    #[test]
    fn minirootfs_entry() {
        let yaml = "---\n-\n  title: \"Extended\"\n  flavor: alpine-extended\n  file: alpine-extended-3.23.1-x86_64.iso\n  sha256: aaa\n-\n  title: \"Mini root filesystem\"\n  flavor: alpine-minirootfs\n  file: alpine-minirootfs-3.23.1-x86_64.tar.gz\n  sha256: bbb\n-\n  flavor: alpine-virt\n  file: x.iso\n  sha256: ccc\n";
        assert_eq!(
            parse_minirootfs(yaml),
            Some((
                "alpine-minirootfs-3.23.1-x86_64.tar.gz".into(),
                "bbb".into()
            ))
        );
        let last = "-\n  flavor: alpine-minirootfs\n  file: m.tar.gz\n  sha256: ddd\n";
        assert_eq!(
            parse_minirootfs(last),
            Some(("m.tar.gz".into(), "ddd".into()))
        );
        assert_eq!(
            parse_minirootfs("- flavor: alpine-virt\n  file: x\n  sha256: y\n"),
            None
        );
    }

    #[test]
    fn provision_script_is_fixed() {
        assert!(PROVISION.contains("apk add --no-cache docker"));
        assert!(
            !PROVISION.contains("curl "),
            "downloads happen in Portside, verified"
        );
        assert!(PROVISION.contains("addgroup portside docker"));
    }

    #[test]
    fn explains_wsl_errors() {
        assert!(wsl_problem("Error: 0x80370102").contains("virtualisation"));
        assert!(
            wsl_problem("A distribution with the supplied name already exists").contains("already")
        );
    }
}
