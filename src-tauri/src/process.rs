//! Spawning child processes with the extended PATH and no console windows.

use std::path::Path;
use tokio::process::Command;

use crate::paths;

/// Build a command for `program` with Portside's environment applied.
pub fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env("PATH", paths::extended_path());
    // Ask DDEV not to prompt or colour its output; we render it ourselves.
    cmd.env("DDEV_NONINTERACTIVE", "true");
    cmd.env("NO_COLOR", "1");
    // Development sandbox: DDEV uses Portside's own global folder, so the
    // developer's own DDEV projects and settings are never touched.
    if let Some(home) = crate::devmode::sandbox_home() {
        cmd.env(crate::devmode::ENV_DDEV_HOME, home);
    }
    // macOS built-in engine: Portside's own commands use its own Docker
    // (Docker settings of your own are left as they are).
    if crate::lima::active() {
        cmd.env("DOCKER_HOST", crate::lima::docker_host());
    }
    cmd.kill_on_drop(true);
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: don't flash a console window for each command.
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// A DDEV command, run in `cwd`. With the built-in engine on Windows, DDEV
/// runs inside Portside's WSL system and paths are translated for it.
pub fn ddev_command(ddev: &Path, cwd: Option<&Path>) -> Command {
    if crate::wsl::is_wsl_ddev(ddev) {
        let mut cmd = command(Path::new(r"C:\Windows\System32\wsl.exe"));
        cmd.args(["-d", crate::wsl::DISTRO, "-u", crate::wsl::USER]);
        if let Some(dir) = cwd.and_then(crate::wsl::to_linux) {
            cmd.args(["--cd", &dir]);
        }
        cmd.args([
            "--exec",
            "/usr/bin/env",
            "DDEV_NONINTERACTIVE=true",
            "NO_COLOR=1",
        ]);
        if crate::devmode::sandbox_home().is_some() {
            cmd.arg(format!(
                "{}={}",
                crate::devmode::ENV_DDEV_HOME,
                crate::wsl::SANDBOX
            ));
        }
        cmd.arg(crate::wsl::DDEV);
        return cmd;
    }
    let mut cmd = command(ddev);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    cmd
}

/// Run a DDEV command to completion and capture its output.
pub async fn capture_ddev(ddev: &Path, args: &[&str]) -> std::io::Result<Captured> {
    let out = ddev_command(ddev, None).args(args).output().await?;
    Ok(Captured {
        success: out.status.success(),
        stdout: decode(&out.stdout),
        stderr: decode(&out.stderr),
    })
}

/// Output of a short-lived command.
pub struct Captured {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Run a command to completion and capture its output.
pub async fn capture(program: &Path, args: &[&str]) -> std::io::Result<Captured> {
    let out = command(program).args(args).output().await?;
    Ok(Captured {
        success: out.status.success(),
        stdout: decode(&out.stdout),
        stderr: decode(&out.stderr),
    })
}

/// Like `capture`, with extra environment variables.
pub async fn capture_env(
    program: &Path,
    args: &[&str],
    env: &[(&str, &str)],
) -> std::io::Result<Captured> {
    let mut cmd = command(program);
    cmd.args(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().await?;
    Ok(Captured {
        success: out.status.success(),
        stdout: decode(&out.stdout),
        stderr: decode(&out.stderr),
    })
}

/// Command output as text. Some Windows tools (notably `wsl.exe`) write
/// UTF-16, which would otherwise come out with a NUL after every letter.
pub fn decode(bytes: &[u8]) -> String {
    let body = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
    let looks_utf16 = body.len() >= 2
        && body.len() % 2 == 0
        && body.iter().skip(1).step_by(2).filter(|b| **b == 0).count() * 2 >= body.len() / 2;
    if bytes.starts_with(&[0xFF, 0xFE]) || looks_utf16 {
        let units: Vec<u16> = body
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::decode;

    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    #[test]
    fn decodes_utf8() {
        assert_eq!(decode(b"hello\n"), "hello\n");
        assert_eq!(decode("caf\u{e9}".as_bytes()), "caf\u{e9}");
        assert_eq!(decode(b""), "");
    }

    #[test]
    fn decodes_utf16_from_wsl() {
        let text = "The Windows Subsystem for Linux is not installed.";
        assert_eq!(decode(&utf16(text)), text);
        let mut bom = vec![0xFF, 0xFE];
        bom.extend(utf16("Default Version: 2"));
        assert_eq!(decode(&bom), "Default Version: 2");
    }
}
