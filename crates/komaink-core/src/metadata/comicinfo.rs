use quick_xml::escape::{escape, unescape};
use quick_xml::events::Event;
use quick_xml::Reader;

use crate::{Error, Result};

#[derive(Clone, Debug, PartialEq)]
struct Field {
    tag: String,
    value: String,
    /// Value contains nested XML and is written back verbatim.
    raw: bool,
}

/// One `<Page>` entry of ComicInfo.
#[derive(Clone, Debug, PartialEq)]
pub struct PageInfo {
    pub image: usize,
    pub width: u32,
    pub height: u32,
    pub size: u64,
    pub front_cover: bool,
    pub double: bool,
}

/// ComicInfo.xml document preserving unknown fields and their order.
/// The `<Pages>` element is regenerated on write.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComicInfo {
    fields: Vec<Field>,
    pub pages: Vec<PageInfo>,
}

fn xml_err(e: impl std::fmt::Display) -> Error {
    Error::ComicInfo(e.to_string())
}

impl ComicInfo {
    pub fn parse(xml: &str) -> Result<Self> {
        let xml = xml.trim_start_matches('\u{feff}');
        let mut reader = Reader::from_str(xml);
        reader.config_mut().trim_text(true);
        let mut info = Self::default();
        let mut depth = 0usize;
        let mut seen_root = false;
        loop {
            match reader.read_event().map_err(xml_err)? {
                Event::Start(e) => {
                    if depth == 0 {
                        if e.local_name().as_ref() != b"ComicInfo" {
                            return Err(Error::ComicInfo("root element is not <ComicInfo>".into()));
                        }
                        seen_root = true;
                        depth = 1;
                        continue;
                    }
                    let tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                    if tag == "Pages" {
                        reader.read_to_end(e.name()).map_err(xml_err)?;
                        continue;
                    }
                    let text = reader.read_text(e.name()).map_err(xml_err)?;
                    let raw = text.contains('<');
                    let value = if raw {
                        text.trim().to_string()
                    } else {
                        unescape(&text).map_err(xml_err)?.trim().to_string()
                    };
                    info.fields.push(Field { tag, value, raw });
                }
                Event::Empty(e) => {
                    if depth == 0 && e.local_name().as_ref() == b"ComicInfo" {
                        seen_root = true;
                    } else if depth == 1 && e.local_name().as_ref() != b"Pages" {
                        let tag = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                        info.fields.push(Field {
                            tag,
                            value: String::new(),
                            raw: false,
                        });
                    }
                }
                Event::End(_) => depth = depth.saturating_sub(1),
                Event::Eof => break,
                _ => {}
            }
        }
        if !seen_root {
            return Err(Error::ComicInfo("missing <ComicInfo> root element".into()));
        }
        Ok(info)
    }

    pub fn get(&self, tag: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|f| f.tag == tag)
            .map(|f| f.value.as_str())
            .filter(|v| !v.is_empty())
    }

    pub fn set(&mut self, tag: &str, value: &str) {
        match self.fields.iter_mut().find(|f| f.tag == tag) {
            Some(f) => {
                f.value = value.to_string();
                f.raw = false;
            }
            None => self.fields.push(Field {
                tag: tag.to_string(),
                value: value.to_string(),
                raw: false,
            }),
        }
    }

    pub fn to_xml(&self) -> String {
        let mut s = String::from(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ComicInfo xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n",
        );
        for f in &self.fields {
            let value = if f.raw {
                f.value.clone()
            } else {
                escape(f.value.as_str()).into_owned()
            };
            s.push_str(&format!("  <{0}>{1}</{0}>\n", f.tag, value));
        }
        if !self.pages.is_empty() {
            s.push_str("  <Pages>\n");
            for p in &self.pages {
                s.push_str(&format!(
                    "    <Page Image=\"{}\" ImageWidth=\"{}\" ImageHeight=\"{}\" ImageSize=\"{}\"",
                    p.image, p.width, p.height, p.size
                ));
                if p.front_cover {
                    s.push_str(" Type=\"FrontCover\"");
                }
                if p.double {
                    s.push_str(" DoublePage=\"true\"");
                }
                s.push_str(" />\n");
            }
            s.push_str("  </Pages>\n");
        }
        s.push_str("</ComicInfo>\n");
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0"?>
<ComicInfo xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <Title>Romance &amp; Dawn</Title>
  <Series>One Piece</Series>
  <Volume>1</Volume>
  <CustomThing>keep me</CustomThing>
  <Empty/>
  <Pages><Page Image="0" Type="FrontCover"/><Page Image="1"/></Pages>
</ComicInfo>"#;

    #[test]
    fn parse_preserves_unknown_fields_and_regenerates_pages() {
        let mut info = ComicInfo::parse(SAMPLE).unwrap();
        assert_eq!(info.get("Title"), Some("Romance & Dawn"));
        assert_eq!(info.get("CustomThing"), Some("keep me"));
        assert!(info.pages.is_empty());
        info.set("Volume", "2");
        info.set("Manga", "YesAndRightToLeft");
        info.pages.push(PageInfo {
            image: 0,
            width: 10,
            height: 20,
            size: 5,
            front_cover: true,
            double: false,
        });
        let xml = info.to_xml();
        assert!(xml.contains("<Title>Romance &amp; Dawn</Title>"));
        assert!(xml.contains("<Volume>2</Volume>"));
        assert!(xml.contains("<Empty></Empty>"));
        assert!(xml.contains("Type=\"FrontCover\""));
        let again = ComicInfo::parse(&xml).unwrap();
        assert_eq!(again.get("Manga"), Some("YesAndRightToLeft"));
        assert_eq!(again.get("CustomThing"), Some("keep me"));
    }

    #[test]
    fn rejects_non_comicinfo() {
        assert!(ComicInfo::parse("<Foo/>").is_err());
        assert!(ComicInfo::parse("not xml at all").is_err());
    }
}
