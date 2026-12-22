//! Engine recommendation rules.
//!
//! This is a pure function on purpose: detection lives in `engine.rs`, and
//! the rules here can be tested on every OS without touching the machine.
//! First matching rule wins. Portside never suggests installing a second
//! engine on top of one that already works.

use serde::{Deserialize, Serialize};

/// What the person will use Portside for. Changes the licence advice only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Usage {
    Personal,
    Work,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Choice {
    /// Keep the Docker provider that is already installed.
    UseExisting,
    /// Portside's own open-source engine (Lima on macOS, WSL2 on Windows).
    /// Not offered until `BUILT_IN_AVAILABLE` is true.
    BuiltIn,
    OrbStack,
    DockerDesktop,
    /// Free and open source on macOS and Windows.
    RancherDesktop,
    /// docker-ce from the system package manager.
    DockerEngine,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineOption {
    pub choice: Choice,
    pub label: String,
    /// One line shown under the option, e.g. a licence cost.
    pub note: String,
    /// The maker's own download page, opened in the browser.
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Recommendation {
    pub choice: Choice,
    pub label: String,
    /// One plain-English line saying why.
    pub reason: String,
    /// Setup note for the recommended choice.
    pub note: String,
    /// Download page for the recommended choice, when it needs installing.
    pub url: Option<String>,
    /// The other sensible options on this OS, recommended one excluded.
    pub alternatives: Vec<EngineOption>,
    pub warnings: Vec<String>,
}

/// Everything the rules need. Built from `engine::status()` plus a few
/// hardware facts.
#[derive(Debug, Clone, Default)]
pub struct Inputs {
    /// "macos", "windows" or "linux".
    pub os: String,
    /// Names from `engine::installed_providers()`.
    pub providers: Vec<String>,
    pub engine_running: bool,
    /// Active Docker context, if any.
    pub context: Option<String>,
    pub ram_gb: Option<u64>,
    pub usage: Usage,
}

const LOW_RAM_GB: u64 = 8;
/// Where Portside's own engine is ready: Windows (Docker Engine in WSL).
/// macOS (Lima) follows.
pub fn built_in_available(os: &str) -> bool {
    os == "windows"
}
/// Detected names that are not Docker providers on their own.
const NOT_PROVIDERS: &[&str] = &["WSL"];

fn label(choice: Choice) -> &'static str {
    match choice {
        Choice::UseExisting => "Use what I already have",
        Choice::BuiltIn => "Built-in engine",
        Choice::OrbStack => "OrbStack",
        Choice::DockerDesktop => "Docker Desktop",
        Choice::RancherDesktop => "Rancher Desktop",
        Choice::DockerEngine => "Docker Engine (docker-ce)",
    }
}

fn url(choice: Choice) -> Option<&'static str> {
    match choice {
        Choice::OrbStack => Some("https://orbstack.dev/download"),
        Choice::DockerDesktop => Some("https://www.docker.com/products/docker-desktop/"),
        Choice::RancherDesktop => Some("https://rancherdesktop.io/"),
        Choice::DockerEngine => Some("https://docs.docker.com/engine/install/"),
        Choice::UseExisting | Choice::BuiltIn => None,
    }
}

fn note(choice: Choice) -> &'static str {
    match choice {
        Choice::UseExisting => "Keeps your current setup. Nothing new is installed.",
        Choice::BuiltIn => "Docker Engine in a small Linux system that Portside sets up and runs. No extra app, free for any use.",
        Choice::OrbStack => "Fastest on macOS. Free for personal use, paid for business use.",
        Choice::DockerDesktop => {
            "Free for personal use and small businesses (under 250 staff and US$10M revenue)."
        }
        Choice::RancherDesktop => {
            "Free and open source for any use. During its setup, choose the \"dockerd (moby)\" engine."
        }
        Choice::DockerEngine => "Open source. Installed with your system package manager.",
    }
}

/// Options that make sense on each OS, in display order.
fn options_for(os: &str) -> &'static [Choice] {
    match os {
        "macos" => &[
            Choice::BuiltIn,
            Choice::OrbStack,
            Choice::RancherDesktop,
            Choice::DockerDesktop,
        ],
        "windows" => &[
            Choice::BuiltIn,
            Choice::DockerDesktop,
            Choice::RancherDesktop,
        ],
        // Docker Desktop for Linux is not usable with DDEV, so it is hidden.
        _ => &[Choice::DockerEngine],
    }
}

/// Map a detected provider name to the option that would install it.
fn as_choice(provider: &str) -> Option<Choice> {
    match provider {
        "OrbStack" => Some(Choice::OrbStack),
        "Docker Desktop" => Some(Choice::DockerDesktop),
        "Rancher Desktop" => Some(Choice::RancherDesktop),
        "Docker Engine" => Some(Choice::DockerEngine),
        _ => None,
    }
}

pub fn recommend(input: &Inputs) -> Recommendation {
    let providers: Vec<&str> = input
        .providers
        .iter()
        .map(String::as_str)
        .filter(|p| !NOT_PROVIDERS.contains(p))
        .collect();

    let mut warnings = Vec::new();
    if let Some(ram) = input.ram_gb {
        if ram < LOW_RAM_GB {
            warnings.push(format!(
                "This computer has {ram} GB of memory. Sites will run, but keep only one or two going at a time."
            ));
        }
    }

    let (choice, reason) = if input.engine_running || !providers.is_empty() {
        // Rule 1: something is already installed. Never add a second engine.
        let name = providers
            .first()
            .map(|s| s.to_string())
            .or_else(|| input.context.clone())
            .unwrap_or_else(|| "Docker".to_string());
        let reason = if input.engine_running {
            format!("{name} is installed and running, so there's nothing new to install.")
        } else {
            format!("{name} is installed. Start it and Portside will use it.")
        };
        if providers.len() > 1 {
            warnings.push(format!(
                "More than one engine is installed ({}). DDEV uses whichever one is running.",
                providers.join(", ")
            ));
        }
        (Choice::UseExisting, reason)
    } else {
        match (input.os.as_str(), input.usage) {
            ("macos", Usage::Personal) => (
                Choice::OrbStack,
                "OrbStack is the fastest engine on macOS and free for personal use.".to_string(),
            ),
            (os, _) if built_in_available(os) => (
                Choice::BuiltIn,
                "The built-in engine is the lightest option: no extra app, free for any use, and Portside sets it up for you.".to_string(),
            ),
            ("macos", _) => (
                Choice::RancherDesktop,
                "Rancher Desktop is free and open source for any use, including work.".to_string(),
            ),
            ("windows", Usage::Personal) => (
                Choice::DockerDesktop,
                "Docker Desktop is the easiest setup on Windows and free for personal use."
                    .to_string(),
            ),
            ("windows", _) => (
                Choice::RancherDesktop,
                "Rancher Desktop is free and open source for any use, including work.".to_string(),
            ),
            _ => (
                Choice::DockerEngine,
                "Docker Engine is the standard, open-source choice on Linux.".to_string(),
            ),
        }
    };

    // Don't offer to install what is already there.
    let installed: Vec<Choice> = providers.iter().filter_map(|p| as_choice(p)).collect();
    let alternatives = options_for(&input.os)
        .iter()
        .copied()
        .filter(|c| *c != choice && !installed.contains(c))
        .filter(|c| *c != Choice::BuiltIn || built_in_available(&input.os))
        .map(|c| EngineOption {
            choice: c,
            label: label(c).to_string(),
            note: note(c).to_string(),
            url: url(c).map(str::to_string),
        })
        .collect();

    Recommendation {
        choice,
        label: label(choice).to_string(),
        reason,
        note: note(choice).to_string(),
        url: url(choice).map(str::to_string),
        alternatives,
        warnings,
    }
}

/// Total memory in whole GB, if it can be read cheaply. `None` is fine:
/// the low-memory warning is skipped.
pub fn total_ram_gb() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let kb: u64 = text
            .lines()
            .find(|l| l.starts_with("MemTotal:"))?
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()?;
        Some((kb + 512 * 1024) / (1024 * 1024))
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("/usr/sbin/sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()?;
        let bytes: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
        Some((bytes + (1 << 29)) >> 30)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(os: &str) -> Inputs {
        Inputs {
            os: os.into(),
            ram_gb: Some(16),
            ..Default::default()
        }
    }

    #[test]
    fn existing_running_engine_wins_everywhere() {
        for os in ["macos", "windows", "linux"] {
            let mut i = input(os);
            i.providers = vec!["OrbStack".into()];
            i.engine_running = true;
            let r = recommend(&i);
            assert_eq!(r.choice, Choice::UseExisting, "{os}");
            assert!(r.reason.contains("OrbStack"));
        }
    }

    #[test]
    fn installed_but_stopped_still_uses_existing() {
        let mut i = input("windows");
        i.providers = vec!["Docker Desktop".into(), "WSL".into()];
        let r = recommend(&i);
        assert_eq!(r.choice, Choice::UseExisting);
        assert!(r.reason.contains("Start it"));
        assert!(r.warnings.is_empty(), "WSL is not a second engine");
    }

    #[test]
    fn running_engine_with_unknown_provider_uses_context_name() {
        let mut i = input("linux");
        i.engine_running = true;
        i.context = Some("remote-box".into());
        let r = recommend(&i);
        assert_eq!(r.choice, Choice::UseExisting);
        assert!(r.reason.contains("remote-box"));
    }

    #[test]
    fn wsl_alone_is_not_a_provider() {
        let mut i = input("windows");
        i.providers = vec!["WSL".into()];
        assert_eq!(recommend(&i).choice, Choice::BuiltIn);
    }

    #[test]
    fn macos_depends_on_usage() {
        let mut i = input("macos");
        i.usage = Usage::Personal;
        assert_eq!(recommend(&i).choice, Choice::OrbStack);
        i.usage = Usage::Work;
        assert_eq!(recommend(&i).choice, Choice::RancherDesktop);
        i.usage = Usage::Unknown;
        assert_eq!(recommend(&i).choice, Choice::RancherDesktop);
    }

    #[test]
    fn windows_recommends_built_in_with_apps_as_options() {
        let mut i = input("windows");
        i.usage = Usage::Personal;
        let r = recommend(&i);
        assert_eq!(r.choice, Choice::BuiltIn);
        let alts: Vec<Choice> = r.alternatives.iter().map(|a| a.choice).collect();
        assert_eq!(alts, vec![Choice::DockerDesktop, Choice::RancherDesktop]);
        i.usage = Usage::Work;
        assert_eq!(recommend(&i).choice, Choice::BuiltIn);
    }

    #[test]
    fn built_in_only_where_ready_and_every_app_has_a_link() {
        for os in ["macos", "windows", "linux"] {
            for usage in [Usage::Personal, Usage::Work, Usage::Unknown] {
                let mut i = input(os);
                i.usage = usage;
                let r = recommend(&i);
                if os == "windows" {
                    assert_eq!(r.choice, Choice::BuiltIn, "lightest option on Windows");
                } else {
                    assert_ne!(r.choice, Choice::BuiltIn);
                    assert!(
                        r.url.is_some(),
                        "{os}: recommendation needs a download link"
                    );
                }
                assert!(r
                    .alternatives
                    .iter()
                    .all(|a| a.choice == Choice::BuiltIn || a.url.is_some()));
                assert!(r.alternatives.iter().all(|a| a.choice != Choice::BuiltIn));
            }
        }
    }

    #[test]
    fn linux_never_offers_docker_desktop() {
        let r = recommend(&input("linux"));
        assert_eq!(r.choice, Choice::DockerEngine);
        assert!(r
            .alternatives
            .iter()
            .all(|a| a.choice != Choice::DockerDesktop));
    }

    #[test]
    fn alternatives_exclude_the_recommendation() {
        let r = recommend(&input("macos"));
        assert!(r.alternatives.iter().all(|a| a.choice != r.choice));
        assert_eq!(r.alternatives.len(), 2, "OrbStack and Docker Desktop");
    }

    #[test]
    fn installed_engine_is_not_offered_again() {
        let mut i = input("linux");
        i.providers = vec!["Docker Engine".into()];
        let r = recommend(&i);
        assert_eq!(r.choice, Choice::UseExisting);
        assert!(r.alternatives.is_empty());

        let mut i = input("macos");
        i.providers = vec!["OrbStack".into()];
        let r = recommend(&i);
        assert!(r.alternatives.iter().all(|a| a.choice != Choice::OrbStack));
        assert_eq!(
            r.alternatives.len(),
            2,
            "Rancher Desktop and Docker Desktop remain"
        );
    }

    #[test]
    fn multiple_engines_warn() {
        let mut i = input("macos");
        i.providers = vec!["OrbStack".into(), "Docker Desktop".into()];
        let r = recommend(&i);
        assert!(r.warnings.iter().any(|w| w.contains("More than one")));
    }

    #[test]
    fn low_ram_warns() {
        let mut i = input("windows");
        i.ram_gb = Some(4);
        assert!(recommend(&i).warnings.iter().any(|w| w.contains("4 GB")));
        i.ram_gb = None;
        assert!(recommend(&i).warnings.is_empty());
    }
}
