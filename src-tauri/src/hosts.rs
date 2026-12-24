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

/// macOS and Linux: a small root-owned helper that only adds or removes
/// Portside's own hosts lines, allowed to run without a password. Set up
/// once (one password prompt) so new sites don't ask again.
pub const HELPER: &str = "/usr/local/libexec/portside-hosts";
pub const SUDOERS: &str = "/etc/sudoers.d/portside-hosts";

/// The helper itself. It checks the host name again, writes only
/// `127.0.0.1 <host> # added by Portside` lines and removes only those.
pub const HELPER_SCRIPT: &str = r#"#!/bin/sh
# Portside: adds or removes "127.0.0.1 <host> # added by Portside" in /etc/hosts.
set -eu
[ "$#" -eq 2 ] || exit 2
action="$1"
host="$2"
case "$host" in
  ''|.*|*.|*..*|*[!a-z0-9.-]*) echo "not a site address" >&2; exit 2 ;;
esac
[ "${#host}" -le 253 ] || exit 2
line="127.0.0.1 $host # added by Portside"
case "$action" in
  add) grep -qxF "$line" /etc/hosts || printf '%s\n' "$line" >> /etc/hosts ;;
  remove)
    tmp="$(mktemp)"
    grep -vxF "$line" /etc/hosts > "$tmp" || true
    cat "$tmp" > /etc/hosts
    rm -f "$tmp" ;;
  *) exit 2 ;;
esac
if [ "$(uname)" = "Darwin" ]; then
  dscacheutil -flushcache 2>/dev/null || true
  killall -HUP mDNSResponder 2>/dev/null || true
fi
"#;

/// Windows: the same idea as a scheduled task that runs with the person's
/// full rights (set up once, with one permission prompt). Portside writes
/// the request to a file in its own data folder and starts the task; the
/// task's script, in an admin-only folder, checks every host name and only
/// adds or removes Portside's own lines.
pub const WIN_TASK: &str = r"Portside\HostsHelper";
pub const WIN_DIR: &str = r"C:\ProgramData\Portside";
pub const WIN_SCRIPT: &str = r"C:\ProgramData\Portside\hosts-helper.ps1";

pub const WIN_HELPER_SCRIPT: &str = r#"# Portside: adds or removes "127.0.0.1 <host> # added by Portside" in the hosts file.
$ErrorActionPreference = 'Stop'
$request = Join-Path $env:LOCALAPPDATA 'Portside\hosts-request.txt'
$done = Join-Path $env:LOCALAPPDATA 'Portside\hosts-done.txt'
if (-not (Test-Path -LiteralPath $request)) { exit 0 }
$hostsFile = Join-Path $env:windir 'System32\drivers\etc\hosts'
$lines = @(Get-Content -LiteralPath $hostsFile -ErrorAction SilentlyContinue)
$result = 'ok'
foreach ($entry in @(Get-Content -LiteralPath $request -TotalCount 100)) {
  $parts = $entry.Trim().Split(' ')
  if ($parts.Count -ne 2) { $result = 'bad'; continue }
  $action = $parts[0]; $h = $parts[1]
  if ($h.Length -gt 253 -or $h -cnotmatch '^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)*$') { $result = 'bad'; continue }
  $line = "127.0.0.1 $h # added by Portside"
  if ($action -eq 'add') {
    if ($lines -notcontains $line) { $lines += $line }
  } elseif ($action -eq 'remove') {
    $lines = @($lines | Where-Object { $_ -ne $line })
  } else { $result = 'bad' }
}
Set-Content -LiteralPath $hostsFile -Value $lines -Encoding ascii
Remove-Item -LiteralPath $request -Force
Set-Content -LiteralPath $done -Value $result -Encoding ascii
"#;

/// Base64, for PowerShell's -EncodedCommand (UTF-16LE text).
fn encoded_command(script: &str) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The elevated PowerShell that sets up the Windows helper: an admin-only
/// folder with the script, and a task the person can start without a
/// prompt.
pub fn win_install_script() -> String {
    let script_b64 = encoded_command(WIN_HELPER_SCRIPT);
    format!(
        r#"$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path '{WIN_DIR}' | Out-Null
icacls '{WIN_DIR}' /inheritance:r /grant:r '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-18:(OI)(CI)F' '*S-1-5-32-545:(OI)(CI)RX' | Out-Null
$text = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('{script_b64}'))
Set-Content -LiteralPath '{WIN_SCRIPT}' -Value $text -Encoding utf8
$action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument '-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File "{WIN_SCRIPT}"'
$principal = New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) -LogonType Interactive -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Minutes 1)
Register-ScheduledTask -TaskPath '\Portside' -TaskName 'HostsHelper' -Action $action -Principal $principal -Settings $settings -Force | Out-Null
"#
    )
}

fn win_request_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("Portside"))
}

/// Windows: ask the task to add or remove lines, and wait for it.
async fn win_helper(action: &str, hosts: &[String]) -> bool {
    let Some(dir) = win_request_dir() else {
        return false;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let done = dir.join("hosts-done.txt");
    let _ = std::fs::remove_file(&done);
    let body: String = hosts.iter().map(|h| format!("{action} {h}\r\n")).collect();
    if std::fs::write(dir.join("hosts-request.txt"), body).is_err() {
        return false;
    }
    let schtasks = Path::new(r"C:\Windows\System32\schtasks.exe");
    if !matches!(process::capture(schtasks, &["/run", "/tn", WIN_TASK]).await, Ok(o) if o.success) {
        return false;
    }
    for _ in 0..60 {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        if let Ok(r) = std::fs::read_to_string(&done) {
            let _ = std::fs::remove_file(&done);
            return r.trim() == "ok";
        }
    }
    false
}

fn current_user() -> Option<String> {
    let u = std::env::var("USER").ok()?;
    (!u.is_empty()
        && u.len() <= 32
        && u.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')))
    .then_some(u)
}

/// True when the helper runs without a password.
pub async fn helper_ready() -> bool {
    if cfg!(windows) {
        let schtasks = Path::new(r"C:\Windows\System32\schtasks.exe");
        return Path::new(WIN_SCRIPT).is_file()
            && matches!(process::capture(schtasks, &["/query", "/tn", WIN_TASK]).await, Ok(o) if o.success);
    }
    if !Path::new(HELPER).is_file() {
        return false;
    }
    matches!(
        process::capture(Path::new("/usr/bin/sudo"), &["-n", "-l", HELPER]).await,
        Ok(o) if o.success
    )
}

/// The root shell script that installs the helper and its sudoers rule.
pub fn install_script(user: &str, helper_tmp: &str) -> String {
    let group = if cfg!(target_os = "macos") {
        "wheel"
    } else {
        "root"
    };
    format!(
        "set -e; mkdir -p /usr/local/libexec; install -m 755 -o root -g {group} '{helper_tmp}' '{HELPER}'; t=$(mktemp); printf '%s\\n' '{user} ALL=(root) NOPASSWD: {HELPER}' > \"$t\"; visudo -cf \"$t\"; install -m 440 -o root -g {group} \"$t\" '{SUDOERS}'; rm -f \"$t\""
    )
}

/// Set up the helper (asks for the password once).
pub async fn install_helper() -> AppResult<String> {
    if cfg!(windows) {
        let cmd = format!(
            "Start-Process -FilePath powershell.exe -ArgumentList '-NoProfile','-EncodedCommand','{}' -Verb RunAs -Wait -WindowStyle Hidden",
            encoded_command(&win_install_script())
        );
        let ps = Path::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
        let out = process::capture(ps, &["-NoProfile", "-Command", &cmd]).await?;
        if out.success && helper_ready().await {
            log::info!("hosts helper installed (Windows task)");
            return Ok("Done. New site addresses won't ask for permission.".into());
        }
        if cancelled(&out.stderr) {
            return Err(AppError::Fix(
                "Nothing was changed because the permission window was closed.".into(),
            ));
        }
        log::warn!(
            "installing the Windows hosts helper failed: {}",
            out.stderr.trim()
        );
        return Err(AppError::Fix(
            "Portside couldn't finish this. Try again, or keep allowing each new address.".into(),
        ));
    }
    let user = current_user().ok_or_else(|| {
        AppError::Fix("Portside couldn't tell who you are on this computer.".into())
    })?;
    let tmp = std::env::temp_dir().join(format!("portside-hosts-{}", std::process::id()));
    std::fs::write(&tmp, HELPER_SCRIPT)?;
    let shell = install_script(&user, &tmp.to_string_lossy());
    let out = if cfg!(target_os = "macos") {
        let script = format!(
            "do shell script {} with administrator privileges with prompt \"Portside wants to add site addresses for you from now on, without asking each time.\"",
            crate::https::applescript_string(&shell)
        );
        process::capture(Path::new("/usr/bin/osascript"), &["-e", &script]).await?
    } else {
        let pkexec = crate::paths::find_executable("pkexec").ok_or_else(|| {
            AppError::Fix("This computer has no password window Portside can use.".into())
        })?;
        process::capture(&pkexec, &["/bin/sh", "-c", &shell]).await?
    };
    let _ = std::fs::remove_file(&tmp);
    if out.success {
        log::info!("hosts helper installed");
        return Ok("Done. New site addresses won't ask for your password.".into());
    }
    if cancelled(&out.stderr) {
        return Err(AppError::Fix(
            "Nothing was changed because the password window was closed.".into(),
        ));
    }
    log::warn!("installing the hosts helper failed: {}", out.stderr.trim());
    Err(AppError::Fix("Portside couldn't finish this. Try again, or keep entering your password for each new address.".into()))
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
    log::info!("adding hosts lines for {}", hosts.join(", "));
    // Ask once for the helper (it adds addresses without asking again),
    // rather than for each site's address.
    if !helper_ready().await {
        match install_helper().await {
            Ok(_) => log::info!("hosts helper set up while adding a site address"),
            Err(AppError::Fix(msg)) if msg.contains("window was closed") => {
                return Err(AppError::Fix(msg));
            }
            Err(e) => {
                log::warn!("hosts helper couldn't be set up ({e}); asking for this address only")
            }
        }
    }
    if cfg!(windows) && helper_ready().await {
        if win_helper("add", hosts).await {
            return Ok(());
        }
        log::warn!("Windows hosts helper failed; asking for permission instead");
    } else if helper_ready().await {
        let mut ok = true;
        for h in hosts {
            let out =
                process::capture(Path::new("/usr/bin/sudo"), &["-n", HELPER, "add", h]).await?;
            ok &= out.success;
        }
        if ok {
            return Ok(());
        }
        log::warn!("hosts helper failed; asking for the password instead");
    }
    let lines: Vec<String> = hosts.iter().map(|h| line(h)).collect();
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
    fn helper_install_is_narrow() {
        let s = install_script("luke", "/tmp/x");
        assert!(s.contains("luke ALL=(root) NOPASSWD: /usr/local/libexec/portside-hosts"));
        assert!(s.contains("visudo -cf"));
        assert!(HELPER_SCRIPT.contains("# added by Portside"));
        assert!(HELPER_SCRIPT.contains("*[!a-z0-9.-]*"));
        assert!(WIN_HELPER_SCRIPT.contains("-cnotmatch"));
        assert!(win_install_script().contains("-RunLevel Highest"));
        // "hi" in UTF-16LE is 68 00 69 00.
        assert_eq!(encoded_command("hi"), "aABpAA==");
        assert_eq!(encoded_command("abc"), "YQBiAGMA");
    }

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
