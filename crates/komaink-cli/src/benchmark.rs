use std::collections::HashSet;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use anyhow::{bail, Context, Result};
use font8x8::{UnicodeFonts, BASIC_FONTS};
use image::{imageops, DynamicImage, Rgb, RgbImage};
use komaink_core::archive::VolumeSource;
use komaink_core::discover::discover;
use komaink_core::encode::encode;
use komaink_core::job::ConvertOptions;
use komaink_core::metadata::{infer_from_filename, resolve_direction, ComicInfo};
use komaink_core::page::{Page, PageContext};
use komaink_core::pipeline::{parse_set_arg, Pipeline, PipelineOverride, PipelineSpec, StepSpec};
use komaink_core::profile::ProfileRegistry;

use crate::args::BenchmarkArgs;
use crate::config::{resolve_options, Config};

#[path = "benchmark_stages.rs"]
mod stages;

const MAX_VARIANTS: usize = 256;
const MAX_PIXELS: u64 = 100_000_000;

struct Variant {
    pipeline: PipelineSpec,
    label: String,
}

fn variants(base: &PipelineSpec, args: &[String]) -> Result<Vec<Variant>> {
    let mut result = vec![Variant {
        pipeline: base.clone(),
        label: String::new(),
    }];
    let mut keys = HashSet::new();
    for arg in args {
        let (key, values) = arg
            .split_once('=')
            .with_context(|| format!("invalid --vary '{arg}': expected step.key=value,..."))?;
        if !keys.insert(key.trim().to_owned()) {
            bail!("duplicate --vary parameter '{key}'");
        }
        let values: Vec<_> = values.split(',').map(str::trim).collect();
        if values.iter().any(|v| v.is_empty()) {
            bail!("empty value in --vary '{arg}'");
        }
        if result.len().saturating_mul(values.len()) > MAX_VARIANTS {
            bail!("benchmark has more than {MAX_VARIANTS} combinations");
        }
        let mut next = Vec::new();
        for variant in &result {
            for value in &values {
                let mut pipeline = variant.pipeline.clone();
                pipeline.apply(&parse_set_arg(&format!("{key}={value}"))?)?;
                let label = if variant.label.is_empty() {
                    format!("{key}={value}")
                } else {
                    format!("{}; {key}={value}", variant.label)
                };
                next.push(Variant { pipeline, label });
            }
        }
        result = next;
    }
    Ok(result)
}

fn stage_variants(base: &PipelineSpec, args: &[String]) -> Result<Vec<Variant>> {
    let mut names = Vec::new();
    let mut explicitly_enabled = HashSet::new();
    for arg in args {
        let PipelineOverride::Set { name, key, .. } = parse_set_arg(arg)? else {
            unreachable!("parse_set_arg only returns Set");
        };
        if key == "enabled" {
            explicitly_enabled.insert(name.clone());
        }
        if !names.contains(&name) {
            names.push(name);
        }
    }

    let mut enabled = base.clone();
    for name in &names {
        if !explicitly_enabled.contains(name) {
            if let Some(step) = enabled.step.iter_mut().find(|step| &step.name == name) {
                step.enabled = true;
            }
        }
    }
    let mut variants = variants(&enabled, args)?;
    let mut baseline = enabled;
    for name in &names {
        if let Some(step) = baseline.step.iter_mut().find(|step| &step.name == name) {
            step.enabled = false;
        }
    }
    let label = format!("baseline: {} disabled", names.join(", "));
    variants.insert(
        0,
        Variant {
            pipeline: baseline,
            label,
        },
    );
    Ok(variants)
}

fn crop_rect(value: &str) -> Result<[u32; 4]> {
    let parts: Vec<_> = value.split(',').map(str::trim).collect();
    if parts.len() != 4 {
        bail!("--crop must be X,Y,WIDTH,HEIGHT");
    }
    let nums: Vec<u32> = parts
        .iter()
        .map(|part| {
            part.parse()
                .context("--crop values must be non-negative integers")
        })
        .collect::<Result<_>>()?;
    if nums[2] == 0 || nums[3] == 0 {
        bail!("crop width and height must be greater than zero");
    }
    Ok([nums[0], nums[1], nums[2], nums[3]])
}

fn crop_fits(crop: [u32; 4], image: &DynamicImage) -> bool {
    crop[0]
        .checked_add(crop[2])
        .is_some_and(|x| x <= image.width())
        && crop[1]
            .checked_add(crop[3])
            .is_some_and(|y| y <= image.height())
}

fn lines(text: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    chars
        .chunks(width)
        .map(|chunk| chunk.iter().collect())
        .collect()
}

fn draw_text(image: &mut RgbImage, text: &str, x: u32, y: u32) {
    for (i, ch) in text.chars().enumerate() {
        let glyph = BASIC_FONTS
            .get(ch)
            .or_else(|| BASIC_FONTS.get('?'))
            .unwrap();
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..8u32 {
                if bits & (1 << col) != 0 {
                    image.put_pixel(x + i as u32 * 8 + col, y + row as u32, Rgb([0, 0, 0]));
                }
            }
        }
    }
}

fn prompt(message: &str) -> Result<String> {
    print!("{message}");
    io::stdout().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().to_owned())
}

fn profile_config(opts: &ConvertOptions, variant: &Variant, id: &str) -> Result<String> {
    let mut profile = opts.profile.clone();
    profile.id = id.to_owned();
    profile.name = id.to_owned();
    profile.pipeline = Some(variant.pipeline.clone());
    let mut root: toml::Table = toml::from_str(&crate::profile_toml(&profile)?)?;
    let mut defaults = toml::Table::new();
    defaults.insert("profile".into(), id.into());
    defaults.insert("format".into(), toml::Value::try_from(opts.encode.format)?);
    defaults.insert("quality".into(), i64::from(opts.encode.quality).into());
    defaults.insert("direction".into(), toml::Value::try_from(opts.direction)?);
    root.insert("defaults".into(), defaults.into());
    Ok(toml::to_string_pretty(&root)?)
}

pub fn run(cfg: &Config, registry: &ProfileRegistry, args: BenchmarkArgs) -> Result<ExitCode> {
    let opts = resolve_options(cfg, registry, &args.process)?;
    let crop = args.crop.as_deref().map(crop_rect).transpose()?;
    if (!args.stages && args.columns == 0) || args.part == 0 {
        bail!("--columns and --part must be greater than zero");
    }
    let output = if args.stages {
        args.html.as_ref().or(args.output.as_ref())
    } else {
        args.output.as_ref()
    }
    .context("an output path is required")?;
    let extension = if args.stages { "html" } else { "png" };
    if !output
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    {
        bail!("benchmark output must have a .{extension} extension");
    }
    if args.stages && args.html.is_some() && args.output.as_ref().is_some_and(|path| path != output)
    {
        eprintln!("Note: --html selects the report path; --output is ignored in stage mode.");
    }
    let variants = if args.stages {
        stage_variants(&opts.pipeline, &args.vary)?
    } else {
        variants(&opts.pipeline, &args.vary)?
    };
    let source = match discover(&args.input)?.into_iter().next() {
        Some(v) => v.source,
        None if args.input.is_dir() => VolumeSource::directory(&args.input),
        None => bail!("{}: no volume found", args.input.display()),
    };
    let loaded = source.load()?;
    if args.page == 0 || args.page > loaded.pages.len() {
        bail!(
            "page {} out of range (volume has {} pages)",
            args.page,
            loaded.pages.len()
        );
    }
    let raw = &loaded.pages[args.page - 1];
    let mut info = loaded
        .comic_info
        .as_deref()
        .and_then(|xml| ComicInfo::parse(xml).ok())
        .unwrap_or_default();
    infer_from_filename(&source.stem()).fill_missing(&mut info);
    opts.metadata.apply(&mut info);
    let ctx = PageContext {
        profile: &opts.profile,
        direction: resolve_direction(opts.direction, &info),
        index: args.page - 1,
        total: loaded.pages.len(),
    };
    if args.stages {
        stages::write(
            &args,
            &variants,
            &raw.data,
            &ctx,
            stages::ReportOptions {
                opts: &opts,
                registry,
                cfg,
                output,
                crop,
            },
        )?;
        println!("HTML report written to {}", output.display());
        return Ok(ExitCode::SUCCESS);
    } else {
        let mut resize = opts
            .pipeline
            .step
            .iter()
            .find(|step| step.name == "resize")
            .cloned()
            .unwrap_or_else(|| StepSpec::new("resize"));
        resize.enabled = true;
        let reference_pipeline = Pipeline::build(&PipelineSpec { step: vec![resize] })?;
        let source_image = image::load_from_memory(&raw.data).context("decoding source page")?;
        let original = reference_pipeline
            .run(Page::new(source_image), &ctx)?
            .into_iter()
            .next()
            .context("resize produced no original page")?
            .image;
        if crop.is_some_and(|crop| !crop_fits(crop, &original)) {
            bail!(
                "crop is outside the resized original page ({}x{})",
                original.width(),
                original.height()
            );
        }

        let page_width = crop.map_or(original.width(), |crop| crop[2]);
        let page_height = crop.map_or(original.height(), |crop| crop[3]);
        let tile_width = page_width.max(384);
        let text_width = (tile_width / 8) as usize;
        let header_lines = variants
            .iter()
            .enumerate()
            .map(|(i, v)| {
                lines(
                    &format!(
                        "#{} {} | 000000000000000000000000.000 ms{}",
                        i + 1,
                        v.label,
                        if crop.is_none() {
                            " | scaled to fit"
                        } else {
                            ""
                        }
                    ),
                    text_width,
                )
                .len()
            })
            .max()
            .unwrap_or(1);
        let header = u32::try_from(header_lines)?
            .checked_mul(10)
            .context("label too long")?
            + 8;
        let tile_height = page_height.checked_add(header).context("page too large")?;
        let tile_count = variants.len() as u32 + 1;
        let columns = args.columns.min(tile_count);
        let rows = tile_count.div_ceil(columns);
        let width = tile_width.checked_mul(columns).context("image too wide")?;
        let height = tile_height.checked_mul(rows).context("image too tall")?;
        if u64::from(width) * u64::from(height) > MAX_PIXELS {
            bail!("comparison image exceeds {MAX_PIXELS} pixels; use a smaller crop or grid");
        }
        let mut sheet = RgbImage::from_pixel(width, height, Rgb([255, 255, 255]));
        draw_text(&mut sheet, "Original (resized)", 0, 4);
        let fragment = match crop {
            Some(crop) => original
                .crop_imm(crop[0], crop[1], crop[2], crop[3])
                .to_rgb8(),
            None => original.to_rgb8(),
        };
        imageops::replace(&mut sheet, &fragment, 0, i64::from(header));
        for (i, variant) in variants.iter().enumerate() {
            let pipeline = Pipeline::build(&variant.pipeline)
                .with_context(|| format!("invalid combination: {}", variant.label))?;
            let start = Instant::now();
            let image = image::load_from_memory(&raw.data).context("decoding source page")?;
            let pages = pipeline.run(Page::new(image), &ctx)?;
            let encoded = pages
                .iter()
                .map(|p| encode(&p.image, &opts.encode))
                .collect::<komaink_core::Result<Vec<_>>>()?;
            let elapsed = start.elapsed();
            let part = encoded.get(args.part - 1).with_context(|| {
                format!(
                    "combination {} produced {} images; part {} does not exist",
                    i + 1,
                    encoded.len(),
                    args.part
                )
            })?;
            let image = image::load_from_memory(&part.bytes).context("decoding processed image")?;
            if crop.is_some_and(|crop| !crop_fits(crop, &image)) {
                bail!(
                    "crop is outside combination {} output ({}x{})",
                    i + 1,
                    image.width(),
                    image.height()
                );
            }
            let tile = i as u32 + 1;
            let x = (tile % columns) * tile_width;
            let y = (tile / columns) * tile_height;
            let scaled =
                crop.is_none() && (image.width() > page_width || image.height() > page_height);
            let label = format!(
                "#{} {} | {:.3} ms{}",
                i + 1,
                variant.label,
                elapsed.as_secs_f64() * 1000.0,
                if scaled { " | scaled to fit" } else { "" }
            );
            for (line, text) in lines(&label, text_width).iter().enumerate() {
                draw_text(&mut sheet, text, x, y + 4 + line as u32 * 10);
            }
            let fragment = match crop {
                Some(crop) => image.crop_imm(crop[0], crop[1], crop[2], crop[3]).to_rgb8(),
                None if scaled => image.thumbnail(page_width, page_height).to_rgb8(),
                None => image.to_rgb8(),
            };
            imageops::replace(&mut sheet, &fragment, i64::from(x), i64::from(y + header));
            println!(
                "#{} {} | {:.3} ms",
                i + 1,
                variant.label,
                elapsed.as_secs_f64() * 1000.0
            );
        }
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(output)
            .with_context(|| {
                format!(
                    "creating {} (existing files are not overwritten)",
                    output.display()
                )
            })?;
        let mut writer = io::BufWriter::new(file);
        DynamicImage::ImageRgb8(sheet)
            .write_to(&mut writer, image::ImageFormat::Png)
            .with_context(|| format!("writing {}", output.display()))?;
        writer
            .flush()
            .with_context(|| format!("writing {}", output.display()))?;
    }
    println!("Comparison written to {}", output.display());
    println!("Open the image before selecting a result. Enter 0 to skip saving.");
    let selected = prompt("Result number: ")?;
    if selected.is_empty() || selected == "0" {
        return Ok(ExitCode::SUCCESS);
    }
    let number: usize = selected
        .parse()
        .context("result number must be an integer")?;
    let variant = variants
        .get(number.checked_sub(1).context("invalid result number")?)
        .context("result number is out of range")?;
    let id = prompt("New profile ID: ")?;
    if id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        bail!("profile ID must contain only ASCII letters, numbers, '-' or '_'");
    }
    if registry.get(&id).is_ok() {
        bail!("profile '{id}' already exists");
    }
    let path = prompt("New config file path: ")?;
    if path.is_empty() {
        bail!("config file path is empty");
    }
    let text = profile_config(&opts, variant, &id)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(Path::new(&path))
        .with_context(|| format!("creating {path} (existing files are not overwritten)"))?;
    file.write_all(text.as_bytes())?;
    println!("Profile saved to {path}. Use --config {path} to load it.");
    if cfg.pipeline.is_some() {
        println!("Warning: a global pipeline in another config overrides this profile pipeline.");
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_baseline_disables_each_varied_step() {
        let base = PipelineSpec {
            step: vec![StepSpec::new("denoise").disabled(), StepSpec::new("levels")],
        };
        let values = vec!["denoise.radius=1,2".into(), "levels.gamma=1,2".into()];
        let result = stage_variants(&base, &values).unwrap();
        assert_eq!(result.len(), 5);
        assert_eq!(result[0].label, "baseline: denoise, levels disabled");
        assert!(result[0].pipeline.step.iter().all(|step| !step.enabled));
        assert!(result[1..]
            .iter()
            .all(|v| v.pipeline.step.iter().all(|step| step.enabled)));
    }

    #[test]
    fn stage_variants_respect_explicit_enabled_values() {
        let base = PipelineSpec {
            step: vec![StepSpec::new("denoise"), StepSpec::new("denoise")],
        };
        let values = vec![
            "denoise.enabled=false,true".into(),
            "denoise.radius=1,3".into(),
        ];
        let result = stage_variants(&base, &values).unwrap();
        assert_eq!(
            result
                .iter()
                .map(|v| v.pipeline.step[0].enabled)
                .collect::<Vec<_>>(),
            vec![false, false, false, true, true]
        );
        assert!(result.iter().all(|v| v.pipeline.step[1].enabled));
    }
}
