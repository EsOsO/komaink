use image::{DynamicImage, ImageBuffer, Pixel};

use super::{normalize, param, StepInfo};
use crate::page::{Page, PageContext};
use crate::pipeline::{Params, Step};
use crate::Result;

pub const INFO: StepInfo = StepInfo {
    name: "sharpen",
    geometry: false,
    summary: "Unsharp mask sharpening (restores crispness after downscaling)",
    params: &[
        param(
            "sigma",
            "1.0",
            "blur radius of the mask; larger = coarser details",
        ),
        param("amount", "0.6", "strength of the effect"),
        param(
            "threshold",
            "2",
            "minimum difference (0-255) to sharpen, avoids amplifying noise",
        ),
    ],
};

struct Sharpen {
    sigma: f32,
    amount: f32,
    threshold: u8,
}

pub fn build(p: &mut Params) -> Result<Box<dyn Step>> {
    let threshold = p.u32("threshold", 2)?;
    if threshold > 255 {
        return Err(p.error("'threshold' must be between 0 and 255"));
    }
    Ok(Box::new(Sharpen {
        sigma: p.f32_in("sigma", 1.0, 0.1, 20.0)?,
        amount: p.f32_in("amount", 0.6, 0.0, 10.0)?,
        threshold: threshold as u8,
    }))
}

impl Sharpen {
    fn unsharp<P>(&self, buf: &ImageBuffer<P, Vec<u8>>) -> ImageBuffer<P, Vec<u8>>
    where
        P: Pixel<Subpixel = u8> + 'static,
    {
        let blurred = image::imageops::blur(buf, self.sigma);
        let mut out = buf.clone();
        let dst: &mut [u8] = &mut out;
        let blur: &[u8] = &blurred;
        let threshold = self.threshold as f32;
        for (o, b) in dst.iter_mut().zip(blur) {
            let diff = *o as f32 - *b as f32;
            if diff.abs() >= threshold {
                *o = (*o as f32 + self.amount * diff).round().clamp(0.0, 255.0) as u8;
            }
        }
        out
    }
}

impl Step for Sharpen {
    fn name(&self) -> &'static str {
        "sharpen"
    }

    fn apply(&self, page: Page, _ctx: &PageContext) -> Result<Vec<Page>> {
        if self.amount == 0.0 {
            return Ok(vec![page]);
        }
        let image = match normalize(page.image) {
            DynamicImage::ImageLuma8(g) => DynamicImage::ImageLuma8(self.unsharp(&g)),
            DynamicImage::ImageRgb8(c) => DynamicImage::ImageRgb8(self.unsharp(&c)),
            other => other,
        };
        Ok(vec![Page { image, ..page }])
    }
}
