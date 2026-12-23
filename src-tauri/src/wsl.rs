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

/// Is Portside's distro the only one in `wsl --list --quiet`?
pub fn only_ours(list: &str) -> bool {
    let names: Vec<&str> = list
        .lines()
        .map(|l| l.trim().trim_matches('\0'))
        .filter(|l| !l.is_empty())
        .collect();
    !names.is_empty() && names.iter().all(|n| n.eq_ignore_ascii_case(DISTRO))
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
# Everything this script prints goes to a log Portside reads if it fails.
exec >/var/log/portside-provision.log 2>&1 </dev/null
set -x
apk update
apk add --no-cache docker docker-cli-buildx docker-cli-compose bash ca-certificates iptables ip6tables nftables
id portside >/dev/null 2>&1 || adduser -D -s /bin/sh portside
addgroup portside docker
for f in ddev ddev-hostname mkcert; do
  [ -f "$1/$f" ] && install -m 755 "$1/$f" /usr/local/bin/$f
done
cat > /usr/local/bin/portside-engine <<'EOF'
#!/bin/sh
# Runs Docker while Portside is open. Started by Portside.
mkdir -p /var/log
# WSL usually has no IPv6 route: without this, image downloads can fail
# with "network is unreachable" instead of using IPv4.
sysctl -w net.ipv6.conf.all.disable_ipv6=1 net.ipv6.conf.default.disable_ipv6=1 >/dev/null 2>&1 || true
# Name lookups for Docker: public resolvers first (WSL's own relay can drop
# IPv4 answers, leaving only IPv6 addresses that WSL can't reach), then the
# one WSL provides, for networks that block public DNS.
wslns=$(grep -m1 '^nameserver' /etc/resolv.conf.wsl 2>/dev/null || true)
[ -n "$wslns" ] || wslns=$(grep -m1 '^nameserver' /etc/resolv.conf 2>/dev/null || true)
printf 'nameserver 1.1.1.1\nnameserver 8.8.8.8\n%s\noptions single-request timeout:2 attempts:2\n' "$wslns" > /etc/resolv.conf.portside
# Replace a link (WSL can share it between systems) with our own file.
rm -f /etc/resolv.conf && cp /etc/resolv.conf.portside /etc/resolv.conf
pgrep -x dockerd >/dev/null && exec tail -f /dev/null
exec dockerd >/var/log/dockerd.log 2>&1
EOF
chmod 755 /usr/local/bin/portside-engine
cat > /etc/wsl.conf <<'EOF'
[user]
default = portside
[network]
generateResolvConf = false
[interop]
appendWindowsPath = false
EOF
[ -f /etc/resolv.conf.wsl ] || cat /etc/resolv.conf > /etc/resolv.conf.wsl 2>/dev/null || true
mkdir -p /home/portside/Sites
chown -R portside:portside /home/portside
echo "$2" > /etc/portside-provision
"#;

/// Fingerprint of `PROVISION`, stored in the distro, so an updated Portside
/// re-runs setup by itself (FNV-1a: stable across builds and platforms).
pub fn provision_id() -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in PROVISION.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn wsl_exe() -> PathBuf {
    PathBuf::from(r"C:\Windows\System32\wsl.exe")
}

/// Run wsl.exe and read its (often UTF-16) output.
async fn wsl(args: &[&str]) -> AppResult<process::Captured> {
    Ok(process::capture(&wsl_exe(), args).await?)
}

/// Like `wsl`, but gives up after `secs`: a Linux system that's still
/// starting, or a Docker that's stuck, must never hang Portside.
async fn wsl_quick(args: &[&str], secs: u64) -> Option<process::Captured> {
    match tokio::time::timeout(std::time::Duration::from_secs(secs), wsl(args)).await {
        Ok(Ok(out)) => Some(out),
        Ok(Err(e)) => {
            log::debug!("wsl {} failed: {e}", args.join(" "));
            None
        }
        Err(_) => {
            log::debug!("wsl {} timed out after {secs} s", args.join(" "));
            None
        }
    }
}

/// The end of Docker's own log inside the distro, for diagnostics.
pub async fn dockerd_log() -> String {
    wsl_quick(
        &[
            "-d",
            DISTRO,
            "-u",
            "root",
            "--exec",
            "tail",
            "-n",
            "30",
            "/var/log/dockerd.log",
        ],
        10,
    )
    .await
    .map(|o| format!("{}{}", o.stdout, o.stderr))
    .unwrap_or_default()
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

/// Run `docker` inside the distro as Portside's user, with a time limit.
pub async fn docker(args: &[&str], secs: u64) -> Option<process::Captured> {
    let mut all = vec!["-d", DISTRO, "-u", USER, "--exec", "docker"];
    all.extend_from_slice(args);
    wsl_quick(&all, secs).await
}

/// Docker inside the distro answers.
pub async fn docker_ready() -> bool {
    docker_version().await.is_some()
}

/// Docker's version inside the distro, once it answers.
pub async fn docker_version() -> Option<String> {
    let o = wsl_quick(
        &[
            "-d",
            DISTRO,
            "-u",
            USER,
            "--exec",
            "docker",
            "info",
            "--format",
            "{{.ServerVersion}}",
        ],
        15,
    )
    .await?;
    if !o.success {
        log::debug!("built-in engine: docker info: {}", o.stderr.trim());
    }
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
    // Start from a fresh Linux system: an earlier try may have left it stuck.
    // Only Portside's own system is stopped, never the person's others.
    let _ = wsl_quick(&["--terminate", DISTRO], 30).await;
    let mut probe = wsl_quick(&["-d", DISTRO, "-u", "root", "--exec", "echo", "ok"], 90).await;
    // Still stuck: restart WSL itself, but only when Portside's system is
    // the only one, so the person's own Linux systems are never stopped.
    if !probe.as_ref().is_some_and(|o| o.success) {
        let others = wsl_quick(&["--list", "--quiet"], 30)
            .await
            .map(|o| only_ours(&o.stdout))
            .unwrap_or(false);
        if others {
            log::info!("built-in engine: restarting WSL (only Portside's system is set up)");
            let _ = wsl_quick(&["--shutdown"], 60).await;
            probe = wsl_quick(&["-d", DISTRO, "-u", "root", "--exec", "echo", "ok"], 120).await;
        }
    }
    log::info!(
        "built-in engine: Linux system answers: {}",
        probe
            .as_ref()
            .map(|o| format!("{} {}", o.stdout.trim(), o.stderr.trim()))
            .unwrap_or_else(|| "no".into())
    );
    if !probe.is_some_and(|o| o.success) {
        return Err(AppError::Fix(
            "Portside's Linux system isn't responding. Restart Windows, then try again.".into(),
        ));
    }
    let tools = to_linux(&download).unwrap_or_default();
    // Downloads Docker inside the Linux system: allow a slow connection.
    let out = wsl_quick(
        &[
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
            &provision_id(),
        ],
        600,
    )
    .await;
    if !out.as_ref().is_some_and(|o| o.success) {
        let log = wsl_quick(
            &[
                "-d",
                DISTRO,
                "-u",
                "root",
                "--exec",
                "tail",
                "-n",
                "40",
                "/var/log/portside-provision.log",
            ],
            15,
        )
        .await
        .map(|o| o.stdout)
        .unwrap_or_default();
        log::warn!(
            "built-in engine provision {}: {}\nprovision log:\n{log}",
            if out.is_some() { "failed" } else { "timed out" },
            out.map(|o| format!("{} {}", o.stdout, o.stderr))
                .unwrap_or_default()
                .trim()
        );
        return Err(AppError::Fix(
            "Setting up Docker inside Portside's Linux system didn't work. Check the internet connection and try again.".into(),
        ));
    }
    // wsl.conf changes apply on the next start.
    let _ = wsl_quick(&["--terminate", DISTRO], 30).await;

    emit("starting");
    // Set up: from now on Portside uses it, even if Docker is slow to start.
    remember(app)?;
    set_active(true);
    start_keepalive();
    // First starts can be slow, especially inside a virtual machine.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(240);
    while std::time::Instant::now() < deadline {
        if docker_ready().await {
            emit("done");
            return Ok("Docker is set up and running. Your sites can start now.".into());
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    log::warn!(
        "built-in engine: Docker hasn't answered yet. dockerd.log:\n{}",
        dockerd_log().await
    );
    Ok("Docker is set up and still starting. The first start can take a few minutes; Health shows when it's ready.".into())
}

/// On start: if this Portside's setup script is newer than the one the
/// distro was set up with, run it again (it only adds and updates), then
/// start Docker.
pub async fn ensure_current(app: AppHandle) {
    // Also moves the suggested sites folder inside the Linux system for
    // engines set up before that existed.
    let _ = remember(&app);
    let stored = wsl_quick(
        &[
            "-d",
            DISTRO,
            "-u",
            "root",
            "--exec",
            "cat",
            "/etc/portside-provision",
        ],
        60,
    )
    .await
    .map(|o| o.stdout.trim().to_string())
    .unwrap_or_default();
    if stored != provision_id() {
        log::info!(
            "built-in engine: updating its setup ({stored:?} -> {})",
            provision_id()
        );
        let tools = app
            .path()
            .app_local_data_dir()
            .ok()
            .and_then(|d| to_linux(&d.join("wsl").join("download")))
            .unwrap_or_default();
        let out = wsl_quick(
            &[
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
                &provision_id(),
            ],
            600,
        )
        .await;
        if !out.is_some_and(|o| o.success) {
            log::warn!(
                "built-in engine: updating its setup didn't work; Docker starts with the old one"
            );
        }
        let _ = wsl_quick(&["--terminate", DISTRO], 30).await;
    }
    start_keepalive();
}

/// Stop using the built-in engine: Docker stops and DDEV goes back to the
/// computer's own. With `remove`, Portside's Linux system is deleted too,
/// with the sites and databases inside it (sites in Windows folders stay).
pub async fn turn_off(app: &AppHandle, remove: bool) -> AppResult<String> {
    set_active(false);
    if let Ok(mut guard) = KEEPALIVE.lock() {
        if let Some(mut child) = guard.take() {
            let _ = child.start_kill();
        }
    }
    let _ = wsl_quick(&["--terminate", DISTRO], 30).await;
    if remove {
        let out = wsl_quick(&["--unregister", DISTRO], 120).await;
        if !out.as_ref().is_some_and(|o| o.success) {
            log::warn!(
                "built-in engine: unregister failed: {:?}",
                out.map(|o| o.stderr)
            );
            return Err(AppError::Fix(
                "Portside couldn't remove its Linux system. Restart Windows and try again.".into(),
            ));
        }
        if let Ok(dir) = app.path().app_local_data_dir() {
            let _ = std::fs::remove_dir_all(dir.join("wsl"));
        }
    }
    let state = app.state::<crate::settings::SettingsState>();
    let updated = {
        let mut s = state
            .0
            .lock()
            .map_err(|_| AppError::Fix("Settings are busy.".into()))?;
        s.builtin_engine = false;
        s.clone()
    };
    crate::settings::save(app, &updated)?;
    log::info!("built-in engine turned off (removed: {remove})");
    Ok(if remove {
        "The built-in engine and its Linux system were removed.".into()
    } else {
        "The built-in engine is off. Turn it on again from Health.".into()
    })
}

/// `%USERPROFILE%\Sites`, the sites folder Portside suggests without the
/// built-in engine.
fn is_default_windows_sites(folder: &str) -> bool {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    !home.is_empty()
        && folder
            .trim_end_matches(['\\', '/'])
            .eq_ignore_ascii_case(&format!("{home}\\Sites"))
}

/// Save that the built-in engine is in use.
fn remember(app: &AppHandle) -> AppResult<()> {
    let state = app.state::<crate::settings::SettingsState>();
    let updated = {
        let mut s = state
            .0
            .lock()
            .map_err(|_| AppError::Fix("Settings are busy.".into()))?;
        s.builtin_engine = true;
        // New sites now go inside Portside's Linux system (much faster),
        // unless the person picked a folder of their own.
        if s.sites_folder
            .as_deref()
            .is_some_and(is_default_windows_sites)
        {
            s.sites_folder = None;
        }
        s.clone()
    };
    crate::settings::save(app, &updated)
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

/// The built-in engine's HTTPS authority (made inside the distro by
/// mkcert, which DDEV there signs site certificates with), as PEM text.
pub async fn ca_pem() -> Option<String> {
    // Makes the authority if there's none yet. Trusting it inside Linux
    // needs root and isn't needed: browsers run on Windows.
    let _ = wsl_quick(
        &["-d", DISTRO, "-u", USER, "--exec", "mkcert", "-install"],
        60,
    )
    .await;
    let out = wsl_quick(
        &[
            "-d",
            DISTRO,
            "-u",
            USER,
            "--exec",
            "sh",
            "-c",
            "cat \"$(mkcert -CAROOT)/rootCA.pem\"",
        ],
        20,
    )
    .await?;
    let pem = out.stdout.trim().to_string();
    (out.success && pem.starts_with("-----BEGIN CERTIFICATE-----")).then_some(pem)
}

fn trusted_marker(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("wsl-https-trusted.txt"))
}

/// Windows trusts the built-in engine's HTTPS authority (as recorded when
/// Portside added it).
pub async fn https_trusted(app: &AppHandle) -> bool {
    let Some(pem) = ca_pem().await else {
        return false;
    };
    let hash = installer::sha256_hex(pem.as_bytes());
    trusted_marker(app)
        .and_then(|m| std::fs::read_to_string(m).ok())
        .is_some_and(|t| t.trim() == hash)
}

/// Add the built-in engine's HTTPS authority to this Windows user's
/// trusted roots. Windows shows its own confirmation once. No admin needed.
pub async fn trust_https(app: &AppHandle) -> AppResult<String> {
    let pem = ca_pem().await.ok_or_else(|| {
        AppError::Fix("Portside couldn't read the built-in engine's HTTPS certificate. Make sure the engine is running, then try again.".into())
    })?;
    let file = std::env::temp_dir().join(format!("portside-wsl-ca-{}.pem", std::process::id()));
    std::fs::write(&file, &pem)?;
    let certutil = Path::new(r"C:\Windows\System32\certutil.exe");
    let out = process::capture(
        certutil,
        &["-user", "-addstore", "Root", &file.to_string_lossy()],
    )
    .await;
    let _ = std::fs::remove_file(&file);
    let out = out?;
    if !out.success {
        log::warn!("certutil: {} {}", out.stdout.trim(), out.stderr.trim());
        return Err(AppError::Fix(
            "Windows didn't add the certificate (the confirmation may have been closed). Try again and choose Yes.".into(),
        ));
    }
    if let Some(marker) = trusted_marker(app) {
        let _ = std::fs::write(marker, installer::sha256_hex(pem.as_bytes()));
    }
    log::info!("built-in engine: HTTPS authority trusted for this Windows user");
    Ok("HTTPS is now trusted. Restart your browser, and restart running sites.".into())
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
    fn provision_id_is_stable() {
        assert_eq!(provision_id(), provision_id());
        assert_eq!(provision_id().len(), 16);
    }

    #[test]
    fn only_portside_distro() {
        assert!(only_ours("Portside\r\n"));
        assert!(!only_ours("Portside\r\nUbuntu\r\n"));
        assert!(!only_ours(""));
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
        assert!(
            PROVISION.contains("disable_ipv6=1"),
            "image pulls need IPv4"
        );
    }

    #[test]
    fn explains_wsl_errors() {
        assert!(wsl_problem("Error: 0x80370102").contains("virtualisation"));
        assert!(
            wsl_problem("A distribution with the supplied name already exists").contains("already")
        );
    }
}
