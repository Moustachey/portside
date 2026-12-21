//! Creating new sites and adding existing folders.
//!
//! The core knows two simple kinds of site (PHP and static HTML). Every
//! platform-specific starter comes from a Pack manifest: the core only runs
//! the `ddev` steps the Pack describes, so no platform is built in.
//!
//! Plans are pure functions, so they can be tested without DDEV. Folder
//! setup happens before the job starts, so mistakes (bad name, folder
//! already used) are reported straight away.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};

use crate::ddev::Step;
use crate::error::{AppError, AppResult};
use crate::packs::StarterDef;

/// The two kinds of site the core can make on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BasicKind {
    /// A plain PHP site with an index.php.
    Php,
    /// Plain HTML files.
    Static,
}

/// Admin login details for a new site, where the platform has one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteLogin {
    pub user: String,
    pub password: String,
}

pub const ADMIN_USER: &str = "admin";

/// New site names become web addresses (name.ddev.site), so they follow
/// hostname rules: lower case letters, digits and hyphens.
pub fn validate_new_name(name: &str) -> AppResult<()> {
    let ok = (1..=63).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-')
        && !name.ends_with('-');
    if ok {
        Ok(())
    } else {
        Err(AppError::InvalidSettings(
            "Use lower case letters, numbers and dashes only (for example \"my-site\"). The name can't start or end with a dash.".into(),
        ))
    }
}

/// A random password for a local site's admin. Not for production use:
/// it only protects a site on this computer.
pub fn generate_password() -> String {
    const CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut out = String::with_capacity(20);
    while out.len() < 20 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default(),
        );
        h.write_usize(out.len());
        let mut v = h.finish();
        for _ in 0..8 {
            out.push(CHARS[(v % CHARS.len() as u64) as usize] as char);
            v /= CHARS.len() as u64;
            if out.len() == 20 {
                break;
            }
        }
    }
    out
}

/// Starter page for a basic site, written before DDEV runs.
pub fn starter_file(kind: BasicKind, name: &str) -> (&'static str, String) {
    match kind {
        BasicKind::Php => (
            "index.php",
            format!(
                "<?php\n// {name}: made with Portside. Replace this file with your site.\necho '<h1>{name} is running</h1><p>PHP ' . PHP_VERSION . '</p>';\n"
            ),
        ),
        BasicKind::Static => (
            "index.html",
            format!(
                "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title>{name}</title></head>\n<body>\n  <h1>{name} is running</h1>\n  <p>Made with Portside. Replace this file with your site.</p>\n</body>\n</html>\n"
            ),
        ),
    }
}

/// Steps for a basic site.
pub fn plan_basic(name: &str, dir: &Path) -> Vec<Step> {
    let project = format!("--project-name={name}");
    vec![
        Step::new(&["config", &project, "--project-type=php", "--docroot=."])
            .in_dir(dir)
            .done_when(".ddev/config.yaml"),
        Step::new(&["start", "-y"]).in_dir(dir),
    ]
}

/// Steps for a starter from a Pack, with `{name}`, `{user}` and
/// `{password}` filled in.
pub fn plan_starter(
    starter: &StarterDef,
    name: &str,
    dir: &Path,
    login: Option<&SiteLogin>,
) -> Vec<Step> {
    let fill = |arg: &str| {
        let mut a = arg.replace("{name}", name);
        if let Some(l) = login {
            a = a
                .replace("{user}", &l.user)
                .replace("{password}", &l.password);
        }
        a
    };
    starter
        .steps
        .iter()
        .map(|def| {
            let args: Vec<String> = def.args.iter().map(|a| fill(a)).collect();
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let mut step = Step::new(&refs).in_dir(dir);
            if let Some(m) = &def.done_when {
                step = step.done_when(m);
            }
            step
        })
        .collect()
}

/// Drop the steps whose results are already on disk, so an interrupted
/// setup picks up where it stopped. Safe to run more than once.
pub fn resume(steps: Vec<Step>, dir: &Path) -> Vec<Step> {
    steps
        .into_iter()
        .filter(|s| !s.done_marker.as_ref().is_some_and(|m| dir.join(m).exists()))
        .collect()
}

/// Steps to add a folder that isn't a DDEV site yet, or is one DDEV
/// doesn't know about.
pub fn plan_existing(dir: &Path) -> Vec<Step> {
    if dir.join(".ddev").join("config.yaml").exists() {
        vec![Step::new(&["start", "-y"]).in_dir(dir)]
    } else {
        // --auto picks the project type and name from the folder.
        vec![
            Step::new(&["config", "--auto"]).in_dir(dir),
            Step::new(&["start", "-y"]).in_dir(dir),
        ]
    }
}

/// The terminal equivalent, for "Copy as DDEV command". The password, if
/// any, is replaced so it never ends up on the clipboard by accident.
pub fn preview(steps: &[Step], secret: Option<&str>) -> String {
    let dir = steps.iter().find_map(|s| s.cwd.as_ref());
    let cmds: Vec<String> = steps
        .iter()
        .map(|s| {
            let args: Vec<String> = s
                .args
                .iter()
                .map(|a| {
                    let a = match secret {
                        Some(sec) if !sec.is_empty() => a.replace(sec, "YOUR_PASSWORD"),
                        _ => a.clone(),
                    };
                    if a.contains(' ') || a.contains('$') {
                        format!("'{a}'")
                    } else {
                        a
                    }
                })
                .collect();
            format!("ddev {}", args.join(" "))
        })
        .collect();
    match dir {
        Some(d) => format!("cd \"{}\" && {}", d.display(), cmds.join(" && ")),
        None => cmds.join(" && "),
    }
}

/// Make the folder for a new site. It may exist only if it's empty.
pub fn prepare_folder(parent: &Path, name: &str) -> AppResult<PathBuf> {
    if !parent.is_dir() {
        std::fs::create_dir_all(parent)?;
    }
    let dir = parent.join(name);
    if dir.exists() {
        let empty = std::fs::read_dir(&dir)?.next().is_none();
        if !empty {
            return Err(AppError::InvalidSettings(format!(
                "There's already a folder called \"{name}\" in {} with files in it. Pick another name.",
                parent.display()
            )));
        }
    } else {
        std::fs::create_dir(&dir)?;
    }
    Ok(dir)
}

/// Where new sites go unless the person picks somewhere else.
pub fn default_sites_folder() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join("Sites")
}

/// Saved admin logins, kept in Portside's own data folder on this
/// computer only (readable by this user only on macOS and Linux).
pub struct Logins {
    path: PathBuf,
}

impl Logins {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("site-logins.json"),
        }
    }

    fn read(&self) -> BTreeMap<String, SiteLogin> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn get(&self, site: &str) -> Option<SiteLogin> {
        self.read().remove(site)
    }

    pub fn save(&self, site: &str, login: &SiteLogin) -> AppResult<()> {
        let mut all = self.read();
        all.insert(site.to_string(), login.clone());
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(&all)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packs::{self, StepDef};

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("portside-sites-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn demo_starter() -> StarterDef {
        StarterDef {
            id: "demo".into(),
            label: "Demo".into(),
            description: String::new(),
            login: true,
            steps: vec![
                StepDef {
                    args: vec!["config".into(), "--project-name={name}".into()],
                    done_when: Some(".ddev/config.yaml".into()),
                },
                StepDef {
                    args: vec!["start".into(), "-y".into()],
                    done_when: None,
                },
                StepDef {
                    args: vec![
                        "exec".into(),
                        "setup --user={user} --pass={password}".into(),
                    ],
                    done_when: Some("installed".into()),
                },
            ],
        }
    }

    #[test]
    fn names() {
        for ok in ["a", "my-site", "site2", "x".repeat(63).as_str()] {
            assert!(validate_new_name(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "-a",
            "a-",
            "My-Site",
            "my_site",
            "my.site",
            "a b",
            "x".repeat(64).as_str(),
            "--all",
        ] {
            assert!(validate_new_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn passwords_are_long_and_differ() {
        let a = generate_password();
        let b = generate_password();
        assert_eq!(a.len(), 20);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(a, b);
    }

    #[test]
    fn basic_plan() {
        let dir = Path::new("/sites/demo");
        let steps = plan_basic("demo", dir);
        assert_eq!(steps.len(), 2);
        assert_eq!(
            steps[0].args,
            vec![
                "config",
                "--project-name=demo",
                "--project-type=php",
                "--docroot=."
            ]
        );
        assert!(steps.iter().all(|s| s.cwd.as_deref() == Some(dir)));
        assert_eq!(starter_file(BasicKind::Php, "demo").0, "index.php");
        assert_eq!(starter_file(BasicKind::Static, "demo").0, "index.html");
    }

    #[test]
    fn starter_plan_fills_placeholders_and_preview_hides_password() {
        let login = SiteLogin {
            user: "admin".into(),
            password: "s3cretPW".into(),
        };
        let steps = plan_starter(
            &demo_starter(),
            "blog",
            Path::new("/sites/blog"),
            Some(&login),
        );
        assert_eq!(steps[0].args[1], "--project-name=blog");
        assert_eq!(steps[2].args[1], "setup --user=admin --pass=s3cretPW");
        let p = preview(&steps, Some("s3cretPW"));
        assert!(!p.contains("s3cretPW"));
        assert!(p.contains("YOUR_PASSWORD"));
        assert!(p.starts_with("cd \"/sites/blog\" && ddev config"));
    }

    #[test]
    fn resume_skips_finished_steps() {
        let d = tmp("resume");
        std::fs::create_dir_all(d.join(".ddev")).unwrap();
        std::fs::write(d.join(".ddev/config.yaml"), "").unwrap();
        let steps = resume(plan_starter(&demo_starter(), "blog", &d, None), &d);
        let first: Vec<&str> = steps.iter().map(|s| s.args[0].as_str()).collect();
        assert_eq!(first, vec!["start", "exec"]);
        std::fs::write(d.join("installed"), "").unwrap();
        assert_eq!(
            resume(plan_starter(&demo_starter(), "blog", &d, None), &d).len(),
            1
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn built_in_starters_plan_cleanly() {
        let on: Vec<String> = vec!["wordpress".into(), "laravel".into()];
        for info in packs::starters(None, &on) {
            let st = packs::find_starter(None, &on, &info.key).unwrap();
            let login = SiteLogin {
                user: "admin".into(),
                password: "pw".into(),
            };
            let steps = plan_starter(
                &st,
                "site",
                Path::new("/s/site"),
                st.login.then_some(&login),
            );
            assert!(!steps.is_empty());
            for s in &steps {
                assert!(
                    s.args.iter().all(|a| !a.contains('{')),
                    "{}: {:?}",
                    info.key,
                    s.args
                );
            }
        }
    }

    #[test]
    fn existing_folder_plans() {
        let d = tmp("existing");
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(plan_existing(&d)[0].args, vec!["config", "--auto"]);
        std::fs::create_dir_all(d.join(".ddev")).unwrap();
        std::fs::write(d.join(".ddev/config.yaml"), "name: x\n").unwrap();
        let steps = plan_existing(&d);
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].args, vec!["start", "-y"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn folders() {
        let parent = tmp("folders");
        let dir = prepare_folder(&parent, "one").unwrap();
        assert!(dir.is_dir(), "creates parent and site folder");
        assert!(
            prepare_folder(&parent, "one").is_ok(),
            "empty folder is fine"
        );
        std::fs::write(dir.join("index.php"), "x").unwrap();
        let err = prepare_folder(&parent, "one").unwrap_err().to_string();
        assert!(err.contains("already a folder"));
        std::fs::remove_dir_all(&parent).unwrap();
    }

    #[test]
    fn logins_round_trip() {
        let d = tmp("logins");
        let store = Logins::new(&d);
        assert_eq!(store.get("blog"), None);
        let login = SiteLogin {
            user: "admin".into(),
            password: "pw".into(),
        };
        store.save("blog", &login).unwrap();
        assert_eq!(store.get("blog"), Some(login));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(d.join("site-logins.json"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(&d).unwrap();
    }
}
