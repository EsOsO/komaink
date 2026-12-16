use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use directories::ProjectDirs;
use image::{DynamicImage, GenericImageView, RgbImage};
use sha2::{Digest, Sha256};
use tract_onnx::prelude::*;

use super::{param, to_work_rgb, StepInfo};
use crate::error::IoContext;
use crate::page::{Page, PageContext};
use crate::pipeline::{Params, Step};
use crate::{Error, Result};

const TILE_SIZE: u32 = 256;
const TILE_OVERLAP: u32 = 16;

pub const INFO: StepInfo = StepInfo {
    name: "upscale-ai",
    geometry: true,
    summary: "Upscale manga art with an ONNX model (disabled by default)",
    params: &[param(
        "model",
        "realesrgan-anime",
        "realesrgan-anime | realesrgan-general",
    )],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModelKind {
    RealEsrganAnime,
    RealEsrganGeneral,
}

struct ModelSpec {
    kind: ModelKind,
    name: &'static str,
    url: &'static str,
    sha256: &'static str,
    bytes: u64,
}

const MODELS: &[ModelSpec] = &[
    ModelSpec {
        kind: ModelKind::RealEsrganAnime,
        name: "realesrgan-anime",
        url: "https://huggingface.co/RekluzLabs/realesrgan_anime6b.onnx/resolve/d5377ec6204295bca15f0a7967579dc5e25e2ae6/realesrgan_anime6b.onnx",
        sha256: "45bd54934aeabe8df744c8fdacb9e8846c9b55cb4e60c499db77405d1625a667",
        bytes: 18_352_469,
    },
    ModelSpec {
        kind: ModelKind::RealEsrganGeneral,
        name: "realesrgan-general",
        url: "https://huggingface.co/Heliosoph/realesrgan-onnx/resolve/488e5dda07333179f229a6205d92135eea4c25e9/realesr-general-x4v3.onnx",
        sha256: "09b757accd747d7e423c1d352b3e8f23e77cc5742d04bae958d4eb8082b76fa4",
        bytes: 4_871_181,
    },
];

type Inference = dyn Fn(&RgbImage) -> Result<RgbImage> + Send + Sync;

struct UpscaleAi {
    spec: &'static ModelSpec,
    inference: OnceLock<std::result::Result<Arc<Inference>, String>>,
}

pub fn build(p: &mut Params) -> Result<Box<dyn Step>> {
    let kind = p.choice(
        "model",
        ModelKind::RealEsrganAnime,
        &[
            ("realesrgan-anime", ModelKind::RealEsrganAnime),
            ("realesrgan-general", ModelKind::RealEsrganGeneral),
        ],
    )?;
    let spec = MODELS
        .iter()
        .find(|spec| spec.kind == kind)
        .expect("every model choice has a model specification");
    Ok(Box::new(UpscaleAi {
        spec,
        inference: OnceLock::new(),
    }))
}

fn model_path(spec: &ModelSpec) -> Result<PathBuf> {
    let dirs = ProjectDirs::from("org", "komaink", "komaink").ok_or_else(|| Error::Upscale {
        model: spec.name.to_string(),
        message: "cannot determine the user cache directory".to_string(),
    })?;
    Ok(dirs
        .cache_dir()
        .join("models")
        .join(format!("{}.onnx", spec.name)))
}

fn model_error(spec: &ModelSpec, message: impl ToString) -> Error {
    Error::Upscale {
        model: spec.name.to_string(),
        message: message.to_string(),
    }
}

fn cached_error_message(error: Error) -> String {
    match error {
        Error::Upscale { message, .. } => message,
        error => error.to_string(),
    }
}

fn file_matches(path: &Path, spec: &ModelSpec) -> Result<bool> {
    if !path.is_file() {
        return Ok(false);
    }
    let bytes = std::fs::read(path).io_ctx(path)?;
    Ok(bytes.len() as u64 == spec.bytes && sha256(&bytes) == spec.sha256)
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn host_matches_no_proxy(url: &str, no_proxy: &str) -> bool {
    let Some(host) = url
        .strip_prefix("https://")
        .and_then(|authority| authority.split('/').next())
    else {
        return false;
    };
    let host = host.to_ascii_lowercase();

    no_proxy.split(',').any(|entry| {
        let entry = entry.trim().to_ascii_lowercase();
        let entry = entry
            .strip_prefix("*.")
            .or_else(|| entry.strip_prefix('.'))
            .unwrap_or(&entry);
        let (entry_host, port) = entry
            .rsplit_once(':')
            .map_or((entry, None), |(host, port)| (host, Some(port)));
        if port.is_some_and(|port| port != "443") {
            return false;
        }
        host == entry_host
            || host
                .strip_suffix(entry_host)
                .is_some_and(|prefix| prefix.ends_with('.'))
    })
}

fn bypass_proxy(url: &str) -> bool {
    let no_proxy = std::env::var("no_proxy")
        .or_else(|_| std::env::var("NO_PROXY"))
        .unwrap_or_default();
    host_matches_no_proxy(url, &no_proxy)
}

fn ensure_model(spec: &ModelSpec) -> Result<PathBuf> {
    let path = model_path(spec)?;
    if file_matches(&path, spec)? {
        return Ok(path);
    }

    let cache_dir = path.parent().expect("model path has a parent");
    std::fs::create_dir_all(cache_dir).io_ctx(cache_dir)?;
    if path.exists() {
        std::fs::remove_file(&path).io_ctx(&path)?;
    }

    tracing::info!(
        "Downloading AI upscaling model '{}' ({} MB)",
        spec.name,
        spec.bytes.div_ceil(1_000_000)
    );
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(180))
        .https_only(true)
        .try_proxy_from_env(!bypass_proxy(spec.url))
        .build();
    let response = agent
        .get(spec.url)
        .call()
        .map_err(|error| model_error(spec, format!("download failed: {error}")))?;
    let mut bytes = Vec::with_capacity(spec.bytes as usize);
    response
        .into_reader()
        .take(spec.bytes + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| model_error(spec, format!("download failed: {error}")))?;
    if bytes.len() as u64 != spec.bytes {
        return Err(model_error(
            spec,
            format!("downloaded {} bytes, expected {}", bytes.len(), spec.bytes),
        ));
    }
    if sha256(&bytes) != spec.sha256 {
        return Err(model_error(
            spec,
            "downloaded file failed SHA-256 verification",
        ));
    }

    let mut temporary = tempfile::NamedTempFile::new_in(cache_dir)
        .map_err(|error| model_error(spec, format!("cannot create cache file: {error}")))?;
    temporary
        .write_all(&bytes)
        .and_then(|_| temporary.flush())
        .map_err(|error| model_error(spec, format!("cannot write cache file: {error}")))?;
    temporary
        .persist(&path)
        .map_err(|error| model_error(spec, format!("cannot install cached model: {error}")))?;
    Ok(path)
}

fn load_inference(spec: &'static ModelSpec) -> Result<Arc<Inference>> {
    let path = ensure_model(spec)?;
    let runnable = tract_onnx::onnx()
        .model_for_path(&path)
        .and_then(|model| model.into_optimized())
        .and_then(|model| model.into_runnable())
        .map_err(|error| model_error(spec, format!("cannot load ONNX model: {error}")))?;

    Ok(Arc::new(move |image| infer_image(&runnable, image, spec)))
}

fn infer_image(
    model: &TypedRunnableModel<TypedModel>,
    image: &RgbImage,
    spec: &ModelSpec,
) -> Result<RgbImage> {
    let (width, height) = image.dimensions();
    let stride = TILE_SIZE - 2 * TILE_OVERLAP;
    let mut output: Option<RgbImage> = None;
    let mut y0 = 0;
    while y0 < height {
        let y1 = (y0 + TILE_SIZE).min(height);
        let mut x0 = 0;
        while x0 < width {
            let x1 = (x0 + TILE_SIZE).min(width);
            let tile = image::imageops::crop_imm(image, x0, y0, x1 - x0, y1 - y0).to_image();
            let enhanced = infer_tile(model, &tile, spec)?;
            if enhanced.width() % tile.width() != 0 || enhanced.height() % tile.height() != 0 {
                return Err(model_error(spec, "model output is not an integer scale"));
            }
            let (scale_x, scale_y) = (
                enhanced.width() / tile.width(),
                enhanced.height() / tile.height(),
            );
            if scale_x == 0 || scale_x != scale_y {
                return Err(model_error(
                    spec,
                    "model output is not a uniform integer scale",
                ));
            }
            let full = output.get_or_insert_with(|| {
                RgbImage::new(
                    width.saturating_mul(scale_x),
                    height.saturating_mul(scale_y),
                )
            });
            let left = if x0 == 0 {
                0
            } else {
                TILE_OVERLAP.min(x1 - x0)
            };
            let top = if y0 == 0 {
                0
            } else {
                TILE_OVERLAP.min(y1 - y0)
            };
            let right = if x1 == width {
                x1 - x0
            } else {
                x1 - x0 - TILE_OVERLAP.min(x1 - x0)
            };
            let bottom = if y1 == height {
                y1 - y0
            } else {
                y1 - y0 - TILE_OVERLAP.min(y1 - y0)
            };
            let dest_x = (x0 + left) * scale_x;
            let dest_y = (y0 + top) * scale_y;
            for tile_y in top * scale_y..bottom * scale_y {
                for tile_x in left * scale_x..right * scale_x {
                    full.put_pixel(
                        dest_x + tile_x - left * scale_x,
                        dest_y + tile_y - top * scale_y,
                        *enhanced.get_pixel(tile_x, tile_y),
                    );
                }
            }
            if x1 == width {
                break;
            }
            x0 += stride;
        }
        if y1 == height {
            break;
        }
        y0 += stride;
    }
    output.ok_or_else(|| model_error(spec, "model produced no output"))
}

fn infer_tile(
    model: &TypedRunnableModel<TypedModel>,
    image: &RgbImage,
    spec: &ModelSpec,
) -> Result<RgbImage> {
    let (width, height) = image.dimensions();
    let mut input = tract_onnx::prelude::tract_ndarray::Array4::<f32>::zeros((
        1,
        3,
        height as usize,
        width as usize,
    ));
    for (x, y, pixel) in image.enumerate_pixels() {
        for channel in 0..3 {
            input[[0, channel, y as usize, x as usize]] = pixel[channel] as f32 / 255.0;
        }
    }
    let outputs = model
        .run(tvec!(input.into_tensor().into()))
        .map_err(|error| model_error(spec, format!("inference failed: {error}")))?;
    let output = outputs
        .first()
        .ok_or_else(|| model_error(spec, "model produced no output"))?
        .to_array_view::<f32>()
        .map_err(|error| model_error(spec, format!("invalid model output: {error}")))?;
    if output.ndim() != 4 || output.shape()[0] != 1 || output.shape()[1] != 3 {
        return Err(model_error(
            spec,
            format!("expected NCHW RGB output, got shape {:?}", output.shape()),
        ));
    }
    let (out_height, out_width) = (output.shape()[2], output.shape()[3]);
    let mut pixels = Vec::with_capacity(out_width * out_height * 3);
    for y in 0..out_height {
        for x in 0..out_width {
            for channel in 0..3 {
                let value = output[[0, channel, y, x]].clamp(0.0, 1.0);
                pixels.push((value * 255.0).round() as u8);
            }
        }
    }
    RgbImage::from_raw(out_width as u32, out_height as u32, pixels)
        .ok_or_else(|| model_error(spec, "could not construct image from model output"))
}

fn needs_upscaling(image: &DynamicImage, context: &PageContext) -> bool {
    let (width, height) = image.dimensions();
    (context.profile.width as f64 / width as f64).min(context.profile.height as f64 / height as f64)
        > 1.0
}

impl Step for UpscaleAi {
    fn name(&self) -> &'static str {
        "upscale-ai"
    }

    fn apply(&self, page: Page, ctx: &PageContext) -> Result<Vec<Page>> {
        if !needs_upscaling(&page.image, ctx) {
            return Ok(vec![page]);
        }

        let inference = self
            .inference
            .get_or_init(|| load_inference(self.spec).map_err(cached_error_message))
            .as_ref()
            .map(Arc::clone)
            .map_err(|message| model_error(self.spec, message))?;

        let is_gray = matches!(
            page.image.color(),
            image::ColorType::L8
                | image::ColorType::L16
                | image::ColorType::La8
                | image::ColorType::La16
        );
        let enhanced = inference(&to_work_rgb(page.image))?;
        let image = if is_gray {
            DynamicImage::ImageLuma8(DynamicImage::ImageRgb8(enhanced).to_luma8())
        } else {
            DynamicImage::ImageRgb8(enhanced)
        };
        Ok(vec![Page {
            image,
            double: page.double,
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::PageContext;
    use crate::pipeline::StepSpec;
    use crate::profile::{default_pipeline, Profile};

    fn profile() -> Profile {
        Profile {
            id: "test".into(),
            name: "test".into(),
            width: 1000,
            height: 1000,
            color: true,
            gray_levels: 256,
            pipeline: None,
        }
    }

    #[test]
    fn model_catalog_has_pinned_integrity_metadata() {
        assert!(MODELS.iter().all(|model| {
            model.url.starts_with("https://") && model.sha256.len() == 64 && model.bytes > 0
        }));
    }

    #[test]
    fn no_proxy_supports_hosts_domains_and_https_ports() {
        assert!(host_matches_no_proxy(
            "https://huggingface.co/model",
            ".huggingface.co,localhost"
        ));
        assert!(host_matches_no_proxy(
            "https://cdn.huggingface.co/model",
            "huggingface.co:443"
        ));
        assert!(!host_matches_no_proxy(
            "https://huggingface.co/model",
            "huggingface.co:80,example.com"
        ));
    }

    #[test]
    fn building_the_step_does_not_download_a_model() {
        let spec = StepSpec::new("upscale-ai");
        let step = crate::steps::build_step(&spec).unwrap();
        assert_eq!(step.name(), "upscale-ai");
    }

    #[test]
    fn derived_pipeline_keeps_upscaling_opt_in_before_resize() {
        let pipeline = default_pipeline(&profile());
        let upscale = pipeline
            .step
            .iter()
            .position(|step| step.name == "upscale-ai")
            .unwrap();
        let resize = pipeline
            .step
            .iter()
            .position(|step| step.name == "resize")
            .unwrap();
        assert!(!pipeline.step[upscale].enabled);
        assert!(upscale < resize);
    }

    #[test]
    fn pages_already_at_profile_resolution_do_not_need_a_model() {
        let profile = profile();
        let context = PageContext {
            profile: &profile,
            direction: crate::page::ReadingDirection::Ltr,
            index: 0,
            total: 1,
        };
        let image = DynamicImage::new_rgb8(1200, 1000);
        assert!(!needs_upscaling(&image, &context));
    }
}
