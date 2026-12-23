//! A small Git panel for a site's folder: status, changes, commit, pull
//! and push. Git runs without prompts (no terminal, no password asks), and
//! Portside never changes Git's global settings.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::{AppError, AppResult};

/// Lines for a new repository's .gitignore: system clutter and logs only.
/// DDEV keeps its own .gitignore inside .ddev.
pub const GITIGNORE: &str =
    "# Added by Portside. Edit freely.\n.DS_Store\nThumbs.db\n*.log\nnode_modules/\n";

/// Git, if it's installed. On macOS /usr/bin/git is a stub that asks to
/// install developer tools, so it only counts once those are installed.
pub fn binary() -> Option<PathBuf> {
    let found = crate::paths::find_executable("git")?;
    developer_tools_ready(&found).then_some(found)
}

#[cfg(target_os = "macos")]
fn developer_tools_ready(git: &Path) -> bool {
    if git != Path::new("/usr/bin/git")
        || Path::new("/Library/Developer/CommandLineTools/usr/bin/git").exists()
    {
        return true;
    }
    std::process::Command::new("/usr/bin/xcode-select")
        .arg("-p")
        .output()
        .is_ok_and(|o| o.status.success())
}

#[cfg(not(target_os = "macos"))]
fn developer_tools_ready(_git: &Path) -> bool {
    true
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub path: String,
    /// "added", "changed", "removed", "renamed", "new" (untracked) or
    /// "conflict".
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub installed: bool,
    pub repo: bool,
    pub branch: String,
    pub upstream: String,
    pub ahead: u32,
    pub behind: u32,
    pub changes: Vec<Change>,
    /// Git knows who to put on commits.
    pub identity: bool,
}

fn kind(xy: &str) -> &'static str {
    match xy {
        "??" => "new",
        _ if xy.contains('U') || xy == "AA" || xy == "DD" => "conflict",
        _ if xy.contains('R') => "renamed",
        _ if xy.contains('D') => "removed",
        _ if xy.contains('A') => "added",
        _ => "changed",
    }
}

/// Read `git status --porcelain=v1 --branch -z`.
pub fn parse_status(out: &str) -> Status {
    let mut s = Status {
        installed: true,
        repo: true,
        ..Default::default()
    };
    let mut parts = out.split('\0').filter(|p| !p.is_empty());
    while let Some(entry) = parts.next() {
        if let Some(head) = entry.strip_prefix("## ") {
            let (names, counts) = head.split_once(" [").unwrap_or((head, ""));
            let (branch, upstream) = names.split_once("...").unwrap_or((names, ""));
            s.branch = branch.trim_start_matches("No commits yet on ").to_string();
            s.upstream = upstream.to_string();
            for c in counts.trim_end_matches(']').split(", ") {
                if let Some(n) = c.strip_prefix("ahead ") {
                    s.ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = c.strip_prefix("behind ") {
                    s.behind = n.parse().unwrap_or(0);
                }
            }
            continue;
        }
        if entry.len() < 4 {
            continue;
        }
        let xy = &entry[..2];
        let k = kind(xy);
        if k == "renamed" {
            // The old name follows as its own entry.
            parts.next();
        }
        s.changes.push(Change {
            path: entry[3..].to_string(),
            kind: k.to_string(),
        });
    }
    s
}

/// A path from the UI: inside the repository, no options.
pub fn safe_path(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('-')
        && !p.starts_with('/')
        && !p.contains('\0')
        && !Path::new(p).components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::Prefix(_)
            )
        })
}

/// Run Git in `dir` with no prompts. Returns stdout, or a plain-English
/// error from Git's first line.
pub async fn run(git: &Path, dir: &Path, args: &[&str], secs: u64) -> AppResult<String> {
    let mut cmd = crate::process::command(git);
    cmd.current_dir(dir)
        .args(["-c", "core.quotepath=false", "-c", "color.ui=false"])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_ASKPASS", "")
        .env("SSH_ASKPASS", "")
        .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes")
        .stdin(std::process::Stdio::null());
    let run = cmd.output();
    match tokio::time::timeout(Duration::from_secs(secs), run).await {
        Ok(Ok(o)) if o.status.success() => Ok(crate::process::decode(&o.stdout)),
        Ok(Ok(o)) => {
            let err = crate::process::decode(&o.stderr);
            log::warn!("git {}: {}", args.first().unwrap_or(&""), err.trim());
            Err(AppError::Fix(explain(&err)))
        }
        Ok(Err(e)) => Err(AppError::Io(e)),
        Err(_) => Err(AppError::Fix(
            "Git took too long. Check your internet connection, then try again.".into(),
        )),
    }
}

/// Git's message, in plain English where Portside knows it.
pub fn explain(err: &str) -> String {
    let e = err.to_lowercase();
    if e.contains("could not read username")
        || e.contains("authentication failed")
        || e.contains("permission denied (publickey)")
    {
        return "Git couldn't sign in to the remote. Sign in once with your Git app or credential helper, then try again.".into();
    }
    if e.contains("non-fast-forward") || e.contains("fetch first") || e.contains("rejected") {
        return "The remote has changes you don't have yet. Pull first, then push.".into();
    }
    if e.contains("no upstream")
        || e.contains("no tracking information")
        || e.contains("does not appear to be a git repository")
    {
        return "This branch isn't linked to a remote yet. Link it in the Git window, then use Pull and Push.".into();
    }
    if e.contains("would be overwritten") || e.contains("unmerged") || e.contains("conflict") {
        return "Some files changed in both places. Commit or undo your changes, or sort the conflict in your editor, then try again.".into();
    }
    if e.contains("please tell me who you are") || e.contains("empty ident") {
        return "Git needs a name and email for commits. Add them below.".into();
    }
    err.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(|l| {
            l.trim_start_matches("fatal: ")
                .trim_start_matches("error: ")
                .to_string()
        })
        .unwrap_or_else(|| "Git couldn't do that.".into())
}

/// A remote address: https://… or user@host:path (SSH), no spaces.
pub fn safe_remote(url: &str) -> bool {
    let ok_chars = !url.is_empty()
        && url.len() <= 500
        && !url.starts_with('-')
        && !url.chars().any(|c| c.is_whitespace() || c.is_control());
    let https = url.starts_with("https://") && url.len() > 8;
    let ssh = url.starts_with("ssh://")
        || url.split_once(':').is_some_and(|(host, path)| {
            host.contains('@') && !host.contains('/') && !path.is_empty()
        });
    ok_chars && (https || ssh)
}

/// A commit name or email from the UI (passed with -c, never saved).
pub fn safe_identity(v: &str) -> bool {
    (1..=200).contains(&v.len()) && !v.chars().any(|c| c.is_control() || c == '<' || c == '>')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_is_read() {
        let out = "## main...origin/main [ahead 2, behind 1]\0 M index.php\0?? new.txt\0R  b.php\0a.php\0UU c.php\0";
        let s = parse_status(out);
        assert_eq!(s.branch, "main");
        assert_eq!(s.upstream, "origin/main");
        assert_eq!((s.ahead, s.behind), (2, 1));
        let kinds: Vec<&str> = s.changes.iter().map(|c| c.kind.as_str()).collect();
        assert_eq!(kinds, ["changed", "new", "renamed", "conflict"]);
        assert_eq!(s.changes[2].path, "b.php");
        assert_eq!(parse_status("## No commits yet on main\0").branch, "main");
    }

    #[test]
    fn paths_and_messages_are_checked() {
        assert!(safe_path("wp-content/themes/x/style.css"));
        assert!(!safe_path("../secret"));
        assert!(!safe_path("--output=x"));
        assert!(!safe_path("/etc/passwd"));
        assert!(explain("fatal: could not read Username for 'https://x'").contains("sign in"));
        assert_eq!(explain("fatal: something odd\n"), "something odd");
        assert!(!safe_identity("a\nb"));
        assert!(safe_remote("https://github.com/me/site.git"));
        assert!(safe_remote("git@github.com:me/site.git"));
        assert!(!safe_remote("--upload-pack=evil"));
        assert!(!safe_remote("file:///etc"));
        assert!(!safe_remote("ext::sh -c x"));
    }
}
