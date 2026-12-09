//! ComicInfo.xml handling, CLI metadata overrides, output naming and KOReader sidecars.

mod comicinfo;
mod filename;
pub mod koreader;

pub use comicinfo::{ComicInfo, PageInfo};
pub use filename::{infer_from_filename, FilenameMeta};

use serde::{Deserialize, Serialize};

use crate::page::ReadingDirection;

/// How the reading direction is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DirectionChoice {
    /// From ComicInfo `Manga` field, right-to-left when unknown.
    #[default]
    Auto,
    Rtl,
    Ltr,
}

/// Resolves the direction: explicit choice > ComicInfo `Manga` > right-to-left (manga default).
pub fn resolve_direction(choice: DirectionChoice, info: &ComicInfo) -> ReadingDirection {
    match choice {
        DirectionChoice::Rtl => ReadingDirection::Rtl,
        DirectionChoice::Ltr => ReadingDirection::Ltr,
        DirectionChoice::Auto => match info.get("Manga") {
            Some(m) if m.eq_ignore_ascii_case("No") => ReadingDirection::Ltr,
            _ => ReadingDirection::Rtl,
        },
    }
}

/// Metadata values forced by the user.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MetadataOverrides {
    pub series: Option<String>,
    pub title: Option<String>,
    pub volume: Option<String>,
    pub number: Option<String>,
    pub writer: Option<String>,
    pub penciller: Option<String>,
    pub publisher: Option<String>,
    pub year: Option<String>,
    pub language: Option<String>,
    pub genre: Option<String>,
    pub summary: Option<String>,
}

impl MetadataOverrides {
    pub fn apply(&self, info: &mut ComicInfo) {
        let fields = [
            ("Series", &self.series),
            ("Title", &self.title),
            ("Volume", &self.volume),
            ("Number", &self.number),
            ("Writer", &self.writer),
            ("Penciller", &self.penciller),
            ("Publisher", &self.publisher),
            ("Year", &self.year),
            ("LanguageISO", &self.language),
            ("Genre", &self.genre),
            ("Summary", &self.summary),
        ];
        for (tag, value) in fields {
            if let Some(v) = value {
                info.set(tag, v);
            }
        }
    }
}

fn sanitize_component(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| {
            if "\\:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = cleaned.trim_matches(|c: char| c == '.' || c.is_whitespace());
    cleaned.to_string()
}

/// Renders an output name template such as `{series}/{series}[ v{volume:02}][ c{number:03}]`.
///
/// Placeholders: `stem`, `series`, `title`, `volume`, `number`, `writer`,
/// `publisher`, `year`. A `:0N` suffix zero-pads numbers. Text in `[...]` is
/// kept only when all placeholders inside it have a value. `/` creates
/// sub-folders (handy to group volumes by series for KOReader).
/// Returns the relative path without extension.
pub fn render_name(template: &str, info: &ComicInfo, stem: &str) -> std::path::PathBuf {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('[') {
        out.push_str(&render_segment(&rest[..open], info, stem).0);
        let after = &rest[open + 1..];
        match after.find(']') {
            Some(close) => {
                let (text, complete) = render_segment(&after[..close], info, stem);
                if complete {
                    out.push_str(&text);
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(&render_segment(rest, info, stem).0);
    let path: std::path::PathBuf = out
        .split('/')
        .map(sanitize_component)
        .filter(|c| !c.is_empty())
        .collect();
    if path.as_os_str().is_empty() {
        std::path::PathBuf::from(sanitize_component(stem))
    } else {
        path
    }
}

/// Renders placeholders; the flag is false when any placeholder was empty.
fn render_segment(template: &str, info: &ComicInfo, stem: &str) -> (String, bool) {
    let mut out = String::new();
    let mut complete = true;
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '{' {
            out.push(c);
            continue;
        }
        let mut token = String::new();
        let mut closed = false;
        for t in chars.by_ref() {
            if t == '}' {
                closed = true;
                break;
            }
            token.push(t);
        }
        if !closed {
            out.push('{');
            out.push_str(&token);
            break;
        }
        let (key, spec) = token.split_once(':').unwrap_or((&token, ""));
        let value = match key.trim() {
            "stem" => Some(stem.to_string()),
            "series" => info.get("Series").map(String::from),
            "title" => info.get("Title").map(String::from),
            "volume" => info.get("Volume").map(String::from),
            "number" => info.get("Number").map(String::from),
            "writer" => info.get("Writer").map(String::from),
            "publisher" => info.get("Publisher").map(String::from),
            "year" => info.get("Year").map(String::from),
            _ => {
                out.push('{');
                out.push_str(&token);
                out.push('}');
                continue;
            }
        };
        let value = value.unwrap_or_default();
        if value.trim().is_empty() {
            complete = false;
        }
        let width: usize = spec.trim_start_matches('0').parse().unwrap_or(0);
        out.push_str(&pad_number(&value, width));
    }
    (out, complete)
}

/// Zero-pads the integer part of `7` or `7.5` to `width` digits.
fn pad_number(value: &str, width: usize) -> String {
    let (int, frac) = value.split_once('.').unwrap_or((value, ""));
    match int.parse::<u64>() {
        Ok(n) if width > 0 && frac.chars().all(|c| c.is_ascii_digit()) => {
            if frac.is_empty() {
                format!("{n:0width$}")
            } else {
                format!("{n:0width$}.{frac}")
            }
        }
        _ => value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn naming_template() {
        let mut info = ComicInfo::default();
        info.set("Series", "One: Piece");
        info.set("Volume", "3");
        let p = render_name("{series}/{series} v{volume:02} {unknown}", &info, "x");
        assert_eq!(
            p,
            std::path::PathBuf::from("One_ Piece/One_ Piece v03 {unknown}")
        );
        assert_eq!(
            render_name("{title}", &info, "stem"),
            std::path::PathBuf::from("stem")
        );
        assert_eq!(
            render_name("../{stem}", &info, "a"),
            std::path::PathBuf::from("a")
        );
        assert_eq!(
            render_name("{series}[ v{volume:02}][ c{number:03}]", &info, "x"),
            std::path::PathBuf::from("One_ Piece v03")
        );
        info.set("Number", "43.5");
        assert_eq!(
            render_name("[v{volume:02} ]c{number:03}", &info, "x"),
            std::path::PathBuf::from("v03 c043.5")
        );
    }

    #[test]
    fn direction_resolution() {
        let mut info = ComicInfo::default();
        assert_eq!(
            resolve_direction(DirectionChoice::Auto, &info),
            ReadingDirection::Rtl
        );
        info.set("Manga", "No");
        assert_eq!(
            resolve_direction(DirectionChoice::Auto, &info),
            ReadingDirection::Ltr
        );
        assert_eq!(
            resolve_direction(DirectionChoice::Rtl, &info),
            ReadingDirection::Rtl
        );
    }
}
