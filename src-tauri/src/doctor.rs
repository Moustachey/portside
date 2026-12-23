//! Doctor: health checks with fixes in one click.
//!
//! Every check returns a plain-English result. Where Portside can safely
//! fix the problem itself, the check names a fix that the UI shows as a
//! button. Nothing here changes the computer unless the person presses it.

use serde::{Deserialize, Serialize};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::engine::{self, EngineStatus};
use crate::error::{AppError, AppResult};
use crate::{ddev, paths, process};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FixId {
    /// Open or start the installed Docker app.
    StartEngine,
    /// Move DDEV's router to ports 8080/8443 when 80/443 are taken.
    UseOtherPorts,
    /// Trust DDEV's local HTTPS certificates (Windows only for now).
    TrustHttps,
    /// Download DDEV into Portside's own tools folder (install or repair).
    InstallDdev,
    /// Windows: turn on WSL and the Virtual Machine Platform (asks for
    /// permission, then needs a restart).
    EnableWsl,
    /// Linux: add the person to the docker group (asks for a password).
    JoinDockerGroup,
    /// Linux: start Docker Engine at boot (asks for a password).
    EnableDockerService,
    /// Linux: install Docker Engine with the system package manager
    /// (Debian, Ubuntu, Linux Mint and relatives; asks for a password).
    InstallDockerEngine,
    /// Windows: set up Portside's built-in engine (Docker Engine in its own
    /// WSL system). No extra app, no licence.
    InstallBuiltInEngine,
    /// Let Portside add site addresses without a password each time
    /// (macOS and Linux).
    InstallHostsHelper,
    /// Point Docker at an engine that is running (`docker context use`),
    /// when the selected one isn't.
    UseRunningContext,
    /// UI only: run the failed action again.
    Retry,
    /// UI only: open the Health page.
    OpenHealth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    Ok,
    Warning,
    Problem,
    /// Couldn't be checked (for example, offline). Not shown as a fault.
    Skipped,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub id: &'static str,
    pub title: &'static str,
    pub level: Level,
    pub detail: String,
    pub fix: Option<FixId>,
    /// Button text for the fix.
    pub fix_label: Option<String>,
    /// Plain steps for the person to follow, when a button can't do it all.
    pub steps: Vec<String>,
}

impl Check {
    pub(crate) fn new(
        id: &'static str,
        title: &'static str,
        level: Level,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            id,
            title,
            level,
            detail: detail.into(),
            fix: None,
            fix_label: None,
            steps: Vec::new(),
        }
    }
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn with_steps(mut self, steps: Vec<String>) -> Self {
        self.steps = steps;
        self
    }
    pub(crate) fn with_fix(mut self, fix: FixId, label: impl Into<String>) -> Self {
        self.fix = Some(fix);
        self.fix_label = Some(label.into());
        self
    }
}

/// Run every check. Independent checks run at the same time.
pub async fn run(ddev_override: Option<&str>, app: Option<&tauri::AppHandle>) -> Vec<Check> {
    let ddev_bin = paths::resolve_ddev(ddev_override);
    let (ddev_check, engine, ports, disk, dns, https) = tokio::join!(
        check_ddev(ddev_bin.clone()),
        engine::status(),
        check_ports(),
        tokio::task::spawn_blocking(check_disk),
        tokio::task::spawn_blocking(check_dns),
        check_https(app),
    );
    // Operating system settings come first: nothing else works without them.
    let mut checks = crate::system::checks(engine.running).await;
    checks.push(ddev_check);
    checks.push(check_engine(&engine));
    if let Some(c) = check_context(&engine).await {
        checks.push(c);
    }
    if let Some(c) = check_site_addresses().await {
        checks.push(c);
    }
    checks.extend(ports);
    checks.push(disk.unwrap_or_else(|_| skipped("disk", "Disk space")));
    checks.push(dns.unwrap_or_else(|_| skipped("dns", "Site addresses")));
    checks.push(https);
    wait_for_system(&mut checks);
    for c in &checks {
        log::debug!("health {}: {:?} {}", c.id, c.level, c.detail);
    }
    checks
}

/// The built-in engine needs WSL: until Windows settings are fixed, say so
/// instead of offering a button that can't work yet.
fn wait_for_system(checks: &mut [Check]) {
    let blocked = checks
        .iter()
        .any(|c| c.id.starts_with("system") && c.level == Level::Problem);
    if !blocked {
        return;
    }
    for c in checks.iter_mut() {
        if c.fix == Some(FixId::InstallBuiltInEngine) {
            c.fix = None;
            c.fix_label = None;
            c.detail = format!(
                "{} Fix the Windows settings above first, then Portside can set up Docker for you.",
                c.detail
            );
        }
    }
}

fn skipped(id: &'static str, title: &'static str) -> Check {
    Check::new(id, title, Level::Skipped, "Portside couldn't check this.")
}

async fn check_ddev(bin: Option<PathBuf>) -> Check {
    let title = "DDEV";
    let Some(bin) = bin else {
        return Check::new(
            "ddev",
            title,
            Level::Problem,
            "DDEV isn't installed yet. Portside can download and set it up for you. No password needed.",
        )
        .with_fix(FixId::InstallDdev, "Install DDEV");
    };
    // DDEV needs its helper next to it or on the PATH to add site addresses.
    if paths::find_executable("ddev-hostname").is_none() {
        return Check::new(
            "ddev",
            title,
            Level::Problem,
            "DDEV is missing one of its parts (ddev-hostname), so some sites won't start. Portside can repair it.",
        )
        .with_fix(FixId::InstallDdev, "Repair DDEV");
    }
    match ddev::version(&bin).await {
        Ok(v) => {
            let version = v
                .get("DDEV version")
                .and_then(|x| x.as_str())
                .unwrap_or("unknown version")
                .to_string();
            let source = if paths::has_managed_ddev() {
                " (installed by Portside)"
            } else {
                ""
            };
            if let Some(expected) = crate::devmode::sandbox_ddev_dir() {
                if let Some(problem) = sandbox_problem(&version, &v, &expected) {
                    log::warn!("Sandbox check failed: {problem}");
                    return Check::new("ddev", title, Level::Problem, problem)
                        .with_fix(FixId::InstallDdev, "Use Portside's own DDEV");
                }
            }
            let sandbox = if crate::devmode::sandbox_home().is_some() {
                " Sandbox on: kept separate from your own DDEV setup."
            } else {
                ""
            };
            // A newer DDEV: Portside updates its own copy; a DDEV installed
            // another way is only mentioned.
            if let Some(newest) = crate::installer::newest_version().await {
                if crate::installer::is_newer(&newest, &version) {
                    if paths::has_managed_ddev() {
                        return Check::new(
                            "ddev",
                            title,
                            Level::Warning,
                            format!("DDEV {newest} is out (you have {version}). Your sites and settings stay as they are.{sandbox}"),
                        )
                        .with_fix(FixId::InstallDdev, "Update DDEV");
                    }
                    return Check::new(
                        "ddev",
                        title,
                        Level::Ok,
                        format!("DDEV {version} is ready. {newest} is out: update it the way you installed it.{sandbox}"),
                    );
                }
            }
            Check::new(
                "ddev",
                title,
                Level::Ok,
                format!("DDEV {version} is ready{source}.{sandbox}"),
            )
        }
        Err(e) => Check::new("ddev", title, Level::Problem, e.to_string())
            .with_fix(FixId::InstallDdev, "Repair DDEV"),
    }
}

/// Why the sandbox isn't isolating DDEV, if it isn't.
fn sandbox_problem(
    version: &str,
    raw: &serde_json::Value,
    expected: &std::path::Path,
) -> Option<String> {
    if !crate::devmode::supports_sandbox(version) {
        let (a, b, c) = crate::devmode::MIN_SANDBOX_DDEV;
        return Some(format!(
            "The development sandbox needs DDEV {a}.{b}.{c} or later, and this is DDEV {version}. Until it's updated, Portside would share settings with your own DDEV setup."
        ));
    }
    let reported = raw.get("global-ddev-dir").and_then(|x| x.as_str())?;
    (!crate::devmode::same_dir(reported, expected)).then(|| {
        format!(
            "The development sandbox isn't working: DDEV is using {reported} instead of Portside's own folder."
        )
    })
}

fn check_engine(status: &EngineStatus) -> Check {
    let title = "Docker";
    if status.running {
        let v = status.server_version.as_deref().unwrap_or("?");
        let ctx = status.context.as_deref().unwrap_or("default");
        return Check::new(
            "engine",
            title,
            Level::Ok,
            format!("Running (version {v}, context \"{ctx}\")."),
        );
    }
    let detail = status
        .problem
        .clone()
        .unwrap_or_else(|| "Docker isn't running.".into());
    let check = Check::new("engine", title, Level::Problem, detail);
    if crate::wsl::active() || crate::lima::active() {
        return check.with_fix(FixId::StartEngine, "Start the built-in engine");
    }
    match engine_app(status) {
        Some(app) => check.with_fix(FixId::StartEngine, format!("Start {}", app.name())),
        None if cfg!(target_os = "linux") && paths::find_executable("apt-get").is_some() => {
            check.with_fix(FixId::InstallDockerEngine, "Install Docker Engine")
        }
        None if crate::recommend::built_in_available(std::env::consts::OS) => {
            check.with_fix(FixId::InstallBuiltInEngine, "Set up the built-in engine")
        }
        None => check,
    }
}

/// The shell script that installs Docker Engine on apt-based Linux, run as
/// root through pkexec. Uses the distribution's own packages. `user` must
/// already be checked by `current_user`.
pub fn docker_engine_script(user: &str) -> String {
    [
        "set -e",
        "export DEBIAN_FRONTEND=noninteractive",
        "apt-get update",
        "apt-get install -y docker.io",
        // Optional extras: older releases may not have these packages.
        "apt-get install -y docker-buildx || true",
        "apt-get install -y docker-compose-v2 || true",
        "systemctl enable --now docker || true",
        &format!("usermod -aG docker {user}"),
    ]
    .join("\n")
}

// ---------------------------------------------------------------- ports

/// Process names that mean "DDEV's own router is on this port".
const DOCKER_OWNERS: &[&str] = &[
    "docker",
    "com.docker",
    "vpnkit",
    "orbstack",
    "orb",
    "limactl",
    "lima",
    "colima",
    "ssh",
    "rancher",
    "wslrelay",
    "podman",
    "gvproxy",
];

/// What a port is doing, for one port.
#[derive(Debug, PartialEq, Eq)]
pub enum PortUse {
    Free,
    /// Used by Docker (DDEV's router). Fine.
    Docker(String),
    /// Used by another app; the name if we could find it.
    Other(Option<String>),
}

pub fn classify(owner: Option<&str>) -> PortUse {
    match owner {
        Some(name) => {
            let lower = name.to_lowercase();
            if DOCKER_OWNERS.iter().any(|d| lower.contains(d)) {
                PortUse::Docker(name.to_string())
            } else {
                PortUse::Other(Some(name.to_string()))
            }
        }
        None => PortUse::Other(None),
    }
}

/// Ports published by DDEV's router container, as Docker reports them
/// (e.g. "0.0.0.0:80->80/tcp, 0.0.0.0:443->443/tcp"). On Linux the router's
/// helper runs as root, so `lsof` can't name it; this fills that gap.
async fn router_ports() -> String {
    let Some(docker) = paths::find_executable("docker") else {
        return String::new();
    };
    process::capture(
        &docker,
        &[
            "ps",
            "--filter",
            "name=ddev-router",
            "--format",
            "{{.Ports}}",
        ],
    )
    .await
    .map(|o| o.stdout)
    .unwrap_or_default()
}

/// macOS and Linux: whether new addresses outside ddev.site can be added
/// without a password. Shown only to people who use such addresses.
async fn check_site_addresses() -> Option<Check> {
    let title = "Site addresses";
    if crate::hosts::helper_ready().await {
        return Some(Check::new(
            "site-addresses",
            title,
            Level::Ok,
            "Portside adds addresses like blog.local without asking each time.",
        ));
    }
    let path = if cfg!(windows) {
        std::env::var("windir").unwrap_or_else(|_| r"C:\Windows".into())
            + r"\System32\drivers\etc\hosts"
    } else {
        "/etc/hosts".to_string()
    };
    let hosts = std::fs::read_to_string(path).unwrap_or_default();
    hosts.lines().any(|l| l.ends_with(crate::hosts::MARK)).then(|| {
        Check::new(
            "site-addresses",
            title,
            Level::Warning,
            "Each new address like blog.local asks for your permission. Allow Portside to add them without asking (asks once).",
        )
        .with_fix(FixId::InstallHostsHelper, "Allow")
    })
}

/// Every running container and the ports it publishes, one per line:
/// `name<TAB>ports`.
async fn published_ports() -> String {
    let Some(docker) = paths::find_executable("docker") else {
        return String::new();
    };
    process::capture(&docker, &["ps", "--format", "{{.Names}}\t{{.Ports}}"])
        .await
        .map(|o| o.stdout)
        .unwrap_or_default()
}

/// The container (other than DDEV's router) publishing `port` on this
/// computer, from `published_ports` output.
pub fn container_on_port(ps: &str, port: u16) -> Option<String> {
    let needle = format!(":{port}->");
    ps.lines().find_map(|line| {
        let (name, ports) = line.split_once('\t')?;
        let name = name.trim();
        (name != "ddev-router" && !name.is_empty() && ports.contains(&needle))
            .then(|| name.to_string())
    })
}

/// Docker contexts other than the current one that answer, if the current
/// one doesn't. Checked one at a time, a few seconds each.
async fn live_context(docker: &Path, current: Option<&str>) -> Option<String> {
    let out = process::capture(docker, &["context", "ls", "--format", "{{.Name}}"])
        .await
        .ok()?;
    for name in out
        .stdout
        .lines()
        .map(str::trim)
        .filter(|n| !n.is_empty() && Some(*n) != current)
        .take(6)
    {
        let args = [
            "--context",
            name,
            "version",
            "--format",
            "{{.Server.Version}}",
        ];
        let probe = process::capture(docker, &args);
        if let Ok(Ok(o)) = tokio::time::timeout(std::time::Duration::from_secs(5), probe).await {
            if o.success && !o.stdout.trim().is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// Docker can have several engines set up (Docker Desktop, OrbStack,
/// Colima, Rancher Desktop…) and talks to one at a time, its "context".
/// If the chosen one is stopped but another is running, say so.
async fn check_context(engine: &EngineStatus) -> Option<Check> {
    if crate::wsl::active() || crate::lima::active() || engine.docker_cli.is_none() {
        return None;
    }
    let title = "Docker engine in use";
    if std::env::var_os("DOCKER_HOST").is_some() {
        return Some(Check::new(
            "docker-context",
            title,
            if engine.running {
                Level::Ok
            } else {
                Level::Warning
            },
            "Docker is set by the DOCKER_HOST environment variable, so Portside uses that engine.",
        ));
    }
    let current = engine.context.as_deref();
    if engine.running {
        return current.map(|c| {
            Check::new(
                "docker-context",
                title,
                Level::Ok,
                format!("Docker uses \"{c}\", and it's running."),
            )
        });
    }
    let docker = paths::find_executable("docker")?;
    let live = live_context(&docker, current).await?;
    let now = current
        .map(|c| format!("\"{c}\""))
        .unwrap_or_else(|| "an engine".into());
    Some(
        Check::new(
            "docker-context",
            title,
            Level::Problem,
            format!("Docker is set to use {now}, which isn't running, but \"{live}\" is. Switch Docker to \"{live}\" to use it."),
        )
        .with_fix(FixId::UseRunningContext, format!("Use {live}")),
    )
}

pub fn router_has_port(ports: &str, port: u16) -> bool {
    ports.contains(&format!(":{port}->"))
}

/// The router ports DDEV is set to use, from its global config.
/// Defaults to 80 and 443.
pub fn configured_ports(global_config: &str) -> (u16, u16) {
    let read = |key: &str, default: u16| {
        global_config
            .lines()
            .map(str::trim)
            .filter(|l| !l.starts_with('#'))
            .find_map(|l| l.strip_prefix(key))
            .and_then(|v| {
                v.trim_start_matches(':')
                    .trim()
                    .trim_matches('"')
                    .parse()
                    .ok()
            })
            .unwrap_or(default)
    };
    (read("router_http_port", 80), read("router_https_port", 443))
}

fn ddev_global_config() -> String {
    let dir = std::env::var_os("DDEV_GLOBAL_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".ddev"));
    std::fs::read_to_string(dir.join("global_config.yaml")).unwrap_or_default()
}

async fn check_ports() -> Vec<Check> {
    let router = router_ports().await;
    let (http, https) = configured_ports(&ddev_global_config());
    let mut out = Vec::new();
    for (id, title, port) in [
        ("port-http", "Web port", http),
        ("port-https", "Secure web port", https),
    ] {
        let in_use = tokio::task::spawn_blocking(move || port_in_use(port))
            .await
            .unwrap_or(false);
        let usage = if in_use && router_has_port(&router, port) {
            PortUse::Docker("ddev-router".into())
        } else if in_use {
            match classify(port_owner(port).await.as_deref()) {
                // Docker holds the port, but not for DDEV's router: another
                // tool's proxy container would stop DDEV's router starting.
                PortUse::Docker(owner) => match container_on_port(&published_ports().await, port) {
                    Some(name) => PortUse::Other(Some(format!("the Docker container \"{name}\""))),
                    None => PortUse::Docker(owner),
                },
                other => other,
            }
        } else {
            PortUse::Free
        };
        out.push(port_check(id, title, port, usage));
    }
    out
}

fn port_check(id: &'static str, title: &'static str, port: u16, usage: PortUse) -> Check {
    match usage {
        PortUse::Free => Check::new(
            id,
            title,
            Level::Ok,
            format!("Port {port} is free for your sites."),
        ),
        PortUse::Docker(_) => Check::new(
            id,
            title,
            Level::Ok,
            format!("Port {port} is being used by DDEV, as expected."),
        ),
        PortUse::Other(name) => {
            let who = name
                .map(|n| format!("\"{n}\""))
                .unwrap_or_else(|| "another app".into());
            if port == 80 || port == 443 {
                Check::new(
                    id,
                    title,
                    Level::Problem,
                    format!(
                        "Port {port} is being used by {who}. Quit that app, or let your sites use ports 8080 and 8443 instead (site addresses will include the port number)."
                    ),
                )
                .with_fix(FixId::UseOtherPorts, "Use ports 8080 and 8443")
            } else {
                Check::new(
                    id,
                    title,
                    Level::Problem,
                    format!("Port {port} is being used by {who}. Quit that app so your sites can start."),
                )
            }
        }
    }
}

fn port_in_use(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok()
}

/// Name of the process listening on `port`, if the OS will tell us.
async fn port_owner(port: u16) -> Option<String> {
    #[cfg(unix)]
    {
        let lsof = paths::find_executable("lsof")
            .or_else(|| Some(PathBuf::from("/usr/sbin/lsof")).filter(|p| p.exists()))?;
        let arg = format!("-iTCP:{port}");
        let out = process::capture(&lsof, &["-nP", &arg, "-sTCP:LISTEN", "-Fc"])
            .await
            .ok()?;
        parse_lsof(&out.stdout)
    }
    #[cfg(windows)]
    {
        let netstat = PathBuf::from(r"C:\Windows\System32\NETSTAT.EXE");
        let out = process::capture(&netstat, &["-ano", "-p", "TCP"])
            .await
            .ok()?;
        let pid = parse_netstat_pid(&out.stdout, port)?;
        let tasklist = PathBuf::from(r"C:\Windows\System32\tasklist.exe");
        let filter = format!("PID eq {pid}");
        let out = process::capture(&tasklist, &["/FI", &filter, "/FO", "CSV", "/NH"])
            .await
            .ok()?;
        out.stdout
            .split(',')
            .next()
            .map(|s| s.trim_matches('"').trim().to_string())
            .filter(|s| !s.is_empty() && !s.starts_with("INFO"))
    }
}

/// `lsof -Fc` prints lines like `p123` and `cnginx`. Take the first command.
#[cfg_attr(not(unix), allow(dead_code))]
fn parse_lsof(out: &str) -> Option<String> {
    out.lines()
        .find_map(|l| l.strip_prefix('c'))
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

/// Find the PID listening on `port` in `netstat -ano` output.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_netstat_pid(out: &str, port: u16) -> Option<u32> {
    let suffix = format!(":{port}");
    out.lines().find_map(|line| {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 5
            && cols[0].eq_ignore_ascii_case("TCP")
            && cols[1].ends_with(&suffix)
            && cols[3].eq_ignore_ascii_case("LISTENING")
        {
            cols[4].parse().ok()
        } else {
            None
        }
    })
}

// ---------------------------------------------------------------- disk

const DISK_PROBLEM_GB: u64 = 5;
const DISK_WARNING_GB: u64 = 15;

pub fn disk_level(free_gb: u64) -> Level {
    if free_gb < DISK_PROBLEM_GB {
        Level::Problem
    } else if free_gb < DISK_WARNING_GB {
        Level::Warning
    } else {
        Level::Ok
    }
}

fn check_disk() -> Check {
    let home = home_dir();
    let Ok(bytes) = fs2::available_space(&home) else {
        return skipped("disk", "Disk space");
    };
    let gb = bytes / 1_000_000_000;
    let level = disk_level(gb);
    let detail = match level {
        Level::Ok => format!("{gb} GB free."),
        Level::Warning => format!("{gb} GB free. Sites and their databases can use a lot of space, so keep at least {DISK_WARNING_GB} GB free."),
        _ => format!("Only {gb} GB free. Sites may fail to start. Free up some space."),
    };
    Check::new("disk", "Disk space", level, detail)
}

fn home_dir() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

// ---------------------------------------------------------------- DNS

fn resolves_to_loopback(host: &str) -> Option<bool> {
    let addrs: Vec<SocketAddr> = (host, 80).to_socket_addrs().ok()?.collect();
    Some(addrs.iter().any(|a| a.ip().is_loopback()))
}

fn check_dns() -> Check {
    let title = "Site addresses";
    match resolves_to_loopback("portside-check.ddev.site") {
        Some(true) => Check::new("dns", title, Level::Ok, "Addresses like mysite.ddev.site work on this network."),
        Some(false) => Check::new(
            "dns",
            title,
            Level::Warning,
            "Your network sends .ddev.site addresses somewhere else. DDEV will add each site to your computer's hosts file instead, which asks for your password.",
        ),
        None => {
            // Can't resolve anything at all: probably offline.
            if resolves_to_loopback("github.com").is_none() {
                Check::new("dns", title, Level::Skipped, "You seem to be offline, so this couldn't be checked. Sites still work offline.")
            } else {
                Check::new(
                    "dns",
                    title,
                    Level::Warning,
                    "Your network blocks .ddev.site addresses (often a router or DNS filter). DDEV will add each site to your computer's hosts file instead, which asks for your password.",
                )
            }
        }
    }
}

// ---------------------------------------------------------------- HTTPS

async fn check_https(app: Option<&tauri::AppHandle>) -> Check {
    let title = "HTTPS certificates";
    // Built-in engine: DDEV runs inside Portside's WSL system, with its own
    // certificate authority that Windows needs to trust.
    if let (true, Some(app)) = (crate::wsl::active(), app) {
        if crate::wsl::https_trusted(app).await {
            return Check::new(
                "https",
                title,
                Level::Ok,
                "Your sites use trusted HTTPS certificates.",
            );
        }
        return Check::new(
            "https",
            title,
            Level::Warning,
            "HTTPS from the built-in engine isn't trusted yet, so browsers will show a security warning. Windows asks you to confirm once.",
        )
        .with_fix(FixId::TrustHttps, "Trust HTTPS");
    }
    let Some(mkcert) = paths::find_executable("mkcert") else {
        return Check::new(
            "https",
            title,
            Level::Warning,
            "HTTPS isn't set up yet, so browsers will show a security warning for your sites. Install DDEV from Health first: it brings what HTTPS needs.",
        );
    };
    if crate::https::trusted(&mkcert).await {
        return Check::new(
            "https",
            title,
            Level::Ok,
            "Your sites use trusted HTTPS certificates.",
        );
    }
    let detail = if cfg!(windows) {
        "HTTPS isn't trusted yet, so browsers will show a security warning for your sites. Windows asks you to confirm."
    } else {
        "HTTPS isn't trusted yet, so browsers will show a security warning for your sites. Your computer asks for your password once."
    };
    Check::new("https", title, Level::Warning, detail).with_fix(FixId::TrustHttps, "Trust HTTPS")
}

// ---------------------------------------------------------------- fixes

/// A Docker app Portside knows how to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineApp {
    OrbStack,
    DockerDesktop,
    RancherDesktop,
    Colima,
    DockerEngine,
}

impl EngineApp {
    pub fn name(self) -> &'static str {
        match self {
            Self::OrbStack => "OrbStack",
            Self::DockerDesktop => "Docker Desktop",
            Self::RancherDesktop => "Rancher Desktop",
            Self::Colima => "Colima",
            Self::DockerEngine => "Docker",
        }
    }
}

/// Pick which installed app to start, preferring the active Docker context.
pub fn engine_app(status: &EngineStatus) -> Option<EngineApp> {
    let has = |n: &str| status.providers_installed.iter().any(|p| p == n);
    let ctx = status.context.as_deref().unwrap_or("").to_lowercase();
    let preferred = if ctx.contains("orbstack") {
        Some(EngineApp::OrbStack)
    } else if ctx.contains("colima") {
        Some(EngineApp::Colima)
    } else if ctx.contains("rancher") {
        Some(EngineApp::RancherDesktop)
    } else if ctx.starts_with("desktop") {
        Some(EngineApp::DockerDesktop)
    } else {
        None
    };
    let installed = |a: EngineApp| match a {
        EngineApp::OrbStack => has("OrbStack"),
        EngineApp::DockerDesktop => has("Docker Desktop"),
        EngineApp::RancherDesktop => has("Rancher Desktop"),
        EngineApp::Colima => has("Colima"),
        EngineApp::DockerEngine => has("Docker Engine"),
    };
    preferred.filter(|a| installed(*a)).or_else(|| {
        [
            EngineApp::OrbStack,
            EngineApp::DockerDesktop,
            EngineApp::RancherDesktop,
            EngineApp::Colima,
            EngineApp::DockerEngine,
        ]
        .into_iter()
        .find(|a| installed(*a))
    })
}

/// Run a fix. Returns a short message to show the person.
pub async fn apply(
    app: &tauri::AppHandle,
    fix: FixId,
    ddev_override: Option<&str>,
) -> AppResult<String> {
    log::info!("fix requested: {fix:?}");
    let result = apply_inner(app, fix, ddev_override).await;
    match &result {
        Ok(msg) => log::info!("fix {fix:?} done: {msg}"),
        Err(e) => log::warn!("fix {fix:?} failed: {e}"),
    }
    result
}

async fn apply_inner(
    app: &tauri::AppHandle,
    fix: FixId,
    ddev_override: Option<&str>,
) -> AppResult<String> {
    match fix {
        FixId::EnableWsl => enable_wsl().await,
        FixId::JoinDockerGroup => {
            let user = current_user().ok_or_else(|| {
                AppError::Fix("Portside couldn't tell which account you're using.".into())
            })?;
            elevated(&["usermod", "-aG", "docker", &user]).await?;
            Ok("Done. Log out and back in (or restart) so the change takes effect.".into())
        }
        FixId::InstallDockerEngine => {
            let user = current_user().ok_or_else(|| {
                AppError::Fix("Portside couldn't tell which account you're using.".into())
            })?;
            elevated(&["sh", "-c", &docker_engine_script(&user)]).await?;
            Ok("Docker Engine is installed. Log out and back in (or restart) so your account can use it.".into())
        }
        FixId::EnableDockerService => {
            elevated(&["systemctl", "enable", "--now", "docker"]).await?;
            Ok("Docker now starts with your computer.".into())
        }
        FixId::InstallDdev => {
            let dir = crate::installer::tools_dir(app)?;
            let version = crate::installer::install_ddev(app, &dir).await?;
            Ok(format!("DDEV {version} is installed and ready."))
        }
        FixId::InstallBuiltInEngine if cfg!(target_os = "macos") => crate::lima::install(app).await,
        FixId::InstallBuiltInEngine => crate::wsl::install(app).await,
        FixId::StartEngine if crate::lima::active() => {
            tauri::async_runtime::spawn(crate::lima::ensure_running(app.clone()));
            Ok("Starting Portside's built-in engine…".into())
        }
        FixId::StartEngine if crate::wsl::active() => {
            crate::wsl::start_keepalive();
            Ok("Starting Portside's built-in engine…".into())
        }
        FixId::StartEngine => start_engine().await,
        FixId::UseOtherPorts => {
            let bin = paths::resolve_ddev(ddev_override).ok_or(AppError::DdevNotFound)?;
            let out = process::capture_ddev(
                &bin,
                &[
                    "config",
                    "global",
                    "--router-http-port=8080",
                    "--router-https-port=8443",
                ],
            )
            .await?;
            if out.success {
                Ok("Done. Restart your sites to use ports 8080 and 8443.".into())
            } else {
                Err(AppError::Fix(first_line(&out.stderr)))
            }
        }
        FixId::TrustHttps if crate::wsl::active() => crate::wsl::trust_https(app).await,
        FixId::TrustHttps => crate::https::trust().await,
        FixId::InstallHostsHelper => crate::hosts::install_helper().await,
        FixId::UseRunningContext => {
            let docker = paths::find_executable("docker")
                .ok_or_else(|| AppError::Fix("Portside can't find Docker.".into()))?;
            let current = process::capture(&docker, &["context", "show"])
                .await
                .ok()
                .map(|o| o.stdout.trim().to_string());
            let live = live_context(&docker, current.as_deref())
                .await
                .ok_or_else(|| AppError::Fix("No other Docker engine is running now.".into()))?;
            let out = process::capture(&docker, &["context", "use", &live]).await?;
            if out.success {
                Ok(format!("Docker now uses \"{live}\"."))
            } else {
                Err(AppError::Fix(first_line(&out.stderr)))
            }
        }
        FixId::Retry | FixId::OpenHealth => Err(AppError::Fix(
            "This fix is handled by the app window.".into(),
        )),
    }
}

/// The signed-in user's name, if it's a safe account name.
fn current_user() -> Option<String> {
    let name = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .ok()?;
    let ok = !name.is_empty()
        && name.len() <= 64
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    ok.then_some(name)
}

/// Linux: run a system command through pkexec, which shows the desktop's
/// own password window. Only fixed commands from this file are passed in.
async fn elevated(args: &[&str]) -> AppResult<()> {
    let pkexec = paths::find_executable("pkexec").ok_or_else(|| {
        AppError::Fix("This computer has no password window Portside can use. Ask your administrator to make this change.".into())
    })?;
    let program = paths::find_executable(args[0])
        .ok_or_else(|| AppError::Fix(format!("{} isn't installed.", args[0])))?;
    let mut full: Vec<String> = vec![program.display().to_string()];
    full.extend(args[1..].iter().map(|a| a.to_string()));
    let refs: Vec<&str> = full.iter().map(String::as_str).collect();
    let out = process::capture(&pkexec, &refs).await?;
    if out.success {
        Ok(())
    } else if out.stderr.to_lowercase().contains("dismissed")
        || out.stderr.to_lowercase().contains("not authorized")
    {
        Err(AppError::Fix(
            "Nothing was changed because the password window was closed.".into(),
        ))
    } else {
        Err(AppError::Fix(first_line(&out.stderr)))
    }
}

/// Windows: turn on WSL and the Virtual Machine Platform. Windows shows its
/// own permission prompt; a restart finishes the job.
async fn enable_wsl() -> AppResult<String> {
    if !cfg!(windows) {
        return Err(AppError::Fix("This fix is for Windows.".into()));
    }
    let ps = PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
    let out = process::capture(
        &ps,
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Start-Process -FilePath wsl.exe -ArgumentList '--install','--no-distribution' -Verb RunAs -Wait",
        ],
    )
    .await?;
    if out.success {
        Ok(
            "WSL is being turned on. Restart Windows when it finishes, then open Portside again."
                .into(),
        )
    } else if out.stderr.to_lowercase().contains("canceled")
        || out.stderr.to_lowercase().contains("cancelled")
    {
        Err(AppError::Fix(
            "Nothing was changed because the permission prompt was cancelled.".into(),
        ))
    } else {
        Err(AppError::Fix(first_line(&out.stderr)))
    }
}

fn first_line(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("The fix didn't work.")
        .to_string()
}

async fn start_engine() -> AppResult<String> {
    let status = engine::status().await;
    if status.running {
        return Ok("Docker is already running.".into());
    }
    let app = engine_app(&status).ok_or_else(|| {
        AppError::Fix("No Docker app is installed yet. Portside will be able to install one for you in a coming update.".into())
    })?;
    launch(app).await?;
    Ok(format!("Starting {}. This can take a minute.", app.name()))
}

/// Start the app. Desktop apps (Docker Desktop on Windows) keep running,
/// so Portside doesn't wait for them. Launchers that finish (`open`,
/// `colima start`, a password window) are waited for, so a failure or a
/// cancelled password prompt is reported straight away.
async fn launch(app: EngineApp) -> AppResult<()> {
    let (program, args) = launch_command(app)?;
    let mut cmd = process::command(&program);
    cmd.args(&args);
    if cfg!(windows) {
        cmd.kill_on_drop(false);
        let mut child = cmd.spawn()?;
        tauri::async_runtime::spawn(async move {
            let _ = child.wait().await;
        });
        return Ok(());
    }
    let out = cmd.output().await?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(AppError::Fix(match out.status.code() {
            // pkexec: 126 = cancelled, 127 = not authorised.
            Some(126) | Some(127) => format!(
                "{} wasn't started because the password window was closed.",
                app.name()
            ),
            _ => format!("{} couldn't be started: {}", app.name(), first_line(&err)),
        }))
    }
}

fn launch_command(app: EngineApp) -> AppResult<(PathBuf, Vec<String>)> {
    let unsupported = || {
        AppError::Fix(format!(
            "Portside can't start {} on this system yet. Open it yourself.",
            app.name()
        ))
    };
    #[cfg(target_os = "macos")]
    {
        let open = PathBuf::from("/usr/bin/open");
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        match app {
            EngineApp::OrbStack => Ok((open, s(&["-g", "-a", "OrbStack"]))),
            EngineApp::DockerDesktop => Ok((open, s(&["-g", "-a", "Docker"]))),
            EngineApp::RancherDesktop => Ok((open, s(&["-g", "-a", "Rancher Desktop"]))),
            EngineApp::Colima => Ok((
                paths::find_executable("colima").ok_or_else(unsupported)?,
                s(&["start"]),
            )),
            EngineApp::DockerEngine => Err(unsupported()),
        }
    }
    #[cfg(windows)]
    {
        let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
        match app {
            EngineApp::DockerDesktop => Ok((
                env("ProgramFiles")
                    .ok_or_else(unsupported)?
                    .join(r"Docker\Docker\Docker Desktop.exe"),
                vec![],
            )),
            EngineApp::RancherDesktop => Ok((
                env("LOCALAPPDATA")
                    .ok_or_else(unsupported)?
                    .join(r"Programs\Rancher Desktop\Rancher Desktop.exe"),
                vec![],
            )),
            _ => Err(unsupported()),
        }
    }
    #[cfg(target_os = "linux")]
    {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        match app {
            // pkexec shows the desktop's own password window, no terminal.
            EngineApp::DockerEngine => {
                let pkexec = paths::find_executable("pkexec").ok_or_else(unsupported)?;
                let systemctl = paths::find_executable("systemctl").ok_or_else(unsupported)?;
                Ok((
                    pkexec,
                    vec![
                        systemctl.display().to_string(),
                        "start".into(),
                        "docker".into(),
                    ],
                ))
            }
            EngineApp::DockerDesktop => Ok((
                paths::find_executable("systemctl").ok_or_else(unsupported)?,
                s(&["--user", "start", "docker-desktop"]),
            )),
            EngineApp::Colima => Ok((
                paths::find_executable("colima").ok_or_else(unsupported)?,
                s(&["start"]),
            )),
            _ => Err(unsupported()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(ctx: Option<&str>, providers: &[&str]) -> EngineStatus {
        EngineStatus {
            docker_cli: Some("docker".into()),
            running: false,
            server_version: None,
            context: ctx.map(Into::into),
            providers_installed: providers.iter().map(|s| s.to_string()).collect(),
            problem: None,
        }
    }

    #[test]
    fn engine_app_prefers_active_context() {
        let s = status(Some("desktop-linux"), &["OrbStack", "Docker Desktop"]);
        assert_eq!(engine_app(&s), Some(EngineApp::DockerDesktop));
        let s = status(Some("orbstack"), &["OrbStack", "Docker Desktop"]);
        assert_eq!(engine_app(&s), Some(EngineApp::OrbStack));
    }

    #[test]
    fn engine_app_falls_back_to_installed() {
        let s = status(Some("default"), &["Docker Engine"]);
        assert_eq!(engine_app(&s), Some(EngineApp::DockerEngine));
        let s = status(Some("orbstack"), &["Colima"]);
        assert_eq!(
            engine_app(&s),
            Some(EngineApp::Colima),
            "context app not installed"
        );
        assert_eq!(engine_app(&status(None, &["WSL"])), None);
    }

    #[test]
    fn engine_check_offers_fix_only_when_possible() {
        let c = check_engine(&status(None, &["OrbStack"]));
        assert_eq!(c.level, Level::Problem);
        assert_eq!(c.fix, Some(FixId::StartEngine));
        assert_eq!(c.fix_label.as_deref(), Some("Start OrbStack"));
        // With nothing installed: apt-based Linux installs Docker Engine,
        // Windows sets up the built-in engine, macOS has no button yet.
        let expected = if cfg!(target_os = "linux") && paths::find_executable("apt-get").is_some() {
            Some(FixId::InstallDockerEngine)
        } else if crate::recommend::built_in_available(std::env::consts::OS) {
            Some(FixId::InstallBuiltInEngine)
        } else {
            None
        };
        assert_eq!(check_engine(&status(None, &[])).fix, expected);
    }

    #[test]
    fn built_in_engine_waits_for_windows_settings() {
        let engine = || {
            Check::new("engine", "Docker", Level::Problem, "Not installed.")
                .with_fix(FixId::InstallBuiltInEngine, "Set up the built-in engine")
        };
        let mut checks = vec![
            Check::new(
                "system-wsl",
                "Windows settings",
                Level::Problem,
                "WSL is off.",
            ),
            engine(),
        ];
        wait_for_system(&mut checks);
        assert_eq!(checks[1].fix, None);
        assert!(checks[1].detail.contains("Windows settings above first"));
        let mut checks = vec![engine()];
        wait_for_system(&mut checks);
        assert_eq!(checks[0].fix, Some(FixId::InstallBuiltInEngine));
    }

    #[test]
    fn port_owners() {
        assert!(matches!(
            classify(Some("com.docker.backend")),
            PortUse::Docker(_)
        ));
        assert!(matches!(
            classify(Some("OrbStack Helper")),
            PortUse::Docker(_)
        ));
        assert!(matches!(classify(Some("wslrelay.exe")), PortUse::Docker(_)));
        assert_eq!(
            classify(Some("httpd")),
            PortUse::Other(Some("httpd".into()))
        );
        assert_eq!(classify(None), PortUse::Other(None));

        let c = port_check("port-http", "Web port", 80, classify(Some("nginx")));
        assert_eq!(c.level, Level::Problem);
        assert!(c.detail.contains("\"nginx\""));
        assert_eq!(c.fix, Some(FixId::UseOtherPorts));
        assert_eq!(port_check("p", "t", 80, PortUse::Free).level, Level::Ok);
    }

    #[test]
    fn parse_lsof_and_netstat() {
        assert_eq!(
            parse_lsof("p123\ncnginx\np456\nchttpd\n"),
            Some("nginx".into())
        );
        assert_eq!(parse_lsof(""), None);
        let netstat = "\nActive Connections\n\n  Proto  Local Address          Foreign Address        State           PID\n  TCP    0.0.0.0:135            0.0.0.0:0              LISTENING       1000\n  TCP    0.0.0.0:80             0.0.0.0:0              LISTENING       4\n  TCP    127.0.0.1:8080         0.0.0.0:0              LISTENING       77\n";
        assert_eq!(parse_netstat_pid(netstat, 80), Some(4));
        assert_eq!(parse_netstat_pid(netstat, 443), None);
        assert_eq!(parse_netstat_pid(netstat, 8080), Some(77));
    }

    #[test]
    fn router_ports_detected() {
        let ports = "0.0.0.0:80->80/tcp, :::80->80/tcp, 0.0.0.0:443->443/tcp";
        assert!(router_has_port(ports, 80));
        assert!(router_has_port(ports, 443));
        assert!(!router_has_port(ports, 8080));
        assert!(!router_has_port("", 80));
    }

    #[test]
    fn configured_router_ports() {
        assert_eq!(configured_ports(""), (80, 443));
        let cfg =
            "# router_http_port: \"80\"\nrouter_http_port: \"8080\"\nrouter_https_port: \"8443\"\n";
        assert_eq!(configured_ports(cfg), (8080, 8443));
        assert_eq!(configured_ports("router_http_port: 8000\n"), (8000, 443));
        assert_eq!(
            port_check("p", "t", 8080, PortUse::Other(None)).fix,
            None,
            "no second move"
        );
    }

    #[test]
    fn docker_engine_script_is_fixed_and_safe() {
        let s = docker_engine_script("alex");
        assert!(s.starts_with("set -e"));
        assert!(s.contains("apt-get install -y docker.io"));
        assert!(s.ends_with("usermod -aG docker alex"));
        assert!(!s.contains('`') && !s.contains("$("));
    }

    #[test]
    fn sandbox_problems() {
        let dir = std::path::PathBuf::from("/tmp/portside-sbx/ddev");
        let ok = serde_json::json!({"global-ddev-dir": "/tmp/portside-sbx/ddev"});
        assert_eq!(sandbox_problem("v1.25.6", &ok, &dir), None);
        let old = sandbox_problem("v1.24.0", &ok, &dir).unwrap();
        assert!(old.contains("1.25.3"));
        let shared = serde_json::json!({"global-ddev-dir": "~/.ddev"});
        let wrong = sandbox_problem("v1.25.6", &shared, &dir).unwrap();
        assert!(wrong.contains("isn't working"));
    }

    #[test]
    fn disk_thresholds() {
        assert_eq!(disk_level(2), Level::Problem);
        assert_eq!(disk_level(10), Level::Warning);
        assert_eq!(disk_level(100), Level::Ok);
    }

    #[test]
    fn competing_containers_are_named() {
        let ps = "ddev-router\t0.0.0.0:80->80/tcp, 0.0.0.0:443->443/tcp\ntraefik\t0.0.0.0:8080->80/tcp, [::]:443->443/tcp\nweb\t127.0.0.1:180->80/tcp\n";
        assert_eq!(container_on_port(ps, 443).as_deref(), Some("traefik"));
        assert_eq!(container_on_port(ps, 8080).as_deref(), Some("traefik"));
        assert_eq!(container_on_port(ps, 80), None);
        assert_eq!(container_on_port("", 80), None);
    }

    #[test]
    fn fix_ids_serialise_kebab_case() {
        assert_eq!(
            serde_json::to_string(&FixId::StartEngine).unwrap(),
            "\"start-engine\""
        );
        assert_eq!(
            serde_json::to_string(&FixId::UseOtherPorts).unwrap(),
            "\"use-other-ports\""
        );
    }
}
