use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{DynamicImage, Rgb, RgbImage};
use komaink_core::encode::encode;
use komaink_core::job::ConvertOptions;
use komaink_core::page::{Page, PageContext};
use komaink_core::pipeline::Pipeline;
use komaink_core::profile::ProfileRegistry;
use komaink_core::steps::step_info;

use super::{crop_fits, profile_config, BenchmarkArgs, Config, Variant};

pub(super) struct ReportOptions<'a> {
    pub opts: &'a ConvertOptions,
    pub registry: &'a ProfileRegistry,
    pub cfg: &'a Config,
    pub output: &'a Path,
    pub crop: [u32; 4],
}

struct Tile {
    label: String,
    snapshot: Option<Snapshot>,
    crop: [u32; 4],
    cropped: bool,
}

struct Snapshot {
    path: PathBuf,
    width: u32,
    height: u32,
}

struct CapturedStage {
    spec_index: Option<usize>,
    pages: Vec<Snapshot>,
    parents: Vec<usize>,
    elapsed: Duration,
}

fn lineage(stages: &[CapturedStage], part: usize) -> Result<Vec<usize>> {
    let last = stages.last().expect("capture includes source");
    if part >= last.pages.len() {
        bail!(
            "part {} does not exist (pipeline produced {} images)",
            part + 1,
            last.pages.len()
        );
    }
    let mut indices = vec![0; stages.len()];
    let mut current = part;
    for i in (0..stages.len()).rev() {
        indices[i] = current;
        if i > 0 {
            current = stages[i].parents[current];
        }
    }
    Ok(indices)
}

impl Tile {
    fn image(&self) -> Result<Option<DynamicImage>> {
        let Some(snapshot) = &self.snapshot else {
            return Ok(None);
        };
        let image = image::open(&snapshot.path)
            .with_context(|| format!("reading stage image {}", snapshot.path.display()))?;
        Ok(Some(if self.cropped {
            image.crop_imm(self.crop[0], self.crop[1], self.crop[2], self.crop[3])
        } else {
            image
        }))
    }
}

fn display_image(image: &DynamicImage, width: u32, height: u32) -> RgbImage {
    if image.width() <= width && image.height() <= height {
        image.to_rgb8()
    } else {
        image.thumbnail(width, height).to_rgb8()
    }
}

fn tile(snapshot: &Snapshot, label: String, crop: [u32; 4], cropped: bool) -> Result<Tile> {
    if cropped
        && (crop[0]
            .checked_add(crop[2])
            .map_or(true, |x| x > snapshot.width)
            || crop[1]
                .checked_add(crop[3])
                .map_or(true, |y| y > snapshot.height))
    {
        bail!(
            "crop is outside {label} ({}x{})",
            snapshot.width,
            snapshot.height
        );
    }
    Ok(Tile {
        label,
        snapshot: Some(Snapshot {
            path: snapshot.path.clone(),
            width: snapshot.width,
            height: snapshot.height,
        }),
        crop,
        cropped,
    })
}

fn save_snapshot(image: &DynamicImage, path: &Path) -> komaink_core::Result<Snapshot> {
    let file = File::create(path).map_err(|source| komaink_core::Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut writer = BufWriter::new(file);
    image
        .write_to(&mut writer, image::ImageFormat::Png)
        .map_err(|source| komaink_core::Error::Image {
            context: format!("writing stage image {}", path.display()),
            source,
        })?;
    writer.flush().map_err(|source| komaink_core::Error::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(Snapshot {
        path: path.to_path_buf(),
        width: image.width(),
        height: image.height(),
    })
}

fn step_label(
    spec: &komaink_core::pipeline::StepSpec,
    baseline: &komaink_core::pipeline::StepSpec,
) -> String {
    let info = step_info(&spec.name).expect("pipeline was validated");
    let mut params = Vec::new();
    for param in info.params {
        let value = spec.params.get(param.name);
        let base = baseline.params.get(param.name);
        let display = value
            .map(ToString::to_string)
            .unwrap_or_else(|| param.default.to_owned());
        let changed = value != base;
        params.push(format!(
            "{}={}{}",
            param.name,
            display,
            if changed { "*" } else { "" }
        ));
    }
    if spec.enabled != baseline.enabled {
        params.push(format!("enabled={}*", spec.enabled));
    }
    format!(
        "{}{} {}",
        spec.name,
        if spec.enabled { "" } else { " (disabled)" },
        params.join(" ")
    )
}

fn png_data(image: &RgbImage) -> Result<String> {
    let mut data = Cursor::new(Vec::new());
    DynamicImage::ImageRgb8(image.clone()).write_to(&mut data, image::ImageFormat::Png)?;
    Ok(STANDARD.encode(data.into_inner()))
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn difference(a: &Tile, b: &Tile) -> Result<Option<(RgbImage, f64, f64)>> {
    let (Some(a_image), Some(b_image)) = (a.image()?, b.image()?) else {
        return Ok(None);
    };
    if a.cropped != b.cropped
        || a_image.width() != b_image.width()
        || a_image.height() != b_image.height()
    {
        return Ok(None);
    }
    let a = a_image.to_luma8();
    let b = b_image.to_luma8();
    let mut heat = RgbImage::new(a.width(), a.height());
    let mut total = 0u64;
    let mut changed = 0u64;
    for ((x, y, p), q) in a.enumerate_pixels().zip(b.pixels()) {
        let delta = p[0].abs_diff(q[0]);
        total += u64::from(delta);
        changed += u64::from(delta != 0);
        heat.put_pixel(x, y, Rgb([delta.saturating_mul(4), 0, 0]));
    }
    let pixels = u64::from(a.width()) * u64::from(a.height());
    if pixels == 0 {
        return Ok(None);
    }
    Ok(Some((
        heat,
        total as f64 / pixels as f64,
        100.0 * changed as f64 / pixels as f64,
    )))
}

fn diff_html(out: &mut impl Write, class: &str, a: &Tile, b: Option<&Tile>) -> Result<()> {
    write!(out, "<div class=\"mode {class}\">")?;
    match b.map(|b| difference(a, b)).transpose()?.flatten() {
        Some((image, mean, changed)) => {
            let image = display_image(&DynamicImage::ImageRgb8(image), 1200, 1200);
            write!(out, "<img alt=\"Difference heatmap\" src=\"data:image/png;base64,{}\"><p>Mean luma difference: {mean:.2}/255; changed pixels: {changed:.2}%</p>", png_data(&image)?)?;
        }
        None => write!(
            out,
            "<p>Not available: no reference or image dimensions/regions differ.</p>"
        )?,
    }
    write!(out, "</div>")?;
    Ok(())
}

fn html(
    out: &mut impl Write,
    rows: &[Vec<Tile>],
    variants: &[Variant],
    columns: &[String],
    options: &ReportOptions<'_>,
) -> Result<()> {
    let mut marker = "komaink_stage_profile".to_owned();
    let mut protected = serde_json::to_string(options.opts)?;
    for variant in variants {
        protected.push_str(&serde_json::to_string(&variant.pipeline)?);
    }
    while protected.contains(&marker) {
        marker.push('_');
    }
    let profiles = variants
        .iter()
        .map(|variant| profile_config(options.opts, variant, &marker))
        .collect::<Result<Vec<_>>>()?;
    let existing: Vec<_> = options.registry.iter().map(|p| &p.id).collect();
    let data = serde_json::to_string(&serde_json::json!({
        "marker": marker,
        "profiles": profiles,
        "existing": existing,
    }))?
    .replace('&', "\\u0026")
    .replace('<', "\\u003c")
    .replace('>', "\\u003e");
    out.write_all(br#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>KomaInk stages</title><style>"#)?;
    out.write_all(include_str!("benchmark_report.css").as_bytes())?;
    out.write_all(br#"</style></head><body data-mode="image"><h1>Pipeline stages</h1>
<p>Compare two variants and stages. Differences use unscaled luma pixels; red is amplified 4x. Geometry changes can move content.</p>
<div class="toolbar"><label>View <select id="view-mode"><option value="image">Image</option><option value="baseline">Diff vs variant #1</option><option value="previous">Diff vs previous stage</option></select></label>
<label>Zoom <input id="zoom" type="range" min="25" max="400" value="100" step="25"> <output id="zoom-value">100%</output></label>
<label><input id="link-stages" type="checkbox" checked> Link stages</label><label><input id="link-scroll" type="checkbox" checked> Link scroll</label></div>
<div class="comparison">"#)?;
    for (name, title, selected_row) in [("reference", "Reference", 0), ("analysis", "Analysis", 1)]
    {
        write!(out, "<section class=\"panel\"><h2>{title}</h2><label>Variant <select id=\"{name}-variant\">")?;
        for (index, variant) in variants.iter().enumerate() {
            write!(
                out,
                "<option value=\"{index}\"{}>#{}</option>",
                if index == selected_row {
                    " selected"
                } else {
                    ""
                },
                escape(&format!("{} {}", index + 1, variant.label))
            )?;
        }
        write!(
            out,
            "</select></label><label>Stage <select id=\"{name}-stage\">"
        )?;
        for (index, column) in columns.iter().enumerate() {
            write!(
                out,
                "<option value=\"{index}\"{}>{}</option>",
                if index + 1 == columns.len() {
                    " selected"
                } else {
                    ""
                },
                escape(column)
            )?;
        }
        write!(
            out,
            "</select></label><div class=\"viewport\" id=\"{name}-view\"></div></section>"
        )?;
    }
    out.write_all(br#"</div><div class="profile"><label>Profile ID <input id="profile-id" autocomplete="off"></label><button type="button" id="save-profile">Download analysis profile</button></div><p id="profile-status" role="status"></p>"#)?;
    if options.cfg.pipeline.is_some() {
        out.write_all(br#"<p class="warning">A global pipeline in another loaded config overrides this profile pipeline. Use --no-user-config if necessary.</p>"#)?;
    }
    out.write_all(
        br#"<noscript>JavaScript is required to compare images and download a profile.</noscript>"#,
    )?;
    for (row_index, row) in rows.iter().enumerate() {
        for (i, tile) in row.iter().enumerate() {
            write!(
                out,
                "<template id=\"tile-{row_index}-{i}\"><small>{}</small><div class=\"mode image\">",
                escape(&tile.label)
            )?;
            if let Some(image) = tile.image()? {
                let image = display_image(&image, 1200, 1200);
                write!(
                    out,
                    "<img alt=\"Stage image\" src=\"data:image/png;base64,{}\">",
                    png_data(&image)?
                )?;
            } else {
                write!(out, "<p>Not available</p>")?;
            }
            write!(out, "</div>")?;
            diff_html(
                out,
                "baseline",
                tile,
                if row_index == 0 {
                    None
                } else {
                    Some(&rows[0][i])
                },
            )?;
            diff_html(
                out,
                "previous",
                tile,
                i.checked_sub(1).map(|previous| &row[previous]),
            )?;
            write!(out, "</template>")?;
        }
    }
    write!(
        out,
        "<script id=\"report-data\" type=\"application/json\">{data}</script><script>"
    )?;
    out.write_all(include_str!("benchmark_report.js").as_bytes())?;
    out.write_all(b"</script></body></html>")?;
    Ok(())
}

pub(super) fn write(
    args: &BenchmarkArgs,
    variants: &[Variant],
    raw: &[u8],
    ctx: &PageContext<'_>,
    options: ReportOptions<'_>,
) -> Result<()> {
    let crop = options.crop;
    if options.output.exists() {
        bail!(
            "{} already exists (existing files are not overwritten)",
            options.output.display()
        );
    }
    let included: Vec<usize> = (0..variants[0].pipeline.step.len())
        .filter(|&i| variants.iter().any(|v| v.pipeline.step[i].enabled))
        .collect();
    let mut columns = vec!["Source".to_string()];
    columns.extend(included.iter().map(|&i| {
        let name = &variants[0].pipeline.step[i].name;
        let varied = args.vary.iter().any(|arg| {
            arg.split_once('=')
                .is_some_and(|(key, _)| key.trim().starts_with(&format!("{name}.")))
        });
        format!("{} {name}{}", i + 1, if varied { " *" } else { "" })
    }));
    columns.push("Encoded".into());
    let mut rows = Vec::new();
    let temporary = tempfile::tempdir().context("creating temporary stage directory")?;
    for (row, variant) in variants.iter().enumerate() {
        let pipeline = Pipeline::build(&variant.pipeline)
            .with_context(|| format!("invalid combination: {}", variant.label))?;
        let image = image::load_from_memory(raw).context("decoding source page")?;
        let mut stages = Vec::new();
        let processed = pipeline.run_observed(
            Page::new(image),
            ctx,
            |spec_index, pages, parents, elapsed| {
                let mut snapshots = Vec::with_capacity(pages.len());
                for (part, page) in pages.iter().enumerate() {
                    let path = temporary
                        .path()
                        .join(format!("{row}-{}-{part}.png", stages.len()));
                    snapshots.push(save_snapshot(&page.image, &path)?);
                }
                stages.push(CapturedStage {
                    spec_index,
                    pages: snapshots,
                    parents: parents.to_vec(),
                    elapsed,
                });
                Ok(())
            },
        )?;
        if row == 0 {
            let unavailable = match processed.get(args.part - 1) {
                None => Some(format!("part {} does not exist", args.part)),
                Some(page) if !crop_fits(crop, &page.image) => {
                    Some("crop is outside the baseline output".to_string())
                }
                _ => None,
            };
            if let Some(reason) = unavailable {
                println!("#1 {} (unavailable: {reason})", variant.label);
                rows.push(
                    columns
                        .iter()
                        .map(|column| Tile {
                            label: format!("{column}: baseline unavailable: {reason}"),
                            snapshot: None,
                            crop,
                            cropped: false,
                        })
                        .collect(),
                );
                continue;
            }
        }
        let lineage =
            lineage(&stages, args.part - 1).with_context(|| format!("combination {}", row + 1))?;
        let last_geometry = variant
            .pipeline
            .step
            .iter()
            .enumerate()
            .filter(|(_, s)| s.enabled && step_info(&s.name).is_some_and(|info| info.geometry))
            .map(|(i, _)| i)
            .next_back();
        let mut tiles = Vec::new();
        let source = &stages[0].pages[lineage[0]];
        let crop_source = last_geometry.is_none();
        tiles.push(tile(
            source,
            format!(
                "Source {}x{}{}",
                source.width,
                source.height,
                if crop_source { " crop" } else { " full page" }
            ),
            crop,
            crop_source,
        )?);
        let mut stage_index = 0;
        for &index in &included {
            let spec = &variant.pipeline.step[index];
            if spec.enabled {
                stage_index += 1;
                debug_assert_eq!(stages[stage_index].spec_index, Some(index));
            }
            let stage = &stages[stage_index];
            let image = &stage.pages[lineage[stage_index]];
            let cropped = last_geometry.map_or(true, |last| index >= last);
            let time = if spec.enabled {
                stage.elapsed.as_secs_f64() * 1000.0
            } else {
                0.0
            };
            let label = format!(
                "{} | {}x{} | {:.3} ms | {}",
                step_label(spec, &variants[0].pipeline.step[index]),
                image.width,
                image.height,
                time,
                if cropped { "crop" } else { "full page" }
            );
            tiles.push(tile(image, label, crop, cropped)?);
        }
        let image = &processed[args.part - 1].image;
        let start = Instant::now();
        let encoded = encode(image, &options.opts.encode)?;
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        let decoded = image::load_from_memory(&encoded.bytes).context("decoding encoded image")?;
        let encoded_snapshot = save_snapshot(
            &decoded,
            &temporary.path().join(format!("{row}-encoded.png")),
        )?;
        tiles.push(tile(
            &encoded_snapshot,
            format!(
                "Encoded {} {}x{} | {:.3} ms",
                encoded.ext,
                decoded.width(),
                decoded.height(),
                elapsed
            ),
            crop,
            true,
        )?);
        for (stage, &selected) in stages.iter().zip(&lineage) {
            for (index, snapshot) in stage.pages.iter().enumerate() {
                if index != selected {
                    std::fs::remove_file(&snapshot.path)
                        .with_context(|| format!("removing {}", snapshot.path.display()))?;
                }
            }
        }
        println!("#{} {}", row + 1, variant.label);
        rows.push(tiles);
    }
    let html_path = temporary.path().join("report.html");
    let mut report = BufWriter::new(File::create(&html_path)?);
    html(&mut report, &rows, variants, &columns, &options)?;
    report.flush()?;
    drop(report);
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(options.output)
        .with_context(|| format!("creating {}", options.output.display()))?;
    let mut writer = BufWriter::new(file);
    io::copy(&mut BufReader::new(File::open(html_path)?), &mut writer)?;
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn difference_uses_unscaled_luma_and_rejects_mismatched_regions() {
        let dir = tempfile::tempdir().unwrap();
        let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(2, 1, Rgb([10, 10, 10])));
        let mut other = image.clone();
        other
            .as_mut_rgb8()
            .unwrap()
            .put_pixel(0, 0, Rgb([20, 20, 20]));
        let a = tile(
            &save_snapshot(&image, &dir.path().join("a.png")).unwrap(),
            String::new(),
            [0, 0, 2, 1],
            true,
        )
        .unwrap();
        let mut b = tile(
            &save_snapshot(&other, &dir.path().join("b.png")).unwrap(),
            String::new(),
            [0, 0, 2, 1],
            true,
        )
        .unwrap();
        let (heat, mean, changed) = difference(&a, &b).unwrap().unwrap();
        assert_eq!(heat.get_pixel(0, 0), &Rgb([40, 0, 0]));
        assert_eq!(heat.get_pixel(1, 0), &Rgb([0, 0, 0]));
        assert_eq!(mean, 5.0);
        assert_eq!(changed, 50.0);
        b.cropped = false;
        assert!(difference(&a, &b).unwrap().is_none());
    }
}
