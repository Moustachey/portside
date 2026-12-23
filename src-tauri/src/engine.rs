//! Detecting the container engine (Docker provider) DDEV will use.
//!
//! Stage 0 only *detects and reports*. Installing/managing engines (built-in
//! Lima/WSL engine, OrbStack, Docker Desktop, docker-ce) comes in Stage 1.

use serde::Serialize;
use std::path::Path;

use crate::paths;
use crate::process;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    /// Path to the `docker` CLI, if found.
    pub docker_cli: Option<String>,
    /// True when the Docker daemon answered.
    pub running: bool,
    /// Server version reported by the daemon.
    pub server_version: Option<String>,
    /// Active Docker context (e.g. "orbstack", "desktop-linux", "colima").
    pub context: Option<String>,
    /// Container apps found on this computer (installed, not necessarily running).
    pub providers_installed: Vec<String>,
    /// Short human-readable problem description, if any.
    pub problem: Option<String>,
}

/// Name shown for Portside's own engine.
pub const BUILT_IN: &str = "Portside built-in engine";

pub async fn status() -> EngineStatus {
    let providers_installed = installed_providers();
    if crate::wsl::active() {
        crate::wsl::start_keepalive();
        let version = crate::wsl::docker_version().await;
        return EngineStatus {
            docker_cli: Some(format!("{} (inside {})", "docker", crate::wsl::DISTRO)),
            running: version.is_some(),
            server_version: version.clone(),
            context: Some("portside".into()),
            providers_installed: vec![BUILT_IN.into()],
            problem: version
                .is_none()
                .then(|| "Portside's built-in engine is starting. Give it a moment.".into()),
        };
    }
    if crate::lima::active() {
        // The Docker socket answers once the virtual machine is up.
        let running = crate::lima::socket().exists();
        let version = match paths::find_executable("docker") {
            Some(docker) if running => {
                process::capture(&docker, &["info", "--format", "{{.ServerVersion}}"])
                    .await
                    .ok()
                    .filter(|o| o.success)
                    .map(|o| o.stdout.trim().to_string())
            }
            _ => None,
        };
        return EngineStatus {
            docker_cli: paths::find_executable("docker").map(|p| p.display().to_string()),
            running,
            server_version: version.or_else(|| running.then(|| "built-in".into())),
            context: Some("portside".into()),
            providers_installed: vec![BUILT_IN.into()],
            problem: (!running)
                .then(|| "Portside's built-in engine is starting. Give it a moment.".into()),
        };
    }
    let Some(docker) = paths::find_executable("docker") else {
        return EngineStatus {
            docker_cli: None,
            running: false,
            server_version: None,
            context: None,
            providers_installed,
            problem: Some("Docker isn't installed, or Portside can't find it.".into()),
        };
    };

    let context = match process::capture(&docker, &["context", "show"]).await {
        Ok(out) if out.success => Some(out.stdout.trim().to_string()).filter(|s| !s.is_empty()),
        _ => None,
    };

    let (running, server_version, problem) =
        match process::capture(&docker, &["version", "--format", "{{.Server.Version}}"]).await {
            Ok(out) if out.success && !out.stdout.trim().is_empty() => {
                (true, Some(out.stdout.trim().to_string()), None)
            }
            Ok(out) => (false, None, Some(summarise_docker_error(&out.stderr))),
            Err(e) => (false, None, Some(e.to_string())),
        };

    EngineStatus {
        docker_cli: Some(docker.display().to_string()),
        running,
        server_version,
        context,
        providers_installed,
        problem,
    }
}

/// Turn Docker's error text into something a human can act on.
fn summarise_docker_error(stderr: &str) -> String {
    let s = stderr.to_lowercase();
    if s.contains("cannot connect to the docker daemon")
        || s.contains("is the docker daemon running")
        || s.contains("error during connect")
        || s.contains("failed to connect to the docker api")
    {
        "Docker is installed but isn't running.".into()
    } else if s.contains("permission denied") {
        "Portside doesn't have permission to use Docker. On Linux, add your user to the \"docker\" group and log in again.".into()
    } else {
        stderr
            .lines()
            .next()
            .unwrap_or("Docker didn't respond.")
            .trim()
            .to_string()
    }
}

pub fn installed_providers() -> Vec<String> {
    let mut found = Vec::new();

    #[cfg(target_os = "macos")]
    {
        let apps = [
            ("/Applications/OrbStack.app", "OrbStack"),
            ("/Applications/Docker.app", "Docker Desktop"),
            ("/Applications/Rancher Desktop.app", "Rancher Desktop"),
            ("/Applications/Podman Desktop.app", "Podman Desktop"),
        ];
        for (path, name) in apps {
            if Path::new(path).exists() {
                found.push(name.to_string());
            }
        }
        if paths::find_executable("colima").is_some() {
            found.push("Colima".into());
        }
        if paths::find_executable("limactl").is_some() {
            found.push("Lima".into());
        }
    }

    #[cfg(windows)]
    {
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            if Path::new(&pf)
                .join("Docker")
                .join("Docker")
                .join("Docker Desktop.exe")
                .exists()
            {
                found.push("Docker Desktop".into());
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            if Path::new(&local)
                .join("Programs")
                .join("Rancher Desktop")
                .exists()
            {
                found.push("Rancher Desktop".into());
            }
        }
        // WSL isn't listed: wsl.exe exists on every Windows 11 even when WSL
        // is off, and it isn't a Docker app. The Windows settings check
        // covers it.
    }

    #[cfg(target_os = "linux")]
    {
        if paths::find_executable("dockerd").is_some() {
            found.push("Docker Engine".into());
        }
        if paths::find_executable("podman").is_some() {
            found.push("Podman".into());
        }
        if Path::new("/opt/rancher-desktop").exists() {
            found.push("Rancher Desktop".into());
        }
    }

    let _ = Path::new(""); // keep `Path` used on every platform
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explains_daemon_not_running() {
        let msg = summarise_docker_error(
            "Cannot connect to the Docker daemon at unix:///var/run/docker.sock. Is the docker daemon running?",
        );
        assert!(msg.contains("isn't running"));
        let msg = summarise_docker_error(
            "failed to connect to the docker API at unix:///var/run/docker.sock; check if the path is correct and if the daemon is running",
        );
        assert!(msg.contains("isn't running"));
    }
}
