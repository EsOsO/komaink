//! Configuration files and resolution of the effective options.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use komaink_core::encode::{EncodeOptions, ImageFormat};
use komaink_core::job::ConvertOptions;
use komaink_core::metadata::{DirectionChoice, MetadataOverrides};
use komaink_core::pipeline::{
    parse_pipeline_arg, parse_set_arg, parse_step_arg, Pipeline, PipelineOverride, PipelineSpec,
};
use komaink_core::profile::{validate, ProfileDef, ProfileRegistry};
use serde::Deserialize;

use crate::args::{MetadataArgs, ProcessArgs};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    pub profile: Option<String>,
    pub format: Option<ImageFormat>,
    pub quality: Option<u8>,
    pub direction: Option<DirectionChoice>,
    pub koreader: Option<bool>,
    pub naming: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigFile {
    #[serde(default)]
    pub defaults: Defaults,
    #[serde(default)]
    pub profiles: BTreeMap<String, ProfileDef>,
    pub pipeline: Option<PipelineSpec>,
}

/// Merged configuration: user file, then `--config`.
#[derive(Debug, Default)]
pub struct Config {
    pub defaults: Defaults,
    pub pipeline: Option<PipelineSpec>,
}

pub fn user_config_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "komaink").map(|d| d.config_dir().join("config.toml"))
}

fn read_file(path: &Path) -> Result<ConfigFile> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

impl Config {
    pub fn load(extra: Option<&Path>, use_user_config: bool) -> Result<(Self, ProfileRegistry)> {
        let mut files = Vec::new();
        if use_user_config {
            if let Some(p) = user_config_path().filter(|p| p.is_file()) {
                files.push(p);
            }
        }
        if let Some(p) = extra {
            files.push(p.to_path_buf());
        }
        let mut cfg = Config::default();
        let mut registry = ProfileRegistry::builtin();
        for path in files {
            tracing::debug!("loading config {}", path.display());
            let file = read_file(&path)?;
            registry
                .add_definitions(&file.profiles)
                .with_context(|| format!("in {}", path.display()))?;
            let d = file.defaults;
            let c = &mut cfg.defaults;
            c.profile = d.profile.or(c.profile.take());
            c.format = d.format.or(c.format);
            c.quality = d.quality.or(c.quality);
            c.direction = d.direction.or(c.direction);
            c.koreader = d.koreader.or(c.koreader);
            c.naming = d.naming.or(c.naming.take());
            if file.pipeline.is_some() {
                cfg.pipeline = file.pipeline;
            }
        }
        Ok((cfg, registry))
    }
}

fn metadata_overrides(m: &MetadataArgs) -> MetadataOverrides {
    MetadataOverrides {
        series: m.series.clone(),
        title: m.title.clone(),
        volume: m.volume.clone(),
        number: m.number.clone(),
        writer: m.writer.clone(),
        penciller: m.penciller.clone(),
        publisher: m.publisher.clone(),
        year: m.year.clone(),
        language: m.language.clone(),
        genre: m.genre.clone(),
        summary: m.summary.clone(),
    }
}

/// Collects pipeline overrides in a predictable order: replace, steps, sets, disables.
pub fn pipeline_overrides(args: &ProcessArgs) -> Result<Vec<PipelineOverride>> {
    let mut out = Vec::new();
    if let Some(p) = &args.pipeline {
        out.push(parse_pipeline_arg(p));
    }
    for s in &args.steps {
        out.push(parse_step_arg(s)?);
    }
    for s in &args.sets {
        out.push(parse_set_arg(s)?);
    }
    for s in &args.no_steps {
        out.push(PipelineOverride::Disable(s.clone()));
    }
    Ok(out)
}

/// Builds the effective options: built-in profile < config files < CLI flags.
pub fn resolve_options(
    cfg: &Config,
    registry: &ProfileRegistry,
    args: &ProcessArgs,
) -> Result<ConvertOptions> {
    let Some(profile_id) = args.profile.as_ref().or(cfg.defaults.profile.as_ref()) else {
        bail!(
            "no device profile selected: use `-p <ID>` (see `komaink profiles list`) or set `defaults.profile` in the config file"
        );
    };
    let mut profile = registry.get(profile_id)?.clone();
    if let Some(w) = args.width {
        profile.width = w;
    }
    if let Some(h) = args.height {
        profile.height = h;
    }
    validate(&profile)?;

    let mut pipeline = cfg
        .pipeline
        .clone()
        .unwrap_or_else(|| profile.effective_pipeline());
    for o in pipeline_overrides(args)? {
        pipeline.apply(&o)?;
    }
    Pipeline::build(&pipeline)?;

    let defaults = EncodeOptions::default();
    Ok(ConvertOptions {
        profile,
        pipeline,
        encode: EncodeOptions {
            format: args
                .format
                .map(Into::into)
                .or(cfg.defaults.format)
                .unwrap_or(defaults.format),
            quality: args
                .quality
                .or(cfg.defaults.quality)
                .unwrap_or(defaults.quality),
        },
        direction: args
            .direction
            .map(Into::into)
            .or(cfg.defaults.direction)
            .unwrap_or_default(),
        metadata: metadata_overrides(&args.meta),
        koreader: cfg.defaults.koreader.unwrap_or(false),
        naming: cfg.defaults.naming.clone(),
        force: false,
    })
}

pub const EXAMPLE_CONFIG: &str = r#"# KomaInk configuration
# Location: ~/.config/komaink/config.toml (or pass --config FILE)

[defaults]
# Profile used when -p is not given (see `komaink profiles list`)
# profile = "kobo-libra-colour"
# Image format inside the CBZ: "auto" (PNG for gray, JPEG for color), "png" or "jpeg"
# format = "auto"
# quality = 85
# Reading direction: "auto" (ComicInfo, right-to-left if unknown), "rtl" or "ltr"
# direction = "auto"
# Write KOReader sidecar settings next to each output
# koreader = true
# Output name template. Placeholders: {stem} {series} {title} {volume} {number}
# {writer} {publisher} {year}; ":02" zero-pads numbers; "[...]" is dropped when
# a placeholder inside it is empty; "/" creates folders under the output folder.
# naming = "{series}/{series}[ v{volume:02}][ c{number:03}]"

# Custom profiles: inherit from a built-in one and change what you need.
# `komaink profiles show <id>` prints a complete profile you can paste here.
# [profiles.my-kobo]
# inherits = "kobo-libra-colour"
# name = "My Kobo, darker"
# gamma = 2.0
#
# Or define a device from scratch (only width and height are required; the
# others default to: name: the id, dpi: 300, color: false, gray_levels: 16, gamma: 1.8):
# [profiles.my-device]
# name = "My device"
# width = 1200
# height = 1600
# dpi = 300
# color = false
# gray_levels = 16
# gamma = 1.8
#
# A profile can carry its own pipeline, used instead of the derived default:
# [[profiles.my-device.pipeline.step]]
# name = "resize"
#
# [[profiles.my-device.pipeline.step]]
# name = "dither"

# Pipeline used for every profile (replaces the profile pipeline).
# Steps run in order; see `komaink steps list` and `komaink steps show <name>`.
# [[pipeline.step]]
# name = "split"
# mode = "split"
#
# [[pipeline.step]]
# name = "autocrop"
#
# [[pipeline.step]]
# name = "grayscale"
#
# [[pipeline.step]]
# name = "levels"
# gamma = 1.6
#
# [[pipeline.step]]
# name = "resize"
# filter = "lanczos3"
#
# [[pipeline.step]]
# name = "sharpen"
# sigma = 1.0
# amount = 0.6
#
# [[pipeline.step]]
# name = "quantize"
# dither = "none"
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_config_is_valid() {
        let uncommented: String = EXAMPLE_CONFIG
            .lines()
            .map(|l| {
                l.strip_prefix("# ")
                    .filter(|r| r.contains('=') || r.starts_with('['))
                    .unwrap_or(l)
            })
            .filter(|l| !l.starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n");
        let file: ConfigFile = toml::from_str(&uncommented).unwrap();
        let mut reg = ProfileRegistry::builtin();
        reg.add_definitions(&file.profiles).unwrap();
        Pipeline::build(&file.pipeline.unwrap()).unwrap();
    }
}
