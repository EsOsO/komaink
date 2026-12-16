use image::{DynamicImage, RgbImage};

use super::{param, StepInfo};
use crate::page::{Page, PageContext};
use crate::pipeline::{Params, Step};
use crate::Result;

pub const INFO: StepInfo = StepInfo {
    name: "grayscale",
    geometry: false,
    summary: "Convert pages to grayscale (always on B/W devices, only gray-looking pages on color ones)",
    params: &[
        param("mode", "auto", "auto (B/W profile or page detected as gray) | always | detect (only gray-looking pages)"),
        param("tolerance", "16", "channel difference (0-255) under which a pixel counts as gray"),
        param("max_color", "0.005", "fraction of colored pixels allowed for a page to count as gray"),
    ],
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Auto,
    Always,
    Detect,
}

struct Grayscale {
    mode: Mode,
    tolerance: u8,
    max_color: f32,
}

pub fn build(p: &mut Params) -> Result<Box<dyn Step>> {
    let tolerance = p.u32("tolerance", 16)?;
    if tolerance > 255 {
        return Err(p.error("'tolerance' must be between 0 and 255"));
    }
    Ok(Box::new(Grayscale {
        mode: p.choice(
            "mode",
            Mode::Auto,
            &[
                ("auto", Mode::Auto),
                ("always", Mode::Always),
                ("detect", Mode::Detect),
            ],
        )?,
        tolerance: tolerance as u8,
        max_color: p.f32_in("max_color", 0.005, 0.0, 1.0)?,
    }))
}

impl Grayscale {
    fn looks_gray(&self, img: &RgbImage) -> bool {
        let total = img.width() as u64 * img.height() as u64;
        let allowed = (total as f64 * self.max_color as f64) as u64;
        let mut colored = 0u64;
        for p in img.pixels() {
            let [r, g, b] = p.0;
            let spread = r.max(g).max(b) - r.min(g).min(b);
            if spread > self.tolerance {
                colored += 1;
                if colored > allowed {
                    return false;
                }
            }
        }
        true
    }
}

impl Step for Grayscale {
    fn name(&self) -> &'static str {
        "grayscale"
    }

    fn apply(&self, page: Page, ctx: &PageContext) -> Result<Vec<Page>> {
        if matches!(page.image, DynamicImage::ImageLuma8(_)) {
            return Ok(vec![page]);
        }
        let detect = |img: &DynamicImage| match img.as_rgb8() {
            Some(rgb) => self.looks_gray(rgb),
            None => self.looks_gray(&img.to_rgb8()),
        };
        let convert = match self.mode {
            Mode::Always => true,
            Mode::Auto => !ctx.profile.color || detect(&page.image),
            Mode::Detect => detect(&page.image),
        };
        if !convert {
            return Ok(vec![page]);
        }
        Ok(vec![Page {
            image: DynamicImage::ImageLuma8(page.image.to_luma8()),
            ..page
        }])
    }
}
