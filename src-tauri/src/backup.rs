//! New sites from a backup (a code archive plus a database file) and
//! copies of existing sites. Archives are unpacked by Portside itself,
//! and every path is checked to stay inside the new site's folder.

use std::path::{Component, Path, PathBuf};

use crate::error::{AppError, AppResult};

/// Archives Portside can unpack.
pub fn archive_kind(file: &str) -> Option<&'static str> {
    let f = file.to_ascii_lowercase();
    if f.ends_with(".zip") {
        Some("zip")
    } else if f.ends_with(".tar.gz") || f.ends_with(".tgz") {
        Some("tgz")
    } else if f.ends_with(".tar") {
        Some("tar")
    } else {
        None
    }
}

/// A relative path from an archive that stays inside the folder.
fn safe(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// When every entry sits under one top folder ("site/..."), that folder is
/// dropped so the files land in the site folder itself.
pub fn common_root(paths: &[PathBuf]) -> Option<PathBuf> {
    let first = paths.first()?.components().next()?;
    let root = PathBuf::from(first.as_os_str());
    let all_inside = paths.iter().all(|p| p.starts_with(&root));
    let has_children = paths.iter().any(|p| p != &root);
    (all_inside && has_children).then_some(root)
}

fn place(dest: &Path, rel: &Path, root: Option<&Path>) -> Option<PathBuf> {
    let rel = match root {
        Some(r) => rel.strip_prefix(r).ok()?,
        None => rel,
    };
    (!rel.as_os_str().is_empty()).then(|| dest.join(rel))
}

/// Unpack `archive` into `dest`. With `strip_root`, a single top folder
/// holding everything is dropped (backups often have one). Returns how
/// many files were written.
pub fn extract(archive: &Path, dest: &Path, strip_root: bool) -> AppResult<usize> {
    let name = archive.to_string_lossy();
    let kind = archive_kind(&name)
        .ok_or_else(|| AppError::InvalidSettings("Pick a .zip, .tar.gz or .tar file.".into()))?;
    let bad =
        || AppError::Fix("That archive couldn't be opened. Check the file and try again.".into());
    let mut count = 0;
    if kind == "zip" {
        let file = std::fs::File::open(archive)?;
        let mut zip = zip::ZipArchive::new(file).map_err(|_| bad())?;
        let mut paths = Vec::new();
        for i in 0..zip.len() {
            if let Some(p) = zip.by_index(i).ok().and_then(|f| f.enclosed_name()) {
                paths.push(p);
            }
        }
        let root = common_root(&paths).filter(|_| strip_root);
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(|_| bad())?;
            let Some(rel) = f.enclosed_name().and_then(|p| safe(&p)) else {
                continue;
            };
            let Some(target) = place(dest, &rel, root.as_deref()) else {
                continue;
            };
            if f.is_dir() {
                std::fs::create_dir_all(&target)?;
            } else if f.is_file() {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out = std::fs::File::create(&target)?;
                std::io::copy(&mut f, &mut out)?;
                count += 1;
            }
        }
    } else {
        let open = || -> AppResult<tar::Archive<Box<dyn std::io::Read>>> {
            let file = std::fs::File::open(archive)?;
            let reader: Box<dyn std::io::Read> = if kind == "tgz" {
                Box::new(flate2::read::GzDecoder::new(file))
            } else {
                Box::new(file)
            };
            Ok(tar::Archive::new(reader))
        };
        let mut paths = Vec::new();
        for e in open()?.entries().map_err(|_| bad())? {
            let e = e.map_err(|_| bad())?;
            if let Some(p) = e.path().ok().and_then(|p| safe(&p)) {
                paths.push(p);
            }
        }
        let root = common_root(&paths).filter(|_| strip_root);
        for e in open()?.entries().map_err(|_| bad())? {
            let mut e = e.map_err(|_| bad())?;
            let Some(rel) = e.path().ok().and_then(|p| safe(&p)) else {
                continue;
            };
            let Some(target) = place(dest, &rel, root.as_deref()) else {
                continue;
            };
            let kind = e.header().entry_type();
            if kind.is_dir() {
                std::fs::create_dir_all(&target)?;
            } else if kind.is_file() {
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let mut out = std::fs::File::create(&target)?;
                std::io::copy(&mut e, &mut out)?;
                count += 1;
            }
        }
    }
    Ok(count)
}

/// A single database dump at the top of an unpacked backup, if there is one.
pub fn find_dump(dir: &Path) -> Option<PathBuf> {
    let dumps: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
        .filter(|p| {
            let n = p.to_string_lossy().to_ascii_lowercase();
            n.ends_with(".sql") || n.ends_with(".sql.gz")
        })
        .collect();
    (dumps.len() == 1).then(|| dumps[0].clone())
}

/// Folders and files a copy of a site leaves out: DDEV's own per-site
/// state, which the copy makes fresh.
fn skip_in_copy(rel: &Path) -> bool {
    let s = rel.to_string_lossy().replace('\\', "/");
    s == ".ddev/db_snapshots"
        || s == ".ddev/mutagen"
        || s == ".ddev/.importdb"
        || s.starts_with(".ddev/.ddev-docker-compose")
        || s.starts_with(".ddev/.webimageBuild")
        || s.starts_with(".ddev/.dbimageBuild")
}

/// Copy a site's files to a new folder. Returns how many files were copied.
pub fn copy_site(from: &Path, to: &Path) -> AppResult<usize> {
    fn walk(from: &Path, to: &Path, root: &Path, count: &mut usize) -> AppResult<()> {
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            let path = entry.path();
            let rel = path.strip_prefix(root).unwrap_or(&path);
            if skip_in_copy(rel) {
                continue;
            }
            let target = to.join(entry.file_name());
            let meta = std::fs::symlink_metadata(&path)?;
            if meta.file_type().is_symlink() {
                #[cfg(unix)]
                {
                    let link = std::fs::read_link(&path)?;
                    std::os::unix::fs::symlink(link, &target)?;
                }
                continue;
            }
            if meta.is_dir() {
                std::fs::create_dir_all(&target)?;
                walk(&path, &target, root, count)?;
            } else {
                std::fs::copy(&path, &target)?;
                *count += 1;
            }
        }
        Ok(())
    }
    let mut count = 0;
    walk(from, to, from, &mut count)?;
    Ok(count)
}

/// Pack a site's files into a .tar.gz (without DDEV's own state), for a
/// Kit. Returns how many files went in.
pub fn archive_site(from: &Path, to: &Path) -> AppResult<usize> {
    fn walk(
        b: &mut tar::Builder<flate2::write::GzEncoder<std::fs::File>>,
        dir: &Path,
        root: &Path,
        count: &mut usize,
    ) -> AppResult<()> {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            if skip_in_copy(&rel) {
                continue;
            }
            let meta = std::fs::symlink_metadata(&path)?;
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                walk(b, &path, root, count)?;
            } else {
                b.append_path_with_name(&path, &rel)?;
                *count += 1;
            }
        }
        Ok(())
    }
    let file = std::fs::File::create(to)?;
    let gz = flate2::write::GzEncoder::new(file, flate2::Compression::default());
    let mut b = tar::Builder::new(gz);
    let mut count = 0;
    walk(&mut b, from, from, &mut count)?;
    b.into_inner()?.finish()?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ps-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn paths_stay_inside() {
        assert!(safe(Path::new("../etc/passwd")).is_none());
        assert!(safe(Path::new("/etc/passwd")).is_none());
        assert_eq!(safe(Path::new("./a/b.txt")), Some(PathBuf::from("a/b.txt")));
        let one = vec![
            PathBuf::from("site"),
            PathBuf::from("site/index.php"),
            PathBuf::from("site/wp/x"),
        ];
        assert_eq!(common_root(&one), Some(PathBuf::from("site")));
        let many = vec![PathBuf::from("index.php"), PathBuf::from("db.sql")];
        assert_eq!(common_root(&many), None);
        assert_eq!(archive_kind("Backup.TAR.GZ"), Some("tgz"));
        assert_eq!(archive_kind("x.rar"), None);
    }

    #[test]
    fn zip_backups_unpack_without_their_top_folder() {
        let d = tmp("zip");
        let archive = d.join("b.zip");
        {
            let f = std::fs::File::create(&archive).unwrap();
            let mut z = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("mysite/index.php", opts).unwrap();
            std::io::Write::write_all(&mut z, b"<?php").unwrap();
            z.start_file("mysite/dump.sql", opts).unwrap();
            std::io::Write::write_all(&mut z, b"-- sql").unwrap();
            z.finish().unwrap();
        }
        let dest = d.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        assert_eq!(extract(&archive, &dest, true).unwrap(), 2);
        assert!(dest.join("index.php").is_file());
        assert_eq!(find_dump(&dest), Some(dest.join("dump.sql")));
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn kit_archives_unpack_again() {
        let d = tmp("kit");
        let src = d.join("a");
        std::fs::create_dir_all(src.join("wp")).unwrap();
        std::fs::create_dir_all(src.join(".ddev/db_snapshots")).unwrap();
        std::fs::write(src.join("wp/index.php"), "<?php").unwrap();
        std::fs::write(src.join(".ddev/db_snapshots/x.gz"), "x").unwrap();
        let tgz = d.join("files.tar.gz");
        assert_eq!(archive_site(&src, &tgz).unwrap(), 1);
        let out = d.join("out");
        std::fs::create_dir_all(&out).unwrap();
        assert_eq!(extract(&tgz, &out, false).unwrap(), 1);
        assert!(out.join("wp/index.php").is_file());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn copies_leave_out_ddev_state() {
        let d = tmp("copy");
        let src = d.join("a");
        std::fs::create_dir_all(src.join(".ddev/db_snapshots")).unwrap();
        std::fs::write(src.join(".ddev/config.yaml"), "name: a\n").unwrap();
        std::fs::write(src.join(".ddev/db_snapshots/s.gz"), "x").unwrap();
        std::fs::write(src.join("index.php"), "<?php").unwrap();
        let dst = d.join("b");
        std::fs::create_dir_all(&dst).unwrap();
        assert_eq!(copy_site(&src, &dst).unwrap(), 2);
        assert!(dst.join(".ddev/config.yaml").is_file());
        assert!(!dst.join(".ddev/db_snapshots").exists());
        std::fs::remove_dir_all(&d).ok();
    }
}
