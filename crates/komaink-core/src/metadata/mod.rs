//! ComicInfo.xml handling, CLI metadata overrides, output naming and KOReader sidecars.

mod comicinfo;
pub mod koreader;

pub use comicinfo::{ComicInfo, PageInfo};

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

/// Renders an output name template such as `{series}/{series} v{volume:02}`.
///
/// Placeholders: `stem`, `series`, `title`, `volume`, `number`, `writer`,
/// `publisher`, `year`. A `:0N` suffix zero-pads numbers. `/` creates
/// sub-folders (handy to group volumes by series for KOReader).
/// Returns the relative path without extension.
pub fn render_name(template: &str, info: &ComicInfo, stem: &str) -> std::path::PathBuf {
    let mut out = String::new();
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
        let width: usize = spec.trim_start_matches('0').parse().unwrap_or(0);
        match value.parse::<u64>() {
            Ok(n) if width > 0 => out.push_str(&format!("{n:0width$}")),
            _ => out.push_str(&value),
        }
    }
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
