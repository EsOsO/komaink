//! Reading volumes (CBZ or image folders) and writing CBZ files.

use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::error::{IoContext, ZipContext};
use crate::Result;

pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "bmp"];
pub const COMIC_INFO: &str = "ComicInfo.xml";

pub fn has_extension(path: &Path, exts: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

pub fn is_image(path: &Path) -> bool {
    has_extension(path, IMAGE_EXTENSIONS)
}

/// Hidden files and macOS resource forks are never pages.
fn is_junk(name: &str) -> bool {
    name.split(['/', '\\'])
        .any(|c| c.starts_with('.') || c == "__MACOSX" || c.eq_ignore_ascii_case("thumbs.db"))
}

fn natural_sort(names: &mut [String]) {
    names.sort_by(|a, b| natord::compare_ignore_case(a, b));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VolumeKind {
    Cbz,
    Directory,
}

/// A volume to convert.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VolumeSource {
    pub path: PathBuf,
    pub kind: VolumeKind,
}

/// An encoded page read from a volume.
pub struct RawPage {
    pub name: String,
    pub data: Vec<u8>,
}

pub struct LoadedVolume {
    pub pages: Vec<RawPage>,
    pub comic_info: Option<String>,
    pub bytes_in: u64,
}

impl VolumeSource {
    pub fn cbz(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            kind: VolumeKind::Cbz,
        }
    }

    pub fn directory(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            kind: VolumeKind::Directory,
        }
    }

    /// Name used for the output file.
    pub fn stem(&self) -> String {
        let name = match self.kind {
            VolumeKind::Cbz => self.path.file_stem(),
            VolumeKind::Directory => self.path.file_name(),
        };
        name.map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "volume".into())
    }

    fn dir_images(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.path).io_ctx(&self.path)? {
            let entry = entry.io_ctx(&self.path)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_file() && is_image(Path::new(&name)) && !is_junk(&name) {
                names.push(name);
            }
        }
        natural_sort(&mut names);
        Ok(names)
    }

    fn open_zip(&self) -> Result<ZipArchive<File>> {
        let file = File::open(&self.path).io_ctx(&self.path)?;
        ZipArchive::new(file).zip_ctx(&self.path)
    }

    fn zip_images(zip: &ZipArchive<File>) -> Vec<String> {
        let mut names: Vec<String> = zip
            .file_names()
            .filter(|n| !n.ends_with('/') && is_image(Path::new(n)) && !is_junk(n))
            .map(String::from)
            .collect();
        natural_sort(&mut names);
        names
    }

    fn zip_comic_info_name(zip: &ZipArchive<File>) -> Option<String> {
        zip.file_names()
            .filter(|n| !is_junk(n))
            .find(|n| {
                Path::new(n)
                    .file_name()
                    .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(COMIC_INFO))
            })
            .map(String::from)
    }

    /// Lists page names in reading order without decoding them.
    pub fn page_names(&self) -> Result<Vec<String>> {
        match self.kind {
            VolumeKind::Directory => self.dir_images(),
            VolumeKind::Cbz => Ok(Self::zip_images(&self.open_zip()?)),
        }
    }

    /// Reads only the ComicInfo.xml of the volume, if any.
    pub fn read_comic_info(&self) -> Result<Option<String>> {
        match self.kind {
            VolumeKind::Directory => {
                let p = self.path.join(COMIC_INFO);
                if p.is_file() {
                    let bytes = fs::read(&p).io_ctx(&p)?;
                    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
                } else {
                    Ok(None)
                }
            }
            VolumeKind::Cbz => {
                let mut zip = self.open_zip()?;
                let Some(name) = Self::zip_comic_info_name(&zip) else {
                    return Ok(None);
                };
                let mut bytes = Vec::new();
                zip.by_name(&name)
                    .zip_ctx(&self.path)?
                    .read_to_end(&mut bytes)
                    .io_ctx(&self.path)?;
                Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
            }
        }
    }

    /// Loads all (still encoded) pages in reading order.
    pub fn load(&self) -> Result<LoadedVolume> {
        let comic_info = self.read_comic_info()?;
        match self.kind {
            VolumeKind::Directory => {
                let mut bytes_in = 0;
                let pages = self
                    .dir_images()?
                    .into_iter()
                    .map(|name| {
                        let p = self.path.join(&name);
                        let data = fs::read(&p).io_ctx(&p)?;
                        bytes_in += data.len() as u64;
                        Ok(RawPage { name, data })
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(LoadedVolume {
                    pages,
                    comic_info,
                    bytes_in,
                })
            }
            VolumeKind::Cbz => {
                let bytes_in = fs::metadata(&self.path).io_ctx(&self.path)?.len();
                let mut zip = self.open_zip()?;
                let names = Self::zip_images(&zip);
                let mut pages = Vec::with_capacity(names.len());
                for name in names {
                    let mut entry = zip.by_name(&name).zip_ctx(&self.path)?;
                    let mut data = Vec::with_capacity(entry.size() as usize);
                    entry.read_to_end(&mut data).io_ctx(&self.path)?;
                    pages.push(RawPage { name, data });
                }
                Ok(LoadedVolume {
                    pages,
                    comic_info,
                    bytes_in,
                })
            }
        }
    }

    /// Cheap fingerprint of the input (names, sizes and modification times).
    pub fn fingerprint(&self) -> Result<String> {
        fn stamp(p: &Path) -> Result<String> {
            let m = fs::metadata(p).io_ctx(p)?;
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            Ok(format!("{}:{}", m.len(), mtime))
        }
        match self.kind {
            VolumeKind::Cbz => Ok(format!("cbz:{}:{}", self.stem(), stamp(&self.path)?)),
            VolumeKind::Directory => {
                let mut s = format!("dir:{}", self.stem());
                let mut names = self.dir_images()?;
                names.push(COMIC_INFO.into());
                for name in names {
                    let p = self.path.join(&name);
                    if p.exists() {
                        s.push_str(&format!("|{name}:{}", stamp(&p)?));
                    }
                }
                Ok(s)
            }
        }
    }
}

/// A page ready to be stored in the output CBZ.
pub struct OutputPage {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Writes a CBZ atomically (temp file + rename). Returns the final size.
pub fn write_cbz(
    path: &Path,
    comic_info: Option<&str>,
    pages: &[OutputPage],
    comment: &str,
) -> Result<u64> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).io_ctx(parent)?;
    }
    let tmp = path.with_extension("cbz.part");
    {
        let file = File::create(&tmp).io_ctx(&tmp)?;
        let mut zip = ZipWriter::new(BufWriter::new(file));
        zip.set_comment(comment.to_string());
        if let Some(xml) = comic_info {
            let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
            zip.start_file(COMIC_INFO, opts).zip_ctx(&tmp)?;
            zip.write_all(xml.as_bytes()).io_ctx(&tmp)?;
        }
        // Images are already compressed: storing them is faster and loses nothing.
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for page in pages {
            zip.start_file(page.name.as_str(), opts).zip_ctx(&tmp)?;
            zip.write_all(&page.bytes).io_ctx(&tmp)?;
        }
        let mut writer = zip.finish().zip_ctx(&tmp)?;
        writer.flush().io_ctx(&tmp)?;
    }
    fs::rename(&tmp, path).io_ctx(path)?;
    Ok(fs::metadata(path).io_ctx(path)?.len())
}

/// Reads the archive comment of an existing CBZ (used for cache markers).
pub fn read_cbz_comment(path: &Path) -> Option<String> {
    let zip = ZipArchive::new(File::open(path).ok()?).ok()?;
    Some(String::from_utf8_lossy(zip.comment()).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("sub/vol.cbz");
        let pages = vec![
            OutputPage {
                name: "10.png".into(),
                bytes: vec![1],
            },
            OutputPage {
                name: "2.png".into(),
                bytes: vec![2, 3],
            },
        ];
        write_cbz(&out, Some("<ComicInfo/>"), &pages, "komaink:abc").unwrap();
        assert_eq!(read_cbz_comment(&out).as_deref(), Some("komaink:abc"));
        let src = VolumeSource::cbz(&out);
        assert_eq!(src.page_names().unwrap(), vec!["2.png", "10.png"]);
        let loaded = src.load().unwrap();
        assert_eq!(loaded.comic_info.as_deref(), Some("<ComicInfo/>"));
        assert_eq!(loaded.pages[0].data, vec![2, 3]);
    }

    #[test]
    fn junk_files_are_ignored() {
        assert!(is_junk("__MACOSX/a.png"));
        assert!(is_junk("ch1/.hidden.png"));
        assert!(!is_junk("ch1/001.png"));
    }
}
