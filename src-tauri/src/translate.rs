//! Plain-English translations for known DDEV and Docker errors.
//!
//! When a job fails, its output is matched against these patterns, first
//! match wins. Each translation says what went wrong in everyday words and,
//! where Portside can help, names a fix the UI turns into a button. People
//! should never need the raw output to know what to do next.

use serde::Serialize;

use crate::doctor::FixId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Explanation {
    /// Short headline, e.g. "Docker isn't running".
    pub title: String,
    /// One or two sentences on what happened and what to do.
    pub detail: String,
    /// A fix Portside can run for the person, if any.
    pub fix: Option<FixId>,
}

struct Rule {
    /// All lower case. Any one of these matching selects the rule.
    patterns: &'static [&'static str],
    title: &'static str,
    detail: &'static str,
    fix: Option<FixId>,
}

const RULES: &[Rule] = &[
    Rule {
        patterns: &[
            "ddev is not intended to be run by root",
            "ddev is not intended to be run as root",
            "should not be run as root",
        ],
        title: "Portside is running as an administrator",
        detail: "DDEV won't run with administrator rights. Quit Portside and open it again normally.",
        fix: None,
    },
    Rule {
        patterns: &[
            "cannot connect to the docker daemon",
            "is the docker daemon running",
            "failed to connect to the docker api",
            "error during connect",
            "docker is not running",
            "unable to get docker version",
        ],
        title: "Docker isn't running",
        detail: "Your sites run inside Docker, and it's switched off. Portside can start it for you.",
        fix: Some(FixId::StartEngine),
    },
    Rule {
        patterns: &["permission denied while trying to connect to the docker"],
        title: "Portside isn't allowed to use Docker",
        detail: "Your account needs to be in the \"docker\" group. Health can add it for you.",
        fix: Some(FixId::OpenHealth),
    },
    Rule {
        patterns: &["no space left on device", "not enough disk space", "disk is full"],
        title: "Your disk is full",
        detail: "There isn't enough free space to start the site. Free up a few gigabytes and try again.",
        fix: Some(FixId::OpenHealth),
    },
    Rule {
        patterns: &[
            "port 80 is busy",
            "port 443 is busy",
            "unable to listen on required ports",
            "ports are already in use",
            "port is already allocated",
            "address already in use",
            "bind: an attempt was made to access a socket",
        ],
        title: "Another app is using the web ports",
        detail: "Something else on this computer is using port 80 or 443, which your sites need. Health shows which app it is and how to fix it.",
        fix: Some(FixId::OpenHealth),
    },
    Rule {
        patterns: &[
            "toomanyrequests",
            "you have reached your pull rate limit",
        ],
        title: "Docker Hub download limit reached",
        detail: "Docker Hub limits how many downloads you can make. Wait a while, or sign in to Docker Hub in your Docker app, then try again.",
        fix: None,
    },
    Rule {
        patterns: &[
            "tls handshake timeout",
            "i/o timeout",
            "net/http: request canceled",
            "temporary failure in name resolution",
            "no such host",
            "connection refused while pulling",
            "error pulling image",
            "failed to pull",
            "unable to pull",
            "failed to resolve reference",
        ],
        title: "Couldn't download what the site needs",
        detail: "Portside couldn't reach the internet to download the site's software. Check your connection (and any VPN), then try again.",
        fix: Some(FixId::Retry),
    },
    Rule {
        patterns: &[
            "context deadline exceeded",
            "health check timed out",
            "failed to become ready",
            "timed out waiting for",
            "container failed to become healthy",
        ],
        title: "The site took too long to start",
        detail: "This usually happens the first time a site starts, or when the computer is busy. Try again.",
        fix: Some(FixId::Retry),
    },
    Rule {
        patterns: &["mutagen"],
        title: "File syncing had a problem",
        detail: "The tool that keeps your files in sync with the site stopped working. Restarting the site usually fixes it.",
        fix: Some(FixId::Retry),
    },
    Rule {
        patterns: &[
            "could not find a project",
            "not a ddev project",
            "unable to find any active project",
            "no project found",
            "project root not found",
        ],
        title: "Portside can't find this site's folder",
        detail: "The site's folder may have been moved, renamed or deleted. Put it back, or remove the site from the list.",
        fix: None,
    },
    Rule {
        patterns: &["already contains a project named", "is already used by another project"],
        title: "Another site already has this name",
        detail: "Each site needs its own name. Rename one of them and try again.",
        fix: None,
    },
    Rule {
        patterns: &[
            "ddev-hostname is not installed",
            "binary not found: ddev-hostname",
            "mkcert is not installed",
            "binary not found",
        ],
        title: "DDEV is missing one of its parts",
        detail: "Part of DDEV wasn't installed. Portside can repair it for you.",
        fix: Some(FixId::InstallDdev),
    },
    Rule {
        patterns: &[
            "virtualization is not enabled",
            "virtual machine platform",
            "wsl 2 requires an update",
            "wsl2 is not installed",
            "please enable the virtual machine platform",
        ],
        title: "Windows needs a setting switched on",
        detail: "Docker needs Windows virtualisation (WSL 2), which is off. Health shows how to turn it on.",
        fix: Some(FixId::OpenHealth),
    },
    Rule {
        patterns: &["requires docker version", "docker version is too old", "minimum docker version"],
        title: "Docker needs an update",
        detail: "Your Docker app is too old for DDEV. Update it from the app's own menu, then try again.",
        fix: None,
    },
    Rule {
        patterns: &[
            "is not resolvable",
            "unable to resolve",
            "dns resolution",
            "ddev.site does not resolve",
        ],
        title: "Site addresses aren't working",
        detail: "Your network's DNS is blocking .ddev.site addresses. Health explains the fix.",
        fix: Some(FixId::OpenHealth),
    },
    Rule {
        patterns: &["mkcert", "certificate authority", "x509"],
        title: "HTTPS isn't set up",
        detail: "Your browser may show a security warning for this site until HTTPS is trusted. Health explains the fix.",
        fix: Some(FixId::OpenHealth),
    },
];

/// How many closing lines to try first. The fatal error is usually at the
/// end; earlier lines are often warnings that didn't stop anything.
const TAIL_LINES: usize = 3;

/// Explain a failed job's output, if it matches a known problem.
pub fn explain(output: &str) -> Option<Explanation> {
    let lines: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n");
    match_rules(&tail).or_else(|| match_rules(output))
}

fn match_rules(output: &str) -> Option<Explanation> {
    let text = output.to_lowercase();
    RULES
        .iter()
        .find(|r| r.patterns.iter().any(|p| text.contains(p)))
        .map(|r| Explanation {
            title: r.title.into(),
            detail: r.detail.into(),
            fix: r.fix,
        })
}

/// Fallback when nothing matches: the last meaningful line of output.
pub fn fallback(output: &str) -> Explanation {
    let last = output
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("The command stopped without saying why.");
    Explanation {
        title: "Something went wrong".into(),
        detail: format!("DDEV said: {last}"),
        fix: Some(FixId::Retry),
    }
}

/// "Docker isn't running" only helps when there's a Docker app to start.
/// With nothing installed, point to Health, which sets one up.
pub fn for_engine(e: Explanation, docker_installed: bool) -> Explanation {
    if e.fix == Some(FixId::StartEngine) && !docker_installed {
        Explanation {
            title: "Docker isn't set up yet".into(),
            detail: "Your sites run inside Docker, which isn't on this computer yet. Health shows what to set up, with a button for each step.".into(),
            fix: Some(FixId::OpenHealth),
        }
    } else {
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix(out: &str) -> Option<FixId> {
        explain(out).and_then(|e| e.fix)
    }

    #[test]
    fn docker_missing_points_to_health() {
        let out = "Cannot connect to the Docker daemon. Is the docker daemon running?";
        let e = for_engine(explain(out).unwrap(), false);
        assert_eq!(e.fix, Some(FixId::OpenHealth));
        let e = for_engine(explain(out).unwrap(), true);
        assert_eq!(e.fix, Some(FixId::StartEngine));
    }

    #[test]
    fn docker_down() {
        let out = "Failed to start demo: Cannot connect to the Docker daemon at unix:///var/run/docker.sock. Is the docker daemon running?";
        let e = explain(out).unwrap();
        assert_eq!(e.title, "Docker isn't running");
        assert_eq!(e.fix, Some(FixId::StartEngine));
    }

    #[test]
    fn ports() {
        assert_eq!(
            fix("Error: Unable to listen on required ports, port 80 is already in use"),
            Some(FixId::OpenHealth)
        );
        assert_eq!(
            fix("Bind for 0.0.0.0:443 failed: port is already allocated"),
            Some(FixId::OpenHealth)
        );
    }

    #[test]
    fn root_wins_over_docker() {
        let e =
            explain("ddev is not intended to be run by root\nCannot connect to the Docker daemon")
                .unwrap();
        assert!(e.title.contains("administrator"));
    }

    #[test]
    fn rate_limit_wins_over_generic_pull_error() {
        let e =
            explain("Error pulling image: toomanyrequests: You have reached your pull rate limit")
                .unwrap();
        assert!(e.title.contains("limit"));
    }

    #[test]
    fn fatal_last_line_beats_earlier_warnings() {
        // Real output from DDEV v1.25.6 with no internet and a broken install.
        let out = "Unable to pull Docker images: Error response from daemon: failed to resolve reference \"docker.io/ddev/ddev-utilities:latest\"\nWarning: unable to determine available disk space from \"\": EOF\nThe hostname demo.ddev.site is not currently resolvable, trying to add it to the hosts file\nFailed to start demo: Binary not found: ddev-hostname is not installed, please install it";
        assert!(explain(out)
            .unwrap()
            .title
            .contains("missing one of its parts"));
        let pull_only = "Unable to pull Docker images: failed to resolve reference\nFailed to start demo: exit status 1";
        assert_eq!(explain(pull_only).unwrap().fix, Some(FixId::Retry));
        assert!(explain(pull_only).unwrap().title.contains("download"));
    }

    #[test]
    fn case_insensitive_and_unknown() {
        assert!(explain("NO SPACE LEFT ON DEVICE").is_some());
        assert!(explain("something brand new").is_none());
        let f = fallback("line one\n\nthe real error\n   \n");
        assert_eq!(f.detail, "DDEV said: the real error");
        assert_eq!(
            fallback("").detail,
            "DDEV said: The command stopped without saying why."
        );
    }

    #[test]
    fn no_em_dashes_in_messages() {
        for r in RULES {
            assert!(!r.title.contains('\u{2014}') && !r.detail.contains('\u{2014}'));
        }
    }
}
