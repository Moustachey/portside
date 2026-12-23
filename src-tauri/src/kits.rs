//! Kits: a saved copy of a site (its files and database) to start new
//! sites from. Kept in Portside's own data folder, `kits/<id>/`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Kit {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The site it was saved from, and its DDEV type.
    pub from_site: String,
    pub kind: String,
    pub created: u64,
    pub bytes: u64,
    /// Filled in when listed: where the files and database are.
    #[serde(skip_deserializing)]
    pub archive: String,
    #[serde(skip_deserializing)]
    pub database: String,
}

pub fn dir(app_data: &Path) -> PathBuf {
    app_data.join("kits")
}

pub fn valid_id(id: &str) -> bool {
    crate::dbtools::valid_snapshot_name(id)
}

fn fill(mut k: Kit, folder: &Path) -> Kit {
    let files = folder.join("files.tar.gz");
    let db = folder.join("database.sql.gz");
    k.bytes = crate::resources::folder_size(folder);
    k.archive = files.display().to_string();
    k.database = if db.is_file() {
        db.display().to_string()
    } else {
        String::new()
    };
    k
}

/// Kits whose files are complete, newest first.
pub fn list(app_data: &Path) -> Vec<Kit> {
    let Ok(rd) = std::fs::read_dir(dir(app_data)) else {
        return Vec::new();
    };
    let mut out: Vec<Kit> = rd
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let folder = e.path();
            let meta: Kit =
                serde_json::from_str(&std::fs::read_to_string(folder.join("kit.json")).ok()?)
                    .ok()?;
            folder
                .join("files.tar.gz")
                .is_file()
                .then(|| fill(meta, &folder))
        })
        .collect();
    out.sort_by_key(|k| std::cmp::Reverse(k.created));
    out
}

pub fn find(app_data: &Path, id: &str) -> Option<Kit> {
    list(app_data).into_iter().find(|k| k.id == id)
}

/// A free id for a Kit called `name`.
pub fn new_id(app_data: &Path, name: &str) -> String {
    let base = {
        let s = crate::dbtools::slug(name);
        if s.is_empty() {
            "kit".to_string()
        } else {
            s
        }
    };
    let mut id = base.clone();
    let mut n = 2;
    while dir(app_data).join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

pub fn write_meta(folder: &Path, kit: &Kit) -> AppResult<()> {
    std::fs::create_dir_all(folder)?;
    std::fs::write(folder.join("kit.json"), serde_json::to_string_pretty(kit)?)?;
    Ok(())
}

pub fn delete(app_data: &Path, id: &str) -> AppResult<()> {
    if !valid_id(id) {
        return Err(AppError::InvalidSettings(
            "That Kit name isn't valid.".into(),
        ));
    }
    let folder = dir(app_data).join(id);
    if folder.is_dir() {
        std::fs::remove_dir_all(folder)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kits_are_listed_once_their_files_exist() {
        let data = std::env::temp_dir().join(format!("ps-kits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let id = new_id(&data, "My Starter!");
        assert_eq!(id, "my-starter");
        let folder = dir(&data).join(&id);
        write_meta(
            &folder,
            &Kit {
                id: id.clone(),
                name: "My Starter!".into(),
                created: 5,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(list(&data).is_empty());
        std::fs::write(folder.join("files.tar.gz"), "x").unwrap();
        let kits = list(&data);
        assert_eq!(kits.len(), 1);
        assert_eq!(kits[0].database, "");
        assert_eq!(new_id(&data, "My Starter!"), "my-starter-2");
        delete(&data, &id).unwrap();
        assert!(list(&data).is_empty());
        assert!(delete(&data, "../x").is_err());
        std::fs::remove_dir_all(&data).ok();
    }
}
