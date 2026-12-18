//! Volume conversion orchestration: planning, caching, parallel page
//! processing, output writing and reporting.

use std::path::{Path, PathBuf};
use std::time::Instant;

use rayon::prelude::*;
use serde::Serialize;

use crate::archive::{read_cbz_comment, write_cbz, OutputPage, VolumeSource};
use crate::discover::DiscoveredVolume;
use crate::encode::{encode, EncodeOptions, Encoded};
use crate::metadata::{
    infer_from_filename, koreader, render_name, resolve_direction, ComicInfo, DirectionChoice,
    MetadataOverrides, PageInfo,
};
use crate::page::{Page, PageContext, ReadingDirection};
use crate::pipeline::{Pipeline, PipelineSpec};
use crate::profile::Profile;
use crate::{Error, Result};

/// Everything that determines the output of a conversion.
#[derive(Clone, Debug, Serialize)]
pub struct ConvertOptions {
    pub profile: Profile,
    pub pipeline: PipelineSpec,
    pub encode: EncodeOptions,
    pub direction: DirectionChoice,
    pub metadata: MetadataOverrides,
    pub koreader: bool,
    /// Output name template (see [`render_name`]); `None` keeps the input name.
    #[serde(skip)]
    pub naming: Option<String>,
    /// Re-process volumes even when the output is up to date.
    #[serde(skip)]
    pub force: bool,
}

/// Progress notifications, so any front-end can display them.
#[derive(Debug)]
pub enum Event<'a> {
    VolumeStarted {
        source: &'a VolumeSource,
        pages: usize,
    },
    PageProcessed,
    VolumeFinished(&'a VolumeReport),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VolumeStatus {
    Converted,
    Skipped,
    Failed,
}

#[derive(Clone, Debug, Serialize)]
pub struct VolumeReport {
    pub input: PathBuf,
    pub output: PathBuf,
    pub status: VolumeStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub pages_in: usize,
    pub pages_out: usize,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub millis: u128,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<ReadingDirection>,
    /// Pages that could not be decoded and were skipped.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped_pages: Vec<String>,
}

/// A volume with its resolved output path and cache state.
#[derive(Clone, Debug)]
pub struct PlannedVolume {
    pub source: VolumeSource,
    pub output: PathBuf,
    pub fingerprint: String,
    pub up_to_date: bool,
}

fn cache_marker(fingerprint: &str) -> String {
    format!("komaink:{fingerprint}")
}

/// ComicInfo of a volume: the embedded file, completed with values guessed
/// from the file name, then the user overrides.
fn volume_info(xml: Option<&str>, source: &VolumeSource, opts: &ConvertOptions) -> ComicInfo {
    let mut info = load_comic_info(xml, source);
    infer_from_filename(&source.stem()).fill_missing(&mut info);
    opts.metadata.apply(&mut info);
    info
}

fn load_comic_info(xml: Option<&str>, source: &VolumeSource) -> ComicInfo {
    match xml.map(ComicInfo::parse) {
        Some(Ok(info)) => info,
        Some(Err(e)) => {
            tracing::warn!(
                "{}: ignoring invalid ComicInfo.xml: {e}",
                source.path.display()
            );
            ComicInfo::default()
        }
        None => ComicInfo::default(),
    }
}

/// Resolves output path and cache state without processing images.
pub fn plan_volume(
    vol: &DiscoveredVolume,
    out_root: &Path,
    opts: &ConvertOptions,
) -> Result<PlannedVolume> {
    let stem = vol.source.stem();
    // A template that creates folders replaces the mirrored input structure.
    let mut base = out_root.join(&vol.rel_dir);
    let rel_name = match &opts.naming {
        Some(template) => {
            let info = volume_info(vol.source.read_comic_info()?.as_deref(), &vol.source, opts);
            if template.contains('/') {
                base = out_root.to_path_buf();
            }
            render_name(template, &info, &stem)
        }
        None => PathBuf::from(&stem),
    };
    let mut output = base.join(rel_name);
    let file_name = format!(
        "{}.cbz",
        output
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or(stem)
    );
    output.set_file_name(file_name);

    let options_json = serde_json::to_string(opts).map_err(|e| Error::Pipeline(e.to_string()))?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(crate::VERSION.as_bytes());
    hasher.update(vol.source.fingerprint()?.as_bytes());
    hasher.update(options_json.as_bytes());
    let fingerprint = hasher.finalize().to_hex()[..32].to_string();

    let up_to_date = !opts.force
        && output.is_file()
        && read_cbz_comment(&output).as_deref() == Some(cache_marker(&fingerprint).as_str())
        && (!opts.koreader || koreader::sidecar_path(&output).is_file());
    Ok(PlannedVolume {
        source: vol.source.clone(),
        output,
        fingerprint,
        up_to_date,
    })
}

/// Output paths shared by more than one planned volume (e.g. a naming template
/// that lacks `{number}` for chapter files), with the colliding inputs.
pub fn output_collisions(plans: &[PlannedVolume]) -> Vec<(PathBuf, Vec<PathBuf>)> {
    let mut by_output: std::collections::BTreeMap<&Path, Vec<PathBuf>> = Default::default();
    for p in plans {
        by_output
            .entry(&p.output)
            .or_default()
            .push(p.source.path.clone());
    }
    by_output
        .into_iter()
        .filter(|(_, inputs)| inputs.len() > 1)
        .map(|(out, inputs)| (out.to_path_buf(), inputs))
        .collect()
}

struct ProcessedPage {
    encoded: Vec<(Encoded, bool)>,
}

fn process_page(
    data: &[u8],
    name: &str,
    pipeline: &Pipeline,
    ctx: &PageContext,
    encode_opts: &EncodeOptions,
) -> Result<ProcessedPage> {
    let image = image::load_from_memory(data).map_err(|source| Error::Image {
        context: format!("decoding {name}"),
        source,
    })?;
    let pages = pipeline.run(Page::new(image), ctx)?;
    let encoded = pages
        .iter()
        .map(|p| encode(&p.image, encode_opts).map(|e| (e, p.double)))
        .collect::<Result<Vec<_>>>()?;
    Ok(ProcessedPage { encoded })
}

fn write_output(
    plan: &PlannedVolume,
    opts: &ConvertOptions,
    mut info: ComicInfo,
    direction: ReadingDirection,
    encoded: Vec<(Encoded, bool)>,
) -> Result<(usize, u64)> {
    let digits = encoded.len().to_string().len().max(3);
    let mut pages = Vec::with_capacity(encoded.len());
    info.pages.clear();
    for (i, (enc, double)) in encoded.into_iter().enumerate() {
        info.pages.push(PageInfo {
            image: i,
            width: enc.width,
            height: enc.height,
            size: enc.bytes.len() as u64,
            front_cover: i == 0,
            double,
        });
        pages.push(OutputPage {
            name: format!("{i:0digits$}.{}", enc.ext),
            bytes: enc.bytes,
        });
    }
    info.set("PageCount", &pages.len().to_string());
    match direction {
        ReadingDirection::Rtl => info.set("Manga", "YesAndRightToLeft"),
        ReadingDirection::Ltr if info.get("Manga").is_none() => info.set("Manga", "No"),
        ReadingDirection::Ltr => {}
    }

    let bytes_out = write_cbz(
        &plan.output,
        Some(&info.to_xml()),
        &pages,
        &cache_marker(&plan.fingerprint),
    )?;
    if opts.koreader {
        koreader::write_sidecar(&plan.output, &info, direction, pages.len())?;
    }
    Ok((pages.len(), bytes_out))
}

/// Converts a planned volume. Never panics on bad input: failures are reported.
pub fn convert_volume(
    plan: &PlannedVolume,
    opts: &ConvertOptions,
    on_event: &(dyn Fn(Event) + Sync),
) -> VolumeReport {
    let start = Instant::now();
    let mut report = VolumeReport {
        input: plan.source.path.clone(),
        output: plan.output.clone(),
        status: VolumeStatus::Converted,
        error: None,
        pages_in: 0,
        pages_out: 0,
        bytes_in: 0,
        bytes_out: 0,
        millis: 0,
        direction: None,
        skipped_pages: Vec::new(),
    };
    if plan.up_to_date {
        report.status = VolumeStatus::Skipped;
        report.bytes_out = std::fs::metadata(&plan.output)
            .map(|m| m.len())
            .unwrap_or(0);
        on_event(Event::VolumeFinished(&report));
        return report;
    }
    if let Err(e) = run_conversion(plan, opts, on_event, &mut report) {
        report.status = VolumeStatus::Failed;
        report.error = Some(e.to_string());
    }
    report.millis = start.elapsed().as_millis();
    on_event(Event::VolumeFinished(&report));
    report
}

fn run_conversion(
    plan: &PlannedVolume,
    opts: &ConvertOptions,
    on_event: &(dyn Fn(Event) + Sync),
    report: &mut VolumeReport,
) -> Result<()> {
    let loaded = plan.source.load()?;
    report.pages_in = loaded.pages.len();
    report.bytes_in = loaded.bytes_in;
    if loaded.pages.is_empty() {
        return Err(Error::Input(format!(
            "{}: no images found",
            plan.source.path.display()
        )));
    }
    on_event(Event::VolumeStarted {
        source: &plan.source,
        pages: loaded.pages.len(),
    });

    let info = volume_info(loaded.comic_info.as_deref(), &plan.source, opts);
    let direction = resolve_direction(opts.direction, &info);
    report.direction = Some(direction);
    let pipeline = Pipeline::build(&opts.pipeline)?;
    let total = loaded.pages.len();

    let results: Vec<Result<ProcessedPage>> = loaded
        .pages
        .par_iter()
        .enumerate()
        .map(|(index, raw)| {
            let ctx = PageContext {
                profile: &opts.profile,
                direction,
                index,
                total,
            };
            let r = process_page(&raw.data, &raw.name, &pipeline, &ctx, &opts.encode);
            on_event(Event::PageProcessed);
            r
        })
        .collect();

    let mut encoded = Vec::new();
    for (raw, result) in loaded.pages.iter().zip(results) {
        match result {
            Ok(p) => encoded.extend(p.encoded),
            Err(e @ Error::Image { .. }) => {
                tracing::warn!("{}: skipping page: {e}", plan.source.path.display());
                report.skipped_pages.push(raw.name.clone());
            }
            Err(e) => return Err(e),
        }
    }
    if encoded.is_empty() {
        return Err(Error::Input(format!(
            "{}: no page could be decoded",
            plan.source.path.display()
        )));
    }

    (report.pages_out, report.bytes_out) = write_output(plan, opts, info, direction, encoded)?;
    Ok(())
}

/// Runs the pipeline on a single page (1-based) for previewing settings.
pub fn preview_page(
    source: &VolumeSource,
    page_number: usize,
    opts: &ConvertOptions,
) -> Result<Vec<Encoded>> {
    let names = source.page_names()?;
    if page_number == 0 || page_number > names.len() {
        return Err(Error::Input(format!(
            "page {page_number} out of range (volume has {} pages)",
            names.len()
        )));
    }
    let loaded = source.load()?;
    let raw = &loaded.pages[page_number - 1];
    let info = volume_info(loaded.comic_info.as_deref(), source, opts);
    let ctx = PageContext {
        profile: &opts.profile,
        direction: resolve_direction(opts.direction, &info),
        index: page_number - 1,
        total: loaded.pages.len(),
    };
    let pipeline = Pipeline::build(&opts.pipeline)?;
    let processed = process_page(&raw.data, &raw.name, &pipeline, &ctx, &opts.encode)?;
    Ok(processed.encoded.into_iter().map(|(e, _)| e).collect())
}
