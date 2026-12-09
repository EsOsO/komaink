//! Best-effort metadata inference from common scanlation/digital file names,
//! e.g. `Chainsaw Man v01 (2020) (Digital) (1r0n)` or `Tower Dungeon c011 (2024)`.

use super::ComicInfo;

/// Metadata guessed from a volume file name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FilenameMeta {
    pub series: Option<String>,
    pub volume: Option<String>,
    pub number: Option<String>,
    pub year: Option<String>,
}

fn normalize_number(digits: &str) -> String {
    let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
    let int = int.trim_start_matches('0');
    let int = if int.is_empty() { "0" } else { int };
    if frac.is_empty() {
        int.to_string()
    } else {
        format!("{int}.{frac}")
    }
}

fn is_number(s: &str) -> bool {
    let (int, frac) = s.split_once('.').unwrap_or((s, ""));
    !int.is_empty()
        && int.chars().all(|c| c.is_ascii_digit())
        && frac.chars().all(|c| c.is_ascii_digit())
}

/// `v01`, `vol01`, `vol.01`, `volume01` -> `1`.
fn volume_token(tok: &str) -> Option<String> {
    let lower = tok.to_ascii_lowercase();
    ["volume", "vol.", "vol", "v"].iter().find_map(|p| {
        lower
            .strip_prefix(p)
            .filter(|rest| is_number(rest))
            .map(normalize_number)
    })
}

/// `c011`, `ch.11`, `#11`, `011` -> `11`.
fn chapter_token(tok: &str) -> Option<String> {
    let lower = tok.to_ascii_lowercase();
    ["chapter", "ch.", "ch", "c", "#", ""].iter().find_map(|p| {
        lower
            .strip_prefix(p)
            .filter(|rest| is_number(rest))
            .map(normalize_number)
    })
}

/// Removes `(...)`, `[...]`, `{...}` groups, returning the remaining text and
/// the first 4-digit year found inside parentheses.
fn strip_groups(stem: &str) -> (String, Option<String>) {
    let mut out = String::new();
    let mut year = None;
    let mut depth = 0usize;
    let mut group = String::new();
    for c in stem.chars() {
        match c {
            '(' | '[' | '{' => {
                depth += 1;
                group.clear();
            }
            ')' | ']' | '}' if depth > 0 => {
                depth -= 1;
                let g = group.trim();
                if c == ')'
                    && year.is_none()
                    && g.len() == 4
                    && (g.starts_with("19") || g.starts_with("20"))
                    && g.chars().all(|c| c.is_ascii_digit())
                {
                    year = Some(g.to_string());
                }
                out.push(' ');
            }
            _ if depth > 0 => group.push(c),
            _ => out.push(c),
        }
    }
    (out, year)
}

/// Guesses series, volume, chapter number and year from a file stem.
pub fn infer_from_filename(stem: &str) -> FilenameMeta {
    let (text, year) = strip_groups(stem);
    let text = text.replace('_', " ");
    let tokens: Vec<&str> = text
        .split_whitespace()
        .filter(|t| !t.chars().all(|c| c == '-'))
        .collect();

    let mut meta = FilenameMeta {
        year,
        ..Default::default()
    };
    // The series is everything before the first volume/chapter marker; a bare
    // number only counts as chapter when it is the last numeric token, so that
    // names like `Kaiju No. 8 012` keep their digits in the series.
    let vol_idx = tokens
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, t)| volume_token(t).is_some())
        .map(|(i, _)| i);
    let search_from = vol_idx.map_or(1, |i| i + 1);
    let chap_idx = tokens
        .iter()
        .enumerate()
        .skip(search_from)
        .rev()
        .find(|(_, t)| chapter_token(t).is_some())
        .map(|(i, _)| i);
    if let Some(i) = vol_idx {
        meta.volume = volume_token(tokens[i]);
    }
    if let Some(i) = chap_idx {
        meta.number = chapter_token(tokens[i]);
    }
    let series_end = vol_idx.or(chap_idx).unwrap_or(tokens.len());
    let series = tokens[..series_end]
        .join(" ")
        .trim_end_matches([' ', '-', ',', '.'])
        .trim()
        .to_string();
    if !series.is_empty() {
        meta.series = Some(series);
    }
    meta
}

impl FilenameMeta {
    /// Fills fields missing from `info` (existing ComicInfo values win).
    pub fn fill_missing(&self, info: &mut ComicInfo) {
        let fields = [
            ("Series", &self.series),
            ("Volume", &self.volume),
            ("Number", &self.number),
            ("Year", &self.year),
        ];
        for (tag, value) in fields {
            if let Some(v) = value {
                if info.get(tag).map_or(true, |s| s.trim().is_empty()) {
                    info.set(tag, v);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(
        series: &str,
        volume: Option<&str>,
        number: Option<&str>,
        year: Option<&str>,
    ) -> FilenameMeta {
        FilenameMeta {
            series: Some(series.into()),
            volume: volume.map(Into::into),
            number: number.map(Into::into),
            year: year.map(Into::into),
        }
    }

    #[test]
    fn common_patterns() {
        assert_eq!(
            infer_from_filename("Chainsaw Man v01 (2020) (Digital) (1r0n) (f3)"),
            m("Chainsaw Man", Some("1"), None, Some("2020"))
        );
        assert_eq!(
            infer_from_filename("Chainsaw Man 176 (2024) (Digital) (1r0n)"),
            m("Chainsaw Man", None, Some("176"), Some("2024"))
        );
        assert_eq!(
            infer_from_filename("Tower Dungeon c011 (2024) (Digital) (JDS)"),
            m("Tower Dungeon", None, Some("11"), Some("2024"))
        );
        assert_eq!(
            infer_from_filename("Dandadan 220"),
            m("Dandadan", None, Some("220"), None)
        );
        assert_eq!(
            infer_from_filename("[Group] One Piece - Vol.05 Ch.043.5"),
            m("One Piece", Some("5"), Some("43.5"), None)
        );
        assert_eq!(
            infer_from_filename("Kaiju No. 8 012"),
            m("Kaiju No. 8", None, Some("12"), None)
        );
    }

    #[test]
    fn no_numbers_and_comicinfo_precedence() {
        assert_eq!(
            infer_from_filename("Oneshot (2019)"),
            FilenameMeta {
                series: Some("Oneshot".into()),
                year: Some("2019".into()),
                ..Default::default()
            }
        );
        let mut info = ComicInfo::default();
        info.set("Series", "Real Name");
        infer_from_filename("File Name v02").fill_missing(&mut info);
        assert_eq!(info.get("Series"), Some("Real Name"));
        assert_eq!(info.get("Volume"), Some("2"));
    }
}
