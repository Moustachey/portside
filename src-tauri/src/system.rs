//! Operating system settings that Docker engines need.
//!
//! These checks catch the problems that stop a container engine from
//! running at all, before the person gets as far as installing one:
//! virtualisation switched off, Windows features missing, a macOS virtual
//! machine, or a Linux account that isn't allowed to use Docker. Each check
//! says what to do in plain steps, with a fix button where the OS allows it.

#[cfg_attr(target_os = "macos", allow(unused_imports))]
use crate::doctor::{Check, FixId, Level};
#[allow(unused_imports)]
use crate::{paths, process};

/// What `wsl --status` tells us on Windows.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, PartialEq, Eq)]
pub enum WslState {
    Ready,
    /// WSL itself isn't installed.
    NotInstalled,
    /// The Virtual Machine Platform feature is off, or virtualisation is
    /// off (Windows reports both with the same message).
    NeedsVirtualisation,
    Unknown,
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn parse_wsl_status(text: &str) -> WslState {
    let t = text.to_lowercase();
    if t.contains("virtual machine platform")
        || t.contains("enable virtualization")
        || t.contains("virtualization is enabled in the bios")
        || t.contains("0x80370102")
    {
        WslState::NeedsVirtualisation
    } else if t.contains("not installed")
        || t.contains("wsl.exe --install")
        || t.contains("wsl --install")
    {
        WslState::NotInstalled
    } else if t.contains("default version")
        || t.contains("default distribution")
        || t.contains("wsl version")
    {
        WslState::Ready
    } else {
        WslState::Unknown
    }
}

/// Is this a virtual machine? Matches the model names VM apps report.
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub fn looks_like_vm(model: &str) -> bool {
    let m = model.to_lowercase();
    [
        "parallels",
        "vmware",
        "virtualbox",
        "virtual machine",
        "qemu",
        "kvm",
        "virtualmac",
        "hyper-v",
        "utm",
    ]
    .iter()
    .any(|v| m.contains(v))
}

/// Steps to turn on virtualisation, worded for a real computer or a VM.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn virtualisation_steps(in_vm: bool) -> Vec<String> {
    if in_vm {
        vec![
            "Shut down this virtual machine (a full shut down, not suspend).".into(),
            "In your virtual machine app's settings for it, turn on nested virtualisation. In Parallels Desktop: Configuration > Hardware > CPU & Memory > Advanced, set Hypervisor to Parallels and tick \"Enable nested virtualization\".".into(),
            "Start the virtual machine again and open Portside.".into(),
        ]
    } else {
        vec![
            "Restart the computer and open its firmware settings (often by pressing F2, F10, Del or Esc while it starts).".into(),
            "Turn on the setting called Intel VT-x, Intel Virtualization Technology, AMD-V or SVM Mode.".into(),
            "Save, restart, and open Portside again.".into(),
        ]
    }
}

/// Is `group` in the output of `id -nG`?
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn in_group(id_output: &str, group: &str) -> bool {
    id_output.split_whitespace().any(|g| g == group)
}

/// Run every system check for this OS. `engine_running` skips checks that
/// can't matter because an engine already works.
pub async fn checks(engine_running: bool) -> Vec<Check> {
    let mut out = Vec::new();
    if engine_running {
        return out;
    }
    #[cfg(windows)]
    out.extend(windows().await);
    #[cfg(target_os = "macos")]
    out.extend(macos().await);
    #[cfg(target_os = "linux")]
    out.extend(linux().await);
    out
}

#[cfg(windows)]
async fn windows() -> Vec<Check> {
    use std::path::PathBuf;
    let title = "Windows settings";
    let wsl = PathBuf::from(r"C:\Windows\System32\wsl.exe");
    let status = if wsl.exists() {
        match process::capture(&wsl, &["--status"]).await {
            Ok(o) => {
                let text = format!("{}\n{}", o.stdout, o.stderr);
                log::debug!(
                    "wsl --status: {}",
                    text.split_whitespace().collect::<Vec<_>>().join(" ")
                );
                parse_wsl_status(&text)
            }
            Err(e) => {
                log::debug!("wsl --status failed: {e}");
                WslState::Unknown
            }
        }
    } else {
        WslState::NotInstalled
    };
    let in_vm = {
        let ps = PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
        process::capture(
            &ps,
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$c = Get-CimInstance Win32_ComputerSystem; \"$($c.Manufacturer) $($c.Model)\"",
            ],
        )
        .await
        .map(|o| looks_like_vm(&o.stdout))
        .unwrap_or(false)
    };
    match status {
        WslState::Ready | WslState::Unknown => vec![],
        WslState::NotInstalled => vec![Check::new(
            "system-wsl",
            title,
            Level::Problem,
            "Docker on Windows needs the Windows Subsystem for Linux (WSL), which isn't turned on yet. Portside can turn it on; Windows asks for permission and then needs a restart.",
        )
        .with_fix(FixId::EnableWsl, "Turn on WSL")],
        WslState::NeedsVirtualisation => {
            let mut steps = vec![
                "Press \"Turn on WSL\" below and allow the change when Windows asks, then restart.".to_string(),
            ];
            steps.push(if in_vm {
                "If Docker still can't start after the restart, this virtual machine needs nested virtualisation:".into()
            } else {
                "If Docker still can't start after the restart, virtualisation is switched off in this computer's firmware:".into()
            });
            steps.extend(virtualisation_steps(in_vm));
            vec![Check::new(
                "system-virtualisation",
                title,
                Level::Problem,
                if in_vm {
                    "Docker needs virtualisation, which isn't available in this virtual machine yet."
                } else {
                    "Docker needs Windows' Virtual Machine Platform and virtualisation, and one of them is off."
                },
            )
            .with_fix(FixId::EnableWsl, "Turn on WSL")
            .with_steps(steps)]
        }
    }
}

#[cfg(target_os = "macos")]
async fn macos() -> Vec<Check> {
    use std::path::PathBuf;
    let sysctl = PathBuf::from("/usr/sbin/sysctl");
    let read = |key: &'static str| {
        let sysctl = sysctl.clone();
        async move {
            process::capture(&sysctl, &["-n", key])
                .await
                .map(|o| o.stdout.trim().to_string())
                .unwrap_or_default()
        }
    };
    let hv_support = read("kern.hv_support").await;
    let vmm_present = read("kern.hv_vmm_present").await;
    let model = read("hw.model").await;
    let in_vm = vmm_present == "1" || looks_like_vm(&model);
    if hv_support == "1" {
        return vec![];
    }
    let check = if in_vm {
        Check::new(
            "system-virtualisation",
            "macOS settings",
            Level::Problem,
            "This Mac is a virtual machine, and macOS virtual machines can't run Docker engines. Run Portside on a real Mac to run sites. Everything else in Portside still works here.",
        )
    } else {
        Check::new(
            "system-virtualisation",
            "macOS settings",
            Level::Problem,
            "This Mac doesn't offer the virtualisation that Docker engines need. Check for a macOS update, then restart.",
        )
    };
    vec![check]
}

#[cfg(target_os = "linux")]
async fn linux() -> Vec<Check> {
    let mut out = Vec::new();
    // Only matters when Docker Engine is installed: Docker Desktop and
    // rootless setups don't use the docker group.
    if paths::find_executable("dockerd").is_none() {
        return out;
    }
    if let Some(id) = paths::find_executable("id") {
        if let Ok(o) = process::capture(&id, &["-nG"]).await {
            let rootless = std::env::var_os("DOCKER_HOST").is_some();
            if o.success && !rootless && !in_group(&o.stdout, "docker") {
                out.push(
                    Check::new(
                        "system-docker-group",
                        "Linux settings",
                        Level::Problem,
                        "Your account isn't allowed to use Docker yet. Portside can add you to the \"docker\" group (it asks for your password).",
                    )
                    .with_fix(FixId::JoinDockerGroup, "Allow my account")
                    .with_steps(vec![
                        "Press \"Allow my account\" and enter your password.".into(),
                        "Log out and back in (or restart) so the change takes effect.".into(),
                    ]),
                );
            }
        }
    }
    if let Some(systemctl) = paths::find_executable("systemctl") {
        if let Ok(o) = process::capture(&systemctl, &["is-enabled", "docker"]).await {
            if o.stdout.trim() == "disabled" {
                out.push(
                    Check::new(
                        "system-docker-service",
                        "Linux settings",
                        Level::Warning,
                        "Docker doesn't start by itself when the computer starts. Portside can switch that on (it asks for your password).",
                    )
                    .with_fix(FixId::EnableDockerService, "Start Docker automatically"),
                );
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_status_text() {
        assert_eq!(
            parse_wsl_status("Default Version: 2\nWSL version: 2.3.26.0"),
            WslState::Ready
        );
        assert_eq!(
            parse_wsl_status("The Windows Subsystem for Linux is not installed. You can install by running 'wsl.exe --install'."),
            WslState::NotInstalled
        );
        assert_eq!(
            parse_wsl_status("WSL2 is not supported with your current machine configuration.\nPlease enable the \"Virtual Machine Platform\" optional component and ensure virtualization is enabled in the BIOS.\nError code: Wsl/Service/CreateInstance/CreateVm/HCS/0x80370102"),
            WslState::NeedsVirtualisation
        );
        assert_eq!(parse_wsl_status(""), WslState::Unknown);
    }

    #[test]
    fn vm_detection() {
        for m in [
            "Parallels Software International Inc. Parallels Virtual Platform",
            "VMware, Inc. VMware7,1",
            "innotek GmbH VirtualBox",
            "Microsoft Corporation Virtual Machine",
            "VirtualMac2,1",
            "QEMU Standard PC",
        ] {
            assert!(looks_like_vm(m), "{m}");
        }
        for m in ["Dell Inc. XPS 15 9530", "MacBookPro16,1", "LENOVO 20XW"] {
            assert!(!looks_like_vm(m), "{m}");
        }
    }

    #[test]
    fn steps_differ_for_vms() {
        assert!(virtualisation_steps(true)
            .iter()
            .any(|s| s.contains("nested")));
        assert!(virtualisation_steps(false)
            .iter()
            .any(|s| s.contains("VT-x")));
    }

    #[test]
    fn group_membership() {
        assert!(in_group("alex adm sudo docker", "docker"));
        assert!(!in_group("alex adm sudo dockerish", "docker"));
        assert!(!in_group("", "docker"));
    }

    #[tokio::test]
    async fn nothing_to_check_when_engine_runs() {
        assert!(checks(true).await.is_empty());
    }
}
