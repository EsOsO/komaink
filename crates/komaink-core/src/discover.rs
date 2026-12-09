//! Finding volumes inside the paths given by the user.

use std::fs;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::archive::{has_extension, is_image, VolumeSource};
use crate::error::IoContext;
use crate::{Error, Result};

/// A volume found under an input path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveredVolume {
    pub source: VolumeSource,
    /// Directory relative to the output root where the result goes
    /// (mirrors the input folder structure).
    pub rel_dir: PathBuf,
}

fn is_cbz(path: &Path) -> bool {
    has_extension(path, &["cbz"])
}

fn has_images(dir: &Path) -> Result<bool> {
    for entry in fs::read_dir(dir).io_ctx(dir)? {
        let p = entry.io_ctx(dir)?.path();
        if p.is_file() && is_image(&p) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn hidden(name: &std::ffi::OsStr) -> bool {
    let n = name.to_string_lossy();
    n.starts_with('.') || n.ends_with(".sdr") || n == "__MACOSX"
}

/// Finds volumes: a `.cbz` file, a folder of images, or (recursively)
/// every `.cbz` and image folder inside a directory.
pub fn discover(input: &Path) -> Result<Vec<DiscoveredVolume>> {
    if input.is_file() {
        if !is_cbz(input) {
            return Err(Error::Input(format!(
                "{}: unsupported file type (expected .cbz or a folder)",
                input.display()
            )));
        }
        return Ok(vec![DiscoveredVolume {
            source: VolumeSource::cbz(input),
            rel_dir: PathBuf::new(),
        }]);
    }
    if !input.is_dir() {
        return Err(Error::Input(format!(
            "{}: no such file or directory",
            input.display()
        )));
    }
    if has_images(input)? {
        return Ok(vec![DiscoveredVolume {
            source: VolumeSource::directory(input),
            rel_dir: PathBuf::new(),
        }]);
    }
    let mut found = Vec::new();
    let walker = WalkDir::new(input)
        .min_depth(1)
        .sort_by(|a, b| {
            natord::compare_ignore_case(
                &a.file_name().to_string_lossy(),
                &b.file_name().to_string_lossy(),
            )
        })
        .into_iter()
        .filter_entry(|e| !hidden(e.file_name()));
    for entry in walker {
        let entry = entry.map_err(|e| Error::Input(format!("{}: {e}", input.display())))?;
        let path = entry.path();
        let rel_parent = path
            .parent()
            .and_then(|p| p.strip_prefix(input).ok())
            .unwrap_or(Path::new(""))
            .to_path_buf();
        if entry.file_type().is_file() && is_cbz(path) {
            found.push(DiscoveredVolume {
                source: VolumeSource::cbz(path),
                rel_dir: rel_parent,
            });
        } else if entry.file_type().is_dir() && has_images(path)? {
            found.push(DiscoveredVolume {
                source: VolumeSource::directory(path),
                rel_dir: rel_parent,
            });
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_cbz_and_image_folders_recursively() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        fs::create_dir_all(root.join("Series A/Vol 2")).unwrap();
        fs::create_dir_all(root.join(".hidden")).unwrap();
        fs::write(root.join("Series A/Vol 10.cbz"), b"").unwrap();
        fs::write(root.join("Series A/Vol 2/001.jpg"), b"").unwrap();
        fs::write(root.join(".hidden/x.cbz"), b"").unwrap();
        fs::write(root.join("notes.txt"), b"").unwrap();
        let found = discover(root).unwrap();
        let names: Vec<_> = found
            .iter()
            .map(|v| (v.source.stem(), v.rel_dir.clone()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("Vol 2".to_string(), PathBuf::from("Series A")),
                ("Vol 10".to_string(), PathBuf::from("Series A")),
            ]
        );
    }

    #[test]
    fn image_folder_is_a_single_volume() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("001.png"), b"").unwrap();
        let found = discover(d.path()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].source.kind, crate::archive::VolumeKind::Directory);
    }
}
