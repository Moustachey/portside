//! Installs DDEV for the person, with no terminal and no admin password.
//!
//! Portside downloads DDEV's official release for this computer from
//! GitHub, checks it against the release's published SHA-256 checksums, and
//! unpacks `ddev`, `ddev-hostname` and `mkcert` into its own tools folder.
//! That folder goes first on Portside's PATH (see `paths.rs`).

use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult};

/// Used when GitHub can't tell us the latest version (offline API, rate
/// limit). Bump with each Portside release.
pub const FALLBACK_VERSION: &str = "v1.25.6";
const RELEASES: &str = "https://github.com/ddev/ddev/releases";
const LATEST_API: &str = "https://api.github.com/repos/ddev/ddev/releases/latest";
pub const EVENT_PROGRESS: &str = "install://progress";

/// Files Portside keeps from the release archive.
const WANTED: &[&str] = &["ddev", "ddev-hostname", "mkcert"];

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "checking", "downloading", "verifying", "unpacking" or "done".
    stage: &'static str,
    received: u64,
    total: Option<u64>,
}

/// The release file for this computer, e.g. `ddev_macos-arm64.v1.25.6.tar.gz`.
pub fn asset_name(os: &str, arch: &str, version: &str) -> Option<String> {
    let arch = match arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => return None,
    };
    match os {
        "macos" | "linux" => Some(format!("ddev_{os}-{arch}.{version}.tar.gz")),
        "windows" => Some(format!("ddev_windows-{arch}.{version}.zip")),
        _ => None,
    }
}

/// Find `asset`'s checksum in a `checksums.txt` file.
pub fn checksum_for(checksums: &str, asset: &str) -> Option<String> {
    checksums.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let sum = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        (name == asset && sum.len() == 64).then(|| sum.to_lowercase())
    })
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// A version tag we can safely put in a URL, like `v1.25.6`.
pub fn valid_tag(tag: &str) -> bool {
    tag.starts_with('v')
        && tag.len() <= 32
        && tag[1..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

pub fn client() -> AppResult<reqwest::Client> {
    // Same TLS setup as the updater plugin: rustls with ring, installed
    // once if nothing else has set a provider yet.
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    reqwest::Client::builder()
        .user_agent(concat!("Portside/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(net)
}

fn net(e: reqwest::Error) -> AppError {
    if e.is_builder() {
        return AppError::Fix(
            "Portside couldn't set up a secure connection on this computer, so it can't download DDEV yet.".into(),
        );
    }
    let reason = if e.is_timeout() || e.is_connect() {
        "Check your internet connection (and any VPN or proxy), then try again.".to_string()
    } else if let Some(status) = e.status() {
        format!("GitHub replied with an error ({status}). Try again in a few minutes.")
    } else {
        "Check your internet connection and try again.".to_string()
    };
    AppError::Fix(format!("Portside couldn't download DDEV. {reason}"))
}

async fn latest_version(http: &reqwest::Client) -> String {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    let found = async {
        let r = http
            .get(LATEST_API)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        r.json::<Release>().await.ok().map(|r| r.tag_name)
    }
    .await;
    found
        .filter(|t| valid_tag(t))
        .unwrap_or_else(|| FALLBACK_VERSION.to_string())
}

/// The newest DDEV release (for example "v1.25.6"), asked of GitHub at most
/// twice a day. None when offline.
pub async fn newest_version() -> Option<String> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CACHE: Mutex<Option<(Instant, String)>> = Mutex::new(None);
    if let Ok(c) = CACHE.lock() {
        if let Some((at, v)) = c.as_ref() {
            if at.elapsed() < Duration::from_secs(12 * 3600) {
                return Some(v.clone());
            }
        }
    }
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }
    let http = client().ok()?;
    let tag = http
        .get(LATEST_API)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json::<Release>()
        .await
        .ok()?
        .tag_name;
    if !valid_tag(&tag) {
        return None;
    }
    if let Ok(mut c) = CACHE.lock() {
        *c = Some((Instant::now(), tag.clone()));
    }
    Some(tag)
}

/// True when `newest` is a later version than `current` ("v1.25.6" or
/// "1.25.6"; pre-release suffixes are ignored).
pub fn is_newer(newest: &str, current: &str) -> bool {
    let parts = |v: &str| -> Vec<u32> {
        v.trim_start_matches('v')
            .split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    let (a, b) = (parts(newest), parts(current));
    a.iter().any(|x| *x > 0) && a > b
}

/// Fetch a small text file (checksums, release lists).
pub async fn get_text(http: &reqwest::Client, url: &str) -> AppResult<String> {
    http.get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(net)?
        .text()
        .await
        .map_err(net)
}

/// Download a file and check it against its published SHA-256.
pub async fn get_verified(http: &reqwest::Client, url: &str, sha256: &str) -> AppResult<Vec<u8>> {
    let data = http
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(net)?
        .bytes()
        .await
        .map_err(net)?;
    if !sha256_hex(&data).eq_ignore_ascii_case(sha256.trim()) {
        return Err(AppError::Fix(
            "A download didn't match its checksum, so Portside didn't use it. Try again.".into(),
        ));
    }
    Ok(data.to_vec())
}

/// Download, verify and unpack DDEV for this computer into `dest`.
pub async fn install_ddev(app: &AppHandle, dest: &Path) -> AppResult<String> {
    install_ddev_for(app, dest, std::env::consts::OS).await
}

/// Download, verify and unpack DDEV for `os` (e.g. "linux" for the
/// built-in engine on Windows) into `dest`. Returns the version.
pub async fn install_ddev_for(app: &AppHandle, dest: &Path, os: &str) -> AppResult<String> {
    let emit = |stage: &'static str, received: u64, total: Option<u64>| {
        if received == 0 || stage != "downloading" {
            log::info!("DDEV install: {stage}");
        }
        let _ = app.emit(
            EVENT_PROGRESS,
            Progress {
                stage,
                received,
                total,
            },
        );
    };
    emit("checking", 0, None);
    let http = client()?;
    let version = latest_version(&http).await;
    log::info!("DDEV install: version {version} into {}", dest.display());
    let asset = asset_name(os, std::env::consts::ARCH, &version)
        .ok_or_else(|| AppError::Fix("DDEV isn't available for this kind of computer.".into()))?;

    let sums = http
        .get(format!("{RELEASES}/download/{version}/checksums.txt"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(net)?
        .text()
        .await
        .map_err(net)?;
    let expected = checksum_for(&sums, &asset)
        .ok_or_else(|| AppError::Fix(format!("DDEV {version} has no checksum for {asset}.")))?;

    let mut resp = http
        .get(format!("{RELEASES}/download/{version}/{asset}"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(net)?;
    let total = resp.content_length();
    let mut data: Vec<u8> = Vec::with_capacity(total.unwrap_or(0) as usize);
    let mut last = 0u64;
    while let Some(chunk) = resp.chunk().await.map_err(net)? {
        data.extend_from_slice(&chunk);
        let got = data.len() as u64;
        if got - last > 256 * 1024 {
            last = got;
            emit("downloading", got, total);
        }
    }

    emit("verifying", data.len() as u64, total);
    if sha256_hex(&data) != expected {
        return Err(AppError::Fix(
            "The DDEV download didn't match its checksum, so Portside didn't install it. Try again.".into(),
        ));
    }

    emit("unpacking", data.len() as u64, total);
    let dest = dest.to_path_buf();
    let is_zip = asset.ends_with(".zip");
    tokio::task::spawn_blocking(move || unpack(&data, is_zip, &dest))
        .await
        .map_err(|e| AppError::Fix(e.to_string()))??;
    emit("done", 0, None);
    Ok(version)
}

/// Pull the wanted files out of the archive. Files are written to a
/// temporary name first, then moved into place, so a half-written file
/// never replaces a working one.
fn unpack(data: &[u8], is_zip: bool, dest: &Path) -> AppResult<()> {
    std::fs::create_dir_all(dest)?;
    let mut found = Vec::new();
    let mut write = |name: &str, reader: &mut dyn Read| -> AppResult<()> {
        let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let stem = base.strip_suffix(".exe").unwrap_or(base);
        if !WANTED.contains(&stem) {
            return Ok(());
        }
        let target = dest.join(base);
        let tmp = dest.join(format!(".{base}.partial"));
        let mut file = std::fs::File::create(&tmp)?;
        std::io::copy(reader, &mut file)?;
        drop(file);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        }
        std::fs::rename(&tmp, &target)?;
        found.push(stem.to_string());
        Ok(())
    };

    if is_zip {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(data))
            .map_err(|e| AppError::Fix(format!("The DDEV download couldn't be opened: {e}")))?;
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(|e| AppError::Fix(e.to_string()))?;
            if f.is_file() {
                let name = f
                    .name()
                    .map_err(|e| AppError::Fix(e.to_string()))?
                    .into_owned();
                write(&name, &mut f)?;
            }
        }
    } else {
        let gz = flate2::read::GzDecoder::new(data);
        let mut tar = tar::Archive::new(gz);
        for entry in tar.entries()? {
            let mut entry = entry?;
            if entry.header().entry_type().is_file() {
                let name = entry.path()?.to_string_lossy().into_owned();
                write(&name, &mut entry)?;
            }
        }
    }

    if !found.iter().any(|f| f == "ddev") {
        return Err(AppError::Fix(
            "The DDEV download didn't contain DDEV.".into(),
        ));
    }
    Ok(())
}

/// Where Portside keeps its own tools.
pub fn tools_dir(app: &AppHandle) -> AppResult<PathBuf> {
    use tauri::Manager;
    Ok(app.path().app_local_data_dir()?.join("bin"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMS: &str = "6bb2e9f136f34d13c1a2b3d96d2e52e9cadc76c10e6962ec5f65ec9db4570f4f  ddev_linux-amd64.v1.25.6.tar.gz\n25a55f864b2092af91f72c4684c25891dacb5538a2a01df8939786b41ac27d8f  ddev_macos-amd64.v1.25.6.tar.gz\n5c10a7b84059cc0c40dec6b0992864324b3710def08833c671f0d0e109c9f462 *ddev_windows-amd64.v1.25.6.zip\n";

    #[test]
    fn asset_names() {
        assert_eq!(
            asset_name("macos", "x86_64", "v1.25.6").as_deref(),
            Some("ddev_macos-amd64.v1.25.6.tar.gz")
        );
        assert_eq!(
            asset_name("macos", "aarch64", "v1.25.6").as_deref(),
            Some("ddev_macos-arm64.v1.25.6.tar.gz")
        );
        assert_eq!(
            asset_name("windows", "x86_64", "v1.25.6").as_deref(),
            Some("ddev_windows-amd64.v1.25.6.zip")
        );
        assert_eq!(asset_name("freebsd", "x86_64", "v1"), None);
        assert_eq!(asset_name("linux", "riscv64", "v1"), None);
    }

    #[test]
    fn checksums() {
        assert_eq!(
            checksum_for(SUMS, "ddev_macos-amd64.v1.25.6.tar.gz").as_deref(),
            Some("25a55f864b2092af91f72c4684c25891dacb5538a2a01df8939786b41ac27d8f")
        );
        assert!(
            checksum_for(SUMS, "ddev_windows-amd64.v1.25.6.zip").is_some(),
            "binary-mode marker"
        );
        assert_eq!(checksum_for(SUMS, "ddev_linux-arm64.v1.25.6.tar.gz"), None);
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn tags() {
        assert!(valid_tag("v1.25.6") && valid_tag("v1.26.0-alpha1"));
        assert!(!valid_tag("1.25.6") && !valid_tag("v1/../x") && !valid_tag("v1 2"));
    }

    #[test]
    fn unpack_keeps_only_wanted_files() {
        let mut builder = tar::Builder::new(Vec::new());
        for (name, body) in [
            ("ddev", "#!/bin/sh\n"),
            ("ddev-hostname", "x"),
            ("mkcert", "y"),
            ("LICENSE", "z"),
            ("completions/ddev_bash_completion.sh", "c"),
        ] {
            let mut h = tar::Header::new_gnu();
            h.set_size(body.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            builder.append_data(&mut h, name, body.as_bytes()).unwrap();
        }
        let tarball = builder.into_inner().unwrap();
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, &tarball).unwrap();
        let data = gz.finish().unwrap();

        let dir = std::env::temp_dir().join(format!("portside-unpack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        unpack(&data, false, &dir).unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, vec!["ddev", "ddev-hostname", "mkcert"]);
        assert!(crate::paths::is_executable(&dir.join("ddev")));
        std::fs::remove_dir_all(&dir).unwrap();

        assert!(unpack(b"not a tarball", false, &dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod newer_tests {
    #[test]
    fn versions_compare() {
        assert!(super::is_newer("v1.25.7", "v1.25.6"));
        assert!(super::is_newer("v1.26.0", "1.25.10"));
        assert!(!super::is_newer("v1.25.6", "v1.25.6"));
        assert!(!super::is_newer("v1.25.5", "v1.25.6-rc1"));
        assert!(!super::is_newer("junk", "v1.25.6"));
    }
}
