//! Built-in pipeline steps and their registry.

mod autocrop;
mod denoise;
mod grayscale;
mod levels;
mod quantize;
mod resize;
mod sharpen;
mod split;
mod upscale_ai;

use image::DynamicImage;

use crate::pipeline::{Params, Step, StepSpec};
use crate::{Error, Result};

/// Documentation of a step parameter.
#[derive(Clone, Copy, Debug)]
pub struct ParamInfo {
    pub name: &'static str,
    pub default: &'static str,
    pub help: &'static str,
}

/// Documentation of a step.
#[derive(Clone, Copy, Debug)]
pub struct StepInfo {
    pub name: &'static str,
    pub summary: &'static str,
    /// Whether this step can change the image geometry or page count.
    pub geometry: bool,
    pub params: &'static [ParamInfo],
}

type Builder = fn(&mut Params) -> Result<Box<dyn Step>>;

struct StepEntry {
    info: StepInfo,
    build: Builder,
}

const fn param(name: &'static str, default: &'static str, help: &'static str) -> ParamInfo {
    ParamInfo {
        name,
        default,
        help,
    }
}

static REGISTRY: &[StepEntry] = &[
    StepEntry {
        info: split::INFO,
        build: split::build,
    },
    StepEntry {
        info: autocrop::INFO,
        build: autocrop::build,
    },
    StepEntry {
        info: denoise::INFO,
        build: denoise::build,
    },
    StepEntry {
        info: upscale_ai::INFO,
        build: upscale_ai::build,
    },
    StepEntry {
        info: grayscale::INFO,
        build: grayscale::build,
    },
    StepEntry {
        info: levels::INFO,
        build: levels::build,
    },
    StepEntry {
        info: resize::INFO,
        build: resize::build,
    },
    StepEntry {
        info: sharpen::INFO,
        build: sharpen::build,
    },
    StepEntry {
        info: quantize::INFO,
        build: quantize::build,
    },
    StepEntry {
        info: quantize::DITHER_INFO,
        build: quantize::build_dither,
    },
];

/// All available steps.
pub fn step_infos() -> impl Iterator<Item = &'static StepInfo> {
    REGISTRY.iter().map(|e| &e.info)
}

pub fn step_info(name: &str) -> Option<&'static StepInfo> {
    step_infos().find(|i| i.name == name)
}

/// Builds a step from its specification, validating parameters.
pub fn build_step(spec: &StepSpec) -> Result<Box<dyn Step>> {
    let entry = REGISTRY
        .iter()
        .find(|e| e.info.name == spec.name)
        .ok_or_else(|| Error::UnknownStep(spec.name.clone()))?;
    let mut params = Params::new(entry.info.name, &spec.params);
    let step = (entry.build)(&mut params)?;
    params.finish()?;
    Ok(step)
}

/// Applies a byte-level transform to every channel of the image,
/// normalizing exotic formats to 8-bit gray or RGB.
pub(crate) fn map_subpixels(image: DynamicImage, f: impl Fn(u8) -> u8) -> DynamicImage {
    match image {
        DynamicImage::ImageLuma8(mut b) => {
            let raw: &mut [u8] = &mut b;
            raw.iter_mut().for_each(|p| *p = f(*p));
            DynamicImage::ImageLuma8(b)
        }
        other => {
            let mut b = to_work_rgb(other);
            let raw: &mut [u8] = &mut b;
            raw.iter_mut().for_each(|p| *p = f(*p));
            DynamicImage::ImageRgb8(b)
        }
    }
}

/// Converts any non-gray image to 8-bit RGB (manga pages have no useful alpha).
pub(crate) fn to_work_rgb(image: DynamicImage) -> image::RgbImage {
    match image {
        DynamicImage::ImageRgb8(b) => b,
        other => other.to_rgb8(),
    }
}

/// Normalizes an image to either 8-bit gray or 8-bit RGB.
pub(crate) fn normalize(image: DynamicImage) -> DynamicImage {
    match image {
        DynamicImage::ImageLuma8(_) | DynamicImage::ImageRgb8(_) => image,
        DynamicImage::ImageLumaA8(_)
        | DynamicImage::ImageLuma16(_)
        | DynamicImage::ImageLumaA16(_) => DynamicImage::ImageLuma8(image.to_luma8()),
        other => DynamicImage::ImageRgb8(other.to_rgb8()),
    }
}
