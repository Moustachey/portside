//! The Library: files the person keeps to install into sites (for example
//! downloaded extensions), in Portside's data folder. Packs say how a file
//! is installed for each kind of site.

use serde::Serialize;
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

/// Largest file the Library takes.
const MAX_BYTES: u64 = 500 * 1024 * 1024;

/// Folder inside a site that a file is copied to for installing, then
/// removed again.
pub const SITE_DIR: &str = ".portside-library";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub name: String,
    pub bytes: u64,
    /// Seconds since 1970.
    pub added: u64,
}

pub struct Library {
    dir: PathBuf,
}

/// A Library file name: no folders, no hidden files, a short plain name.
pub fn valid_name(name: &str) -> bool {
    (1..=120).contains(&name.len())
        && !name.starts_with('.')
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

/// A file name made safe: spaces and other characters become dashes.
pub fn clean_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect();
    while out.starts_with(['.', '-']) {
        out.remove(0);
    }
    out.chars().take(120).collect()
}

impl Library {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("library"),
        }
    }

    pub fn path(&self, name: &str) -> AppResult<PathBuf> {
        if !valid_name(name) {
            return Err(AppError::InvalidSettings(
                "That file name can't be used.".into(),
            ));
        }
        let p = self.dir.join(name);
        if !p.is_file() {
            return Err(AppError::InvalidSettings(
                "That file isn't in the Library any more.".into(),
            ));
        }
        Ok(p)
    }

    pub fn list(&self) -> Vec<Item> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut out: Vec<Item> = entries
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let meta = e.metadata().ok()?;
                (meta.is_file() && valid_name(&name)).then(|| Item {
                    name,
                    bytes: meta.len(),
                    added: meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0),
                })
            })
            .collect();
        out.sort_by_key(|i| i.name.to_lowercase());
        out
    }

    /// Copy a file in. Returns its Library name.
    pub fn add(&self, from: &Path) -> AppResult<String> {
        let meta = std::fs::metadata(from)?;
        if !meta.is_file() {
            return Err(AppError::InvalidSettings("Pick a file.".into()));
        }
        if meta.len() > MAX_BYTES {
            return Err(AppError::InvalidSettings(
                "That file is over 500 MB.".into(),
            ));
        }
        let name = clean_name(
            &from
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
        if !valid_name(&name) {
            return Err(AppError::InvalidSettings(
                "That file name can't be used.".into(),
            ));
        }
        std::fs::create_dir_all(&self.dir)?;
        std::fs::copy(from, self.dir.join(&name))?;
        Ok(name)
    }

    pub fn remove(&self, name: &str) -> AppResult<()> {
        std::fs::remove_file(self.path(name)?)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_adds_lists_and_removes() {
        let root = std::env::temp_dir().join(format!("ps-library-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let src = root.join("My Plugin (pro).zip");
        std::fs::write(&src, "zip").unwrap();
        let lib = Library::new(&root);
        let name = lib.add(&src).unwrap();
        assert_eq!(name, "My-Plugin--pro-.zip");
        assert_eq!(lib.list().len(), 1);
        assert!(lib.path("../x.zip").is_err());
        lib.remove(&name).unwrap();
        assert!(lib.list().is_empty());
        std::fs::remove_dir_all(&root).ok();
        assert!(!valid_name(".hidden"));
        assert!(!valid_name("a/b.zip"));
    }
}
