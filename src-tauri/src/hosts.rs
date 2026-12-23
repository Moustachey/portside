//! Site addresses outside DDEV's own domain (for example `blog.local`)
//! need a line in the computer's hosts file. DDEV can't ask for a password
//! without a terminal, so Portside adds the line itself, with the system's
//! own password window. Every line it adds ends with [`MARK`], so the
//! cleanup scripts can take them out again.

use std::path::Path;

use crate::error::{AppError, AppResult};
use crate::process;

/// Added to the end of every hosts line Portside writes.
pub const MARK: &str = "# added by Portside";

/// DDEV's own domain: it always points at this computer, no hosts line needed.
pub const DEFAULT_TLD: &str = "ddev.site";

/// A top-level domain for local sites: labels of a-z, 0-9 and dashes,
/// separated by dots ("local", "test", "ddev.site").
pub fn valid_tld(tld: &str) -> bool {
    (1..=63).contains(&tld.len())
        && tld.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

/// A full host name, checked the same way.
pub fn valid_host(host: &str) -> bool {
    host.len() <= 253 && valid_tld_like(host)
}

fn valid_tld_like(s: &str) -> bool {
    s.split('.').all(|label| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    })
}

pub fn line(host: &str) -> String {
    format!("127.0.0.1 {host} {MARK}")
}

/// The host names in `hosts` that don't point at this computer yet.
pub async fn missing(hosts: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for h in hosts {
        if !crate::mail::is_local(h).await {
            out.push(h.clone());
        }
    }
    out
}

fn cancelled(err: &str) -> bool {
    let e = err.to_lowercase();
    e.contains("user canceled")
        || e.contains("(-128)")
        || e.contains("dismissed")
        || e.contains("not authorized")
        || e.contains("operation was canceled")
}

/// Add hosts lines for `hosts`, asking for permission once.
pub async fn add(hosts: &[String]) -> AppResult<()> {
    if hosts.is_empty() {
        return Ok(());
    }
    if let Some(bad) = hosts.iter().find(|h| !valid_host(h)) {
        return Err(AppError::InvalidSettings(format!(
            "\"{bad}\" isn't a valid site address."
        )));
    }
    let lines: Vec<String> = hosts.iter().map(|h| line(h)).collect();
    log::info!("adding hosts lines for {}", hosts.join(", "));
    let out = if cfg!(windows) {
        // Single quotes are doubled inside the elevated command's string.
        let values = lines
            .iter()
            .map(|l| format!("''{l}''"))
            .collect::<Vec<_>>()
            .join(",");
        let inner = format!(
            "Add-Content -Encoding ascii -Path \"$env:windir\\System32\\drivers\\etc\\hosts\" -Value {values}"
        );
        let cmd = format!(
            "Start-Process -FilePath powershell.exe -ArgumentList '-NoProfile','-Command','{inner}' -Verb RunAs -Wait -WindowStyle Hidden"
        );
        let ps = Path::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
        process::capture(ps, &["-NoProfile", "-Command", &cmd]).await?
    } else {
        let quoted: Vec<String> = lines.iter().map(|l| format!("'{l}'")).collect();
        let mut shell = format!("printf '%s\\n' {} >> /etc/hosts", quoted.join(" "));
        if cfg!(target_os = "macos") {
            shell.push_str(
                "; dscacheutil -flushcache; killall -HUP mDNSResponder 2>/dev/null; true",
            );
            let script = format!(
                "do shell script {} with administrator privileges with prompt \"Portside wants to add your new site's address to this Mac.\"",
                crate::https::applescript_string(&shell)
            );
            process::capture(Path::new("/usr/bin/osascript"), &["-e", &script]).await?
        } else {
            let pkexec = crate::paths::find_executable("pkexec").ok_or_else(|| {
                AppError::Fix("This computer has no password window Portside can use. Use a .ddev.site address instead.".into())
            })?;
            process::capture(&pkexec, &["/bin/sh", "-c", &shell]).await?
        }
    };
    if out.success {
        return Ok(());
    }
    if cancelled(&out.stderr) {
        return Err(AppError::Fix(
            "Nothing was changed because the password window was closed. The site needs its address added to work."
                .into(),
        ));
    }
    log::warn!("adding hosts lines failed: {}", out.stderr.trim());
    Err(AppError::Fix(
        "Portside couldn't add the site's address to this computer. Try again, or use a .ddev.site address.".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_are_checked() {
        for ok in ["local", "test", "ddev.site", "dev-1"] {
            assert!(valid_tld(ok), "{ok}");
        }
        for bad in ["", ".local", "lo cal", "Local", "-x", "a..b", "x'y", "x;rm"] {
            assert!(!valid_tld(bad), "{bad}");
        }
        assert!(valid_host("blog.local"));
        assert!(!valid_host("blog.local'; rm -rf /"));
        assert_eq!(
            line("blog.local"),
            "127.0.0.1 blog.local # added by Portside"
        );
    }
}
