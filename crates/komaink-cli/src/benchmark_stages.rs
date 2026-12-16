use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{imageops, DynamicImage, Rgb, RgbImage};
use komaink_core::encode::{encode, EncodeOptions};
use komaink_core::page::{Page, PageContext};
use komaink_core::pipeline::Pipeline;
use komaink_core::steps::step_info;

use super::{crop_fits, draw_text, lines, BenchmarkArgs, Variant, MAX_PIXELS};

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
) -> Result<()> {
    out.write_all(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><title>KomaInk stages</title>
<style>body{font-family:sans-serif}table{border-collapse:collapse}td,th{border:1px solid #aaa;vertical-align:top;padding:8px;min-width:200px}img{max-width:300px;max-height:300px;cursor:zoom-in}dialog img{max-width:90vw;max-height:85vh}.mode{display:none}body.image .image,body.baseline .baseline,body.previous .previous{display:block}small{white-space:pre-wrap}</style></head>
<body class="image"><h1>Pipeline stages</h1><p>Differences use unscaled luma pixels. Red is amplified 4x. Equal coordinates may refer to different content after geometry changes.</p>
<label for="mode">View: </label><select id="mode"><option value="image">Image</option><option value="baseline">Diff vs variant #1</option><option value="previous">Diff vs previous stage</option></select><table><thead><tr><th>Variant</th>"#.as_bytes(),
    )?;
    for column in columns {
        write!(out, "<th>{}</th>", escape(column))?;
    }
    write!(out, "</tr></thead><tbody>")?;
    for (row_index, row) in rows.iter().enumerate() {
        write!(
            out,
            "<tr><th>#{0} {1}</th>",
            row_index + 1,
            escape(&variants[row_index].label)
        )?;
        for (i, tile) in row.iter().enumerate() {
            write!(
                out,
                "<td><small>{}</small><div class=\"mode image\">",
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
            write!(out, "</td>")?;
        }
        write!(out, "</tr>")?;
    }
    out.write_all(r#"</tbody></table><dialog id="zoom"><img alt="Enlarged image"></dialog><script>document.getElementById('mode').onchange=e=>document.body.className=e.target.value;const d=document.getElementById('zoom');document.querySelectorAll('td img').forEach(i=>i.onclick=()=>{d.querySelector('img').src=i.src;d.showModal()});d.onclick=()=>d.close()</script></body></html>"#.as_bytes())?;
    Ok(())
}

pub(super) fn write(
    args: &BenchmarkArgs,
    variants: &[Variant],
    raw: &[u8],
    ctx: &PageContext<'_>,
    encode_opts: &EncodeOptions,
    crop: [u32; 4],
) -> Result<()> {
    if let Some(path) = &args.html {
        if path == &args.output {
            bail!("HTML and PNG paths must differ");
        }
        if path.exists() {
            bail!(
                "{} already exists (existing files are not overwritten)",
                path.display()
            );
        }
    }
    if args.output.exists() {
        bail!(
            "{} already exists (existing files are not overwritten)",
            args.output.display()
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
        let encoded = encode(image, encode_opts)?;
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
    let tile_width = crop[2].max(384);
    let text_width = (tile_width / 8) as usize;
    let header_lines = rows
        .iter()
        .enumerate()
        .flat_map(|(i, row)| {
            row.iter()
                .map(move |t| format!("#{} {} | {}", i + 1, variants[i].label, t.label))
        })
        .map(|s| lines(&s, text_width).len())
        .max()
        .unwrap_or(1);
    let header = u32::try_from(header_lines)?
        .checked_mul(10)
        .and_then(|n| n.checked_add(8))
        .context("label too long")?;
    let tile_height = crop[3].checked_add(header).context("crop too large")?;
    let width = tile_width
        .checked_mul(u32::try_from(columns.len())?)
        .context("image too wide")?;
    let height = tile_height
        .checked_mul(u32::try_from(rows.len())?)
        .context("image too tall")?;
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        bail!("comparison image exceeds {MAX_PIXELS} pixels; use a smaller crop or fewer variants");
    }
    let mut sheet = RgbImage::from_pixel(width, height, Rgb([255, 255, 255]));
    for (row_index, row) in rows.iter().enumerate() {
        for (column, t) in row.iter().enumerate() {
            let x = column as u32 * tile_width;
            let y = row_index as u32 * tile_height;
            let label = format!(
                "#{} {} | {}",
                row_index + 1,
                variants[row_index].label,
                t.label
            );
            for (line, text) in lines(&label, text_width).iter().enumerate() {
                draw_text(&mut sheet, text, x, y + 4 + line as u32 * 10);
            }
            if let Some(image) = t.image()? {
                let image = display_image(&image, tile_width, crop[3]);
                imageops::replace(&mut sheet, &image, i64::from(x), i64::from(y + header));
            }
        }
    }
    let sheet_path = temporary.path().join("sheet.png");
    let mut sheet_file = BufWriter::new(File::create(&sheet_path)?);
    DynamicImage::ImageRgb8(sheet).write_to(&mut sheet_file, image::ImageFormat::Png)?;
    sheet_file.flush()?;
    drop(sheet_file);
    let html_path = temporary.path().join("report.html");
    if args.html.is_some() {
        let mut report = BufWriter::new(File::create(&html_path)?);
        html(&mut report, &rows, variants, &columns)?;
        report.flush()?;
    }
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&args.output)
        .with_context(|| format!("creating {}", args.output.display()))?;
    let mut writer = BufWriter::new(file);
    io::copy(&mut BufReader::new(File::open(sheet_path)?), &mut writer)?;
    writer.flush()?;
    if let Some(path) = &args.html {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .with_context(|| format!("creating {}", path.display()))?;
        io::copy(&mut BufReader::new(File::open(html_path)?), &mut file)?;
        println!("HTML report written to {}", path.display());
    }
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
