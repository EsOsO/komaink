//! Device profiles: the characteristics of the target screen.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::pipeline::{PipelineSpec, StepSpec};
use crate::{Error, Result};

/// Target device description used to drive the pipeline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Native screen width in pixels (portrait orientation).
    pub width: u32,
    /// Native screen height in pixels (portrait orientation).
    pub height: u32,
    /// Whether the screen can display color.
    pub color: bool,
    /// Number of gray levels the panel can display (16 for most e-ink, 256 for LCD/OLED).
    pub gray_levels: u16,
    /// Default gamma applied by the `levels` step (>1 darkens, <1 lightens).
    pub gamma: f32,
    /// Custom default pipeline. When absent a pipeline is derived from the profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipeline: Option<PipelineSpec>,
}

impl Profile {
    pub fn is_eink(&self) -> bool {
        self.gray_levels < 256
    }

    /// The pipeline used when the user does not provide one.
    pub fn effective_pipeline(&self) -> PipelineSpec {
        self.pipeline
            .clone()
            .unwrap_or_else(|| default_pipeline(self))
    }
}

/// Pipeline derived from the device characteristics.
pub fn default_pipeline(profile: &Profile) -> PipelineSpec {
    let mut step = vec![
        StepSpec::new("split"),
        StepSpec::new("autocrop"),
        StepSpec::new("denoise").disabled(),
        StepSpec::new("grayscale"),
        StepSpec::new("levels"),
        StepSpec::new("resize"),
        StepSpec::new("sharpen"),
    ];
    if profile.is_eink() {
        step.push(StepSpec::new("quantize"));
    }
    PipelineSpec { step }
}

/// A (partial) profile definition coming from a user TOML file.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileDef {
    pub inherits: Option<String>,
    pub name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub color: Option<bool>,
    pub gray_levels: Option<u16>,
    pub gamma: Option<f32>,
    pub pipeline: Option<PipelineSpec>,
}

impl ProfileDef {
    fn apply_to(&self, base: &mut Profile) {
        if let Some(v) = &self.name {
            base.name = v.clone();
        }
        if let Some(v) = self.width {
            base.width = v;
        }
        if let Some(v) = self.height {
            base.height = v;
        }
        if let Some(v) = self.color {
            base.color = v;
        }
        if let Some(v) = self.gray_levels {
            base.gray_levels = v;
        }
        if let Some(v) = self.gamma {
            base.gamma = v;
        }
        if let Some(v) = &self.pipeline {
            base.pipeline = Some(v.clone());
        }
    }
}

fn builtin(id: &str, name: &str, width: u32, height: u32, color: bool) -> Profile {
    Profile {
        id: id.into(),
        name: name.into(),
        width,
        height,
        color,
        gray_levels: EINK_GRAY_LEVELS,
        gamma: EINK_GAMMA,
        pipeline: None,
    }
}

/// E-ink panels (Carta, Kaleido, Gallery) drive 16 gray levels.
const EINK_GRAY_LEVELS: u16 = 16;
const EINK_GAMMA: f32 = 1.8;

/// Built-in e-ink devices: id, name, native portrait resolution, color.
const EINK_DEVICES: &[(&str, &str, u32, u32, bool)] = &[
    ("kobo-clara-bw", "Kobo Clara BW", 1072, 1448, false),
    ("kobo-clara-colour", "Kobo Clara Colour", 1072, 1448, true),
    ("kobo-libra-colour", "Kobo Libra Colour", 1264, 1680, true),
    ("kobo-sage", "Kobo Sage", 1440, 1920, false),
    ("kobo-elipsa-2e", "Kobo Elipsa 2E", 1404, 1872, false),
    (
        "kindle-paperwhite-5",
        "Kindle Paperwhite 5 (11th gen)",
        1236,
        1648,
        false,
    ),
    (
        "kindle-paperwhite-6",
        "Kindle Paperwhite 6 (12th gen)",
        1272,
        1696,
        false,
    ),
    (
        "kindle-scribe",
        "Kindle Scribe (1st/2nd gen)",
        1860,
        2480,
        false,
    ),
    (
        "kindle-scribe-3",
        "Kindle Scribe (3rd gen)",
        1986,
        2648,
        false,
    ),
    (
        "kindle-scribe-colorsoft",
        "Kindle Scribe Colorsoft",
        1986,
        2648,
        true,
    ),
    ("kindle-colorsoft", "Kindle Colorsoft", 1272, 1696, true),
    ("pocketbook-verse", "PocketBook Verse", 758, 1024, false),
    (
        "pocketbook-verse-pro",
        "PocketBook Verse Pro",
        1072,
        1448,
        false,
    ),
    (
        "pocketbook-verse-pro-color",
        "PocketBook Verse Pro Color",
        1072,
        1448,
        true,
    ),
    ("pocketbook-verta", "PocketBook Verta", 1072, 1448, false),
    (
        "pocketbook-verta-color",
        "PocketBook Verta Color",
        1072,
        1448,
        true,
    ),
    ("pocketbook-q", "PocketBook Q", 788, 1576, false),
    ("pocketbook-era", "PocketBook Era", 1264, 1680, false),
    (
        "pocketbook-era-lite",
        "PocketBook Era Lite",
        1264,
        1680,
        false,
    ),
    (
        "pocketbook-era-color",
        "PocketBook Era Color",
        1264,
        1680,
        true,
    ),
    (
        "pocketbook-inkpad-4",
        "PocketBook InkPad 4",
        1404,
        1872,
        false,
    ),
    (
        "pocketbook-inkpad-color-2",
        "PocketBook InkPad Color 2",
        1404,
        1872,
        true,
    ),
    (
        "pocketbook-inkpad-color-3",
        "PocketBook InkPad Color 3",
        1404,
        1872,
        true,
    ),
    (
        "pocketbook-inkpad-x-pro",
        "PocketBook InkPad X Pro",
        1404,
        1872,
        false,
    ),
    (
        "pocketbook-inkpad-eo",
        "PocketBook InkPad Eo",
        1860,
        2480,
        true,
    ),
    (
        "pocketbook-color-note",
        "PocketBook Color Note",
        1404,
        1872,
        true,
    ),
    ("boox-palma", "Boox Palma", 824, 1648, false),
    ("boox-page", "Boox Page", 1264, 1680, false),
    ("boox-note-air-3c", "Boox Note Air 3 C", 1404, 1872, true),
    (
        "boox-tab-ultra-c-pro",
        "Boox Tab Ultra C Pro",
        1860,
        2480,
        true,
    ),
    ("remarkable-2", "reMarkable 2", 1404, 1872, false),
    (
        "remarkable-paper-pro",
        "reMarkable Paper Pro",
        1620,
        2160,
        true,
    ),
    (
        "remarkable-paper-pro-move",
        "reMarkable Paper Pro Move",
        954,
        1696,
        true,
    ),
];

fn builtin_profiles() -> Vec<Profile> {
    let mut profiles: Vec<Profile> = EINK_DEVICES
        .iter()
        .map(|&(id, name, w, h, color)| builtin(id, name, w, h, color))
        .collect();
    profiles.push(Profile {
        gray_levels: 256,
        gamma: 1.0,
        ..builtin(
            "tablet",
            "Generic tablet (iPad / Android)",
            1536,
            2048,
            true,
        )
    });
    profiles
}
/// Collection of available profiles (built-in plus user defined).
#[derive(Clone, Debug)]
pub struct ProfileRegistry {
    profiles: BTreeMap<String, Profile>,
}

impl ProfileRegistry {
    pub fn builtin() -> Self {
        Self {
            profiles: builtin_profiles()
                .into_iter()
                .map(|p| (p.id.clone(), p))
                .collect(),
        }
    }

    pub fn get(&self, id: &str) -> Result<&Profile> {
        self.profiles
            .get(id)
            .ok_or_else(|| Error::UnknownProfile(id.to_string()))
    }

    pub fn iter(&self) -> impl Iterator<Item = &Profile> {
        self.profiles.values()
    }

    /// Adds user definitions. A definition whose id matches an existing
    /// profile and has no `inherits` extends that profile.
    pub fn add_definitions(&mut self, defs: &BTreeMap<String, ProfileDef>) -> Result<()> {
        let mut resolved = BTreeMap::new();
        for id in defs.keys() {
            let profile = self.resolve(id, defs, &mut HashSet::new())?;
            resolved.insert(id.clone(), profile);
        }
        self.profiles.extend(resolved);
        Ok(())
    }

    fn resolve(
        &self,
        id: &str,
        defs: &BTreeMap<String, ProfileDef>,
        visiting: &mut HashSet<String>,
    ) -> Result<Profile> {
        let Some(def) = defs.get(id) else {
            return self.get(id).cloned();
        };
        if !visiting.insert(id.to_string()) {
            return Err(Error::Profile(format!(
                "inheritance cycle involving '{id}'"
            )));
        }
        let mut base = match &def.inherits {
            Some(parent) if parent == id => self.get(id)?.clone(),
            Some(parent) => self.resolve(parent, defs, visiting)?,
            None => match self.profiles.get(id) {
                Some(p) => p.clone(),
                None => {
                    let missing: Vec<&str> = [
                        ("width", def.width.is_none()),
                        ("height", def.height.is_none()),
                    ]
                    .iter()
                    .filter(|(_, m)| *m)
                    .map(|(n, _)| *n)
                    .collect();
                    if !missing.is_empty() {
                        return Err(Error::Profile(format!(
                            "profile '{id}' needs `inherits` or the fields: {}",
                            missing.join(", ")
                        )));
                    }
                    builtin(id, id, 0, 0, false)
                }
            },
        };
        visiting.remove(id);
        base.id = id.to_string();
        if def.name.is_none() && def.inherits.as_deref().is_some_and(|p| p != id) {
            base.name = id.to_string();
        }
        def.apply_to(&mut base);
        validate(&base)?;
        Ok(base)
    }
}

pub fn validate(p: &Profile) -> Result<()> {
    if p.width == 0 || p.height == 0 {
        return Err(Error::Profile(format!(
            "profile '{}': width/height must be > 0",
            p.id
        )));
    }
    if !(2..=256).contains(&p.gray_levels) {
        return Err(Error::Profile(format!(
            "profile '{}': gray_levels must be between 2 and 256",
            p.id
        )));
    }
    if !(0.1..=5.0).contains(&p.gamma) {
        return Err(Error::Profile(format!(
            "profile '{}': gamma must be between 0.1 and 5.0",
            p.id
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn defs(toml_src: &str) -> BTreeMap<String, ProfileDef> {
        toml::from_str(toml_src).unwrap()
    }

    #[test]
    fn user_profile_inherits_builtin() {
        let mut reg = ProfileRegistry::builtin();
        reg.add_definitions(&defs(
            r#"
            [my-sage]
            inherits = "kobo-sage"
            gamma = 1.2
            "#,
        ))
        .unwrap();
        let p = reg.get("my-sage").unwrap();
        assert_eq!((p.width, p.height), (1440, 1920));
        assert_eq!(p.gamma, 1.2);
    }

    #[test]
    fn chained_inheritance_and_override_of_builtin() {
        let mut reg = ProfileRegistry::builtin();
        reg.add_definitions(&defs(
            r#"
            [b]
            inherits = "a"
            height = 1500
            [a]
            inherits = "tablet"
            width = 1000
            [kobo-sage]
            gray_levels = 8
            "#,
        ))
        .unwrap();
        let b = reg.get("b").unwrap();
        assert_eq!((b.width, b.height, b.gray_levels), (1000, 1500, 256));
        assert_eq!(reg.get("kobo-sage").unwrap().gray_levels, 8);
    }

    #[test]
    fn inheritance_cycle_is_rejected() {
        let mut reg = ProfileRegistry::builtin();
        let err = reg
            .add_definitions(&defs("[a]\ninherits = \"b\"\n[b]\ninherits = \"a\"\n"))
            .unwrap_err();
        assert!(err.to_string().contains("cycle"));
    }
}
