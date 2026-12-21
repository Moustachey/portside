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
    cmd.kill_on_drop(true);
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: don't flash a console window for each command.
        cmd.creation_flags(0x0800_0000);
    }
    cmd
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
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}
