//! Browsers and code editors installed on this computer, for "Open site"
//! and "Open in editor". Portside never assumes a browser: with no choice
//! saved, sites open in the system's default browser.

use serde::Serialize;
use std::path::PathBuf;

/// A browser or editor Portside knows how to find.
pub struct Known {
    pub id: &'static str,
    pub name: &'static str,
    /// macOS app bundle name, looked for in /Applications and ~/Applications.
    pub mac: &'static str,
    /// Windows: paths under %LOCALAPPDATA%, %ProgramFiles% and
    /// %ProgramFiles(x86)%, tried in order.
    pub windows: &'static [&'static str],
    /// Linux (and fallbacks elsewhere): command names on PATH.
    pub commands: &'static [&'static str],
}

/// Browsers, in alphabetical order of id.
pub const BROWSERS: &[Known] = &[
    Known {
        id: "arc",
        name: "Arc",
        mac: "Arc.app",
        windows: &[],
        commands: &[],
    },
    Known {
        id: "brave",
        name: "Brave",
        mac: "Brave Browser.app",
        windows: &[r"BraveSoftware\Brave-Browser\Application\brave.exe"],
        commands: &["brave-browser", "brave"],
    },
    Known {
        id: "chrome",
        name: "Google Chrome",
        mac: "Google Chrome.app",
        windows: &[r"Google\Chrome\Application\chrome.exe"],
        commands: &["google-chrome", "google-chrome-stable"],
    },
    Known {
        id: "chromium",
        name: "Chromium",
        mac: "Chromium.app",
        windows: &[],
        commands: &["chromium", "chromium-browser"],
    },
    Known {
        id: "edge",
        name: "Microsoft Edge",
        mac: "Microsoft Edge.app",
        windows: &[r"Microsoft\Edge\Application\msedge.exe"],
        commands: &["microsoft-edge", "microsoft-edge-stable"],
    },
    Known {
        id: "firefox",
        name: "Firefox",
        mac: "Firefox.app",
        windows: &[r"Mozilla Firefox\firefox.exe"],
        commands: &["firefox"],
    },
    Known {
        id: "opera",
        name: "Opera",
        mac: "Opera.app",
        windows: &[r"Programs\Opera\opera.exe"],
        commands: &["opera"],
    },
    Known {
        id: "safari",
        name: "Safari",
        mac: "Safari.app",
        windows: &[],
        commands: &[],
    },
    Known {
        id: "vivaldi",
        name: "Vivaldi",
        mac: "Vivaldi.app",
        windows: &[r"Vivaldi\Application\vivaldi.exe"],
        commands: &["vivaldi", "vivaldi-stable"],
    },
];

/// Code editors, in alphabetical order of id.
pub const EDITORS: &[Known] = &[
    Known {
        id: "cursor",
        name: "Cursor",
        mac: "Cursor.app",
        windows: &[r"Programs\cursor\Cursor.exe"],
        commands: &["cursor"],
    },
    Known {
        id: "nova",
        name: "Nova",
        mac: "Nova.app",
        windows: &[],
        commands: &[],
    },
    Known {
        id: "phpstorm",
        name: "PhpStorm",
        mac: "PhpStorm.app",
        windows: &[],
        commands: &["phpstorm", "phpstorm.sh"],
    },
    Known {
        id: "sublime",
        name: "Sublime Text",
        mac: "Sublime Text.app",
        windows: &[
            r"Sublime Text\sublime_text.exe",
            r"Sublime Text 3\sublime_text.exe",
        ],
        commands: &["subl"],
    },
    Known {
        id: "vscode",
        name: "Visual Studio Code",
        mac: "Visual Studio Code.app",
        windows: &[
            r"Programs\Microsoft VS Code\Code.exe",
            r"Microsoft VS Code\Code.exe",
        ],
        commands: &["code"],
    },
    Known {
        id: "vscodium",
        name: "VSCodium",
        mac: "VSCodium.app",
        windows: &[r"Programs\VSCodium\VSCodium.exe", r"VSCodium\VSCodium.exe"],
        commands: &["codium"],
    },
    Known {
        id: "windsurf",
        name: "Windsurf",
        mac: "Windsurf.app",
        windows: &[r"Programs\Windsurf\Windsurf.exe"],
        commands: &["windsurf"],
    },
    Known {
        id: "zed",
        name: "Zed",
        mac: "Zed.app",
        windows: &[r"Programs\Zed\Zed.exe"],
        commands: &["zed", "zeditor"],
    },
];

/// Database apps DDEV can open a site in (`ddev <id>`), by id order.
pub const DB_APPS: &[Known] = &[
    Known {
        id: "dbeaver",
        name: "DBeaver",
        mac: "DBeaver.app",
        windows: &[r"DBeaver\dbeaver.exe"],
        commands: &["dbeaver"],
    },
    Known {
        id: "heidisql",
        name: "HeidiSQL",
        mac: "",
        windows: &[r"HeidiSQL\heidisql.exe"],
        commands: &[],
    },
    Known {
        id: "querious",
        name: "Querious",
        mac: "Querious.app",
        windows: &[],
        commands: &[],
    },
    Known {
        id: "sequelace",
        name: "Sequel Ace",
        mac: "Sequel Ace.app",
        windows: &[],
        commands: &[],
    },
    Known {
        id: "tableplus",
        name: "TablePlus",
        mac: "TablePlus.app",
        windows: &[r"TablePlus\TablePlus.exe"],
        commands: &[],
    },
];

/// An installed browser or editor, for the Settings lists.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub id: String,
    pub name: String,
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// Where `app` is installed on this computer, if it is.
pub fn locate(app: &Known) -> Option<PathBuf> {
    if cfg!(target_os = "macos") {
        if app.mac.is_empty() {
            return None;
        }
        let mut dirs = vec![PathBuf::from("/Applications")];
        if let Some(h) = home() {
            dirs.push(h.join("Applications"));
        }
        if app.id == "safari" {
            dirs.push(PathBuf::from(
                "/System/Volumes/Preboot/Cryptexes/App/System/Applications",
            ));
        }
        return dirs
            .into_iter()
            .map(|d| d.join(app.mac))
            .find(|p| p.is_dir());
    }
    if cfg!(windows) {
        let roots: Vec<PathBuf> = ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"]
            .iter()
            .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
            .collect();
        for rel in app.windows {
            if let Some(p) = roots.iter().map(|r| r.join(rel)).find(|p| p.is_file()) {
                return Some(p);
            }
        }
    }
    app.commands
        .iter()
        .find_map(|c| crate::paths::find_executable(c))
}

pub fn installed(list: &[Known]) -> Vec<Installed> {
    list.iter()
        .filter(|k| locate(k).is_some())
        .map(|k| Installed {
            id: k.id.into(),
            name: k.name.into(),
        })
        .collect()
}

/// The program to open with, for a saved choice. None means the system
/// default (no choice, or the chosen app has been uninstalled).
pub fn program_for(list: &[Known], id: Option<&str>) -> Option<String> {
    let app = list.iter().find(|k| Some(k.id) == id)?;
    let path = locate(app)?;
    Some(path.to_string_lossy().into_owned())
}

/// The first installed editor, for "Open in editor" with no choice saved.
pub fn first_editor() -> Option<&'static Known> {
    EDITORS.iter().find(|k| locate(k).is_some())
}

/// True when `id` is a known browser or editor id (or empty for default).
pub fn valid_choice(list: &[Known], id: &Option<String>) -> bool {
    match id.as_deref() {
        None => true,
        Some(i) => list.iter().any(|k| k.id == i),
    }
}

/// Only web addresses are opened in a browser.
pub fn is_web_url(url: &str) -> bool {
    (url.starts_with("http://") || url.starts_with("https://"))
        && !url.contains(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_sorted_and_unique() {
        for list in [BROWSERS, EDITORS, DB_APPS] {
            let ids: Vec<&str> = list.iter().map(|k| k.id).collect();
            let mut sorted = ids.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(ids, sorted);
        }
    }

    #[test]
    fn choices_and_urls_are_checked() {
        assert!(valid_choice(BROWSERS, &None));
        assert!(valid_choice(BROWSERS, &Some("firefox".into())));
        assert!(!valid_choice(BROWSERS, &Some("../evil".into())));
        assert!(program_for(BROWSERS, Some("nope")).is_none());
        assert!(is_web_url("https://demo.local/wp-admin/"));
        assert!(!is_web_url("file:///etc/passwd"));
        assert!(!is_web_url("https://a b"));
    }
}
