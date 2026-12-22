//! Locating command-line tools.
//!
//! Desktop apps launched from Finder/Explorer/a launcher don't inherit the
//! user's shell PATH (e.g. Homebrew's /opt/homebrew/bin on Apple silicon or
//! /usr/local/bin on Intel Macs). DDEV itself also needs to find `docker`.
//! So we build an extended PATH with the usual install locations.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Folder where Portside keeps tools it installed itself (DDEV, mkcert).
static MANAGED_BIN: OnceLock<PathBuf> = OnceLock::new();

/// Set once at startup.
pub fn set_managed_bin(dir: PathBuf) {
    let _ = MANAGED_BIN.set(dir);
}

pub fn managed_bin() -> Option<&'static Path> {
    MANAGED_BIN.get().map(PathBuf::as_path)
}

/// True when Portside has installed its own copy of DDEV.
pub fn has_managed_ddev() -> bool {
    managed_bin().is_some_and(|d| is_executable(&d.join(format!("ddev{EXE_SUFFIX}"))))
}

#[cfg(windows)]
const EXE_SUFFIX: &str = ".exe";
#[cfg(not(windows))]
const EXE_SUFFIX: &str = "";

/// Extra directories where DDEV, Docker and friends are commonly installed.
fn extra_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let home = home_dir();

    #[cfg(target_os = "macos")]
    {
        dirs.push("/opt/homebrew/bin".into()); // Homebrew, Apple silicon
        dirs.push("/usr/local/bin".into()); // Homebrew, Intel; Docker Desktop links
        dirs.push("/Applications/Docker.app/Contents/Resources/bin".into());
        dirs.push("/Applications/OrbStack.app/Contents/MacOS/xbin".into());
        if let Some(h) = &home {
            dirs.push(h.join(".orbstack/bin"));
            dirs.push(h.join(".rd/bin")); // Rancher Desktop
            dirs.push(h.join(".colima/bin"));
        }
    }

    #[cfg(target_os = "linux")]
    {
        dirs.push("/usr/local/bin".into());
        dirs.push("/usr/bin".into());
        dirs.push("/home/linuxbrew/.linuxbrew/bin".into());
        if let Some(h) = &home {
            dirs.push(h.join(".local/bin"));
            dirs.push(h.join("bin"));
        }
    }

    #[cfg(windows)]
    {
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            let pf = PathBuf::from(pf);
            dirs.push(pf.join("DDEV"));
            dirs.push(
                pf.join("Docker")
                    .join("Docker")
                    .join("resources")
                    .join("bin"),
            );
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("Programs").join("DDEV"));
        }
    }

    if let Some(h) = &home {
        dirs.push(h.join(".ddev").join("bin"));
    }
    dirs
}

fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let var = "USERPROFILE";
    #[cfg(not(windows))]
    let var = "HOME";
    std::env::var_os(var).map(PathBuf::from)
}

/// The PATH to give child processes: the inherited PATH plus common install
/// dirs. If Portside installed DDEV itself, that copy comes first, so a
/// repaired install wins over a broken one elsewhere.
pub fn extended_path() -> OsString {
    let mut parts: Vec<PathBuf> = Vec::new();
    if has_managed_ddev() {
        if let Some(d) = managed_bin() {
            parts.push(d.to_path_buf());
        }
    }
    for p in std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .unwrap_or_default()
    {
        if !parts.contains(&p) {
            parts.push(p);
        }
    }
    for dir in extra_dirs() {
        if !parts.contains(&dir) {
            parts.push(dir);
        }
    }
    std::env::join_paths(parts).unwrap_or_default()
}

/// Find an executable by name on the extended PATH.
pub fn find_executable(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{EXE_SUFFIX}");
    std::env::split_paths(&extended_path())
        .map(|dir| dir.join(&file))
        .find(|candidate| is_executable(candidate))
}

pub fn is_executable(path: &Path) -> bool {
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                meta.permissions().mode() & 0o111 != 0
            }
            #[cfg(not(unix))]
            {
                true
            }
        }
        _ => false,
    }
}

/// Resolve the `ddev` binary: an explicit override from Settings wins.
pub fn resolve_ddev(override_path: Option<&str>) -> Option<PathBuf> {
    // Built-in engine (Windows): DDEV lives inside Portside's WSL system.
    if crate::wsl::active() {
        return Some(PathBuf::from(crate::wsl::DDEV));
    }
    if let Some(p) = override_path.filter(|p| !p.trim().is_empty()) {
        let p = PathBuf::from(p.trim());
        return is_executable(&p).then_some(p);
    }
    find_executable("ddev")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_path_keeps_existing_entries() {
        let path = extended_path();
        let parts: Vec<PathBuf> = std::env::split_paths(&path).collect();
        if let Some(original) = std::env::var_os("PATH") {
            for p in std::env::split_paths(&original) {
                assert!(parts.contains(&p));
            }
        }
    }

    #[test]
    fn bad_override_is_rejected() {
        assert!(resolve_ddev(Some("/definitely/not/here/ddev")).is_none());
    }
}
