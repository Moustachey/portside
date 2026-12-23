//! Trusted HTTPS for local sites, with no terminal.
//!
//! DDEV signs site certificates with mkcert's local certificate authority
//! (CA). Browsers trust those certificates once that CA is in the system's
//! trust store. `mkcert -install` does this, but on macOS and Linux it asks
//! for a password in a terminal, so Portside adds the CA itself, using the
//! system's own password window (macOS: osascript; Linux: pkexec).
//! Nothing is removed or replaced: the CA is only added.

use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};
use crate::paths;
use crate::process;

/// File name Portside uses for the CA in Linux trust stores.
const LINUX_NAME: &str = "portside-mkcert";

/// mkcert's CA folder (`mkcert -CAROOT`).
pub async fn caroot(mkcert: &Path) -> Option<PathBuf> {
    let out = process::capture(mkcert, &["-CAROOT"]).await.ok()?;
    out.success.then(|| PathBuf::from(out.stdout.trim()))
}

/// Is the CA in the system trust store?
pub async fn trusted(mkcert: &Path) -> bool {
    let Some(root) = caroot(mkcert).await else {
        return false;
    };
    let pem = root.join("rootCA.pem");
    if !pem.exists() {
        return false;
    }
    if cfg!(target_os = "macos") {
        process::capture(
            Path::new("/usr/bin/security"),
            &["verify-cert", "-L", "-c", &pem.to_string_lossy()],
        )
        .await
        .is_ok_and(|o| o.success)
    } else if cfg!(target_os = "linux") {
        let ca = std::fs::read(&pem).unwrap_or_default();
        linux_store_paths()
            .iter()
            .any(|p| std::fs::read(p).is_ok_and(|c| c == ca))
    } else {
        // Windows: mkcert -install adds it to the user's own store.
        true
    }
}

/// Where Linux keeps extra CAs, for the families Portside supports.
fn linux_store_paths() -> Vec<PathBuf> {
    vec![
        PathBuf::from(format!("/usr/local/share/ca-certificates/{LINUX_NAME}.crt")),
        PathBuf::from(format!("/etc/pki/ca-trust/source/anchors/{LINUX_NAME}.pem")),
        PathBuf::from(format!(
            "/etc/ca-certificates/trust-source/anchors/{LINUX_NAME}.crt"
        )),
    ]
}

/// Linux: copy the CA into the system store and refresh it. `$1` is the CA
/// file. Debian/Ubuntu, Fedora/RHEL and Arch layouts.
pub const LINUX_TRUST: &str = r#"set -e
if [ -d /usr/local/share/ca-certificates ] && command -v update-ca-certificates >/dev/null; then
  install -m 644 "$1" /usr/local/share/ca-certificates/portside-mkcert.crt
  update-ca-certificates
elif [ -d /etc/pki/ca-trust/source/anchors ] && command -v update-ca-trust >/dev/null; then
  install -m 644 "$1" /etc/pki/ca-trust/source/anchors/portside-mkcert.pem
  update-ca-trust extract
elif [ -d /etc/ca-certificates/trust-source/anchors ] && command -v trust >/dev/null; then
  install -m 644 "$1" /etc/ca-certificates/trust-source/anchors/portside-mkcert.crt
  trust extract-compat
else
  echo "This Linux system keeps certificates somewhere Portside doesn't know." >&2
  exit 3
fi
"#;

/// An AppleScript string literal for `s`.
pub fn applescript_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Make mkcert's CA if there isn't one yet, without installing it (mkcert
/// creates the CA the first time it makes any certificate).
async fn ensure_ca(mkcert: &Path) -> AppResult<PathBuf> {
    let root = caroot(mkcert)
        .await
        .ok_or_else(|| AppError::Fix("mkcert didn't say where its files are.".into()))?;
    let pem = root.join("rootCA.pem");
    if !pem.exists() {
        let tmp = std::env::temp_dir().join(format!("portside-ca-{}", std::process::id()));
        std::fs::create_dir_all(&tmp)?;
        let cert = tmp.join("cert.pem");
        let key = tmp.join("key.pem");
        let out = process::capture(
            mkcert,
            &[
                "-cert-file",
                &cert.to_string_lossy(),
                "-key-file",
                &key.to_string_lossy(),
                "portside.invalid",
            ],
        )
        .await?;
        let _ = std::fs::remove_dir_all(&tmp);
        if !out.success || !pem.exists() {
            log::warn!("mkcert couldn't make its CA: {}", out.stderr.trim());
            return Err(AppError::Fix(
                "Portside couldn't make the HTTPS certificate files. Try again.".into(),
            ));
        }
    }
    Ok(pem)
}

/// Trust HTTPS: asks for the computer's password once (macOS, Linux) or
/// shows Windows' own prompt.
pub async fn trust() -> AppResult<String> {
    let mkcert = paths::find_executable("mkcert").ok_or_else(|| {
        AppError::Fix("mkcert isn't installed yet. Install DDEV from Health first.".into())
    })?;
    let done = "HTTPS is now trusted. Restart your browser to see the change.";
    if cfg!(windows) {
        let out = process::capture(&mkcert, &["-install"]).await?;
        return if out.success {
            Ok(done.into())
        } else {
            Err(AppError::Fix(first_line(&out.stderr)))
        };
    }
    let pem = ensure_ca(&mkcert).await?;
    let pem_s = pem.to_string_lossy().to_string();
    let out = if cfg!(target_os = "macos") {
        let script = format!(
            "do shell script \"/usr/bin/security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain \" & quoted form of {} with administrator privileges with prompt \"Portside wants to trust HTTPS for the sites on this Mac.\"",
            applescript_string(&pem_s)
        );
        process::capture(Path::new("/usr/bin/osascript"), &["-e", &script]).await?
    } else {
        let pkexec = paths::find_executable("pkexec").ok_or_else(|| {
            AppError::Fix(
                "This computer has no password window Portside can use. Ask your administrator to trust HTTPS.".into(),
            )
        })?;
        process::capture(
            &pkexec,
            &["/bin/sh", "-c", LINUX_TRUST, "portside-trust", &pem_s],
        )
        .await?
    };
    if !out.success {
        let err = out.stderr.to_lowercase();
        if err.contains("user canceled")
            || err.contains("(-128)")
            || err.contains("dismissed")
            || err.contains("not authorized")
        {
            return Err(AppError::Fix(
                "Nothing was changed because the password window was closed.".into(),
            ));
        }
        log::warn!("trust HTTPS failed: {}", out.stderr.trim());
        return Err(AppError::Fix(first_line(&out.stderr)));
    }
    // Firefox and Chromium on Linux keep their own list (NSS). mkcert adds
    // the CA there without a password when certutil is available.
    if cfg!(target_os = "linux") && paths::find_executable("certutil").is_some() {
        let _ = process::capture_env(&mkcert, &["-install"], &[("TRUST_STORES", "nss")]).await;
    }
    Ok(done.into())
}

fn first_line(s: &str) -> String {
    s.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("Something went wrong.")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applescript_strings_are_escaped() {
        assert_eq!(applescript_string("/a b/c"), "\"/a b/c\"");
        assert_eq!(applescript_string("x\"y\\z"), "\"x\\\"y\\\\z\"");
    }

    #[test]
    fn linux_script_only_adds() {
        assert!(LINUX_TRUST.contains("install -m 644 \"$1\""));
        assert!(!LINUX_TRUST.contains("rm "));
        for p in linux_store_paths() {
            assert!(p.to_string_lossy().contains(LINUX_NAME));
        }
    }
}
