use image::DynamicImage;

use super::{map_subpixels, param, StepInfo};
use crate::page::{Page, PageContext};
use crate::pipeline::{Params, Step};
use crate::Result;

pub const INFO: StepInfo = StepInfo {
    name: "levels",
    summary: "Auto-levels (histogram stretch), gamma and contrast correction",
    params: &[
        param(
            "auto",
            "true",
            "stretch the histogram so the darkest/brightest pixels become black/white",
        ),
        param(
            "black_clip",
            "0.5",
            "percentage of darkest pixels clipped to black by auto-levels",
        ),
        param(
            "white_clip",
            "0.5",
            "percentage of brightest pixels clipped to white by auto-levels",
        ),
        param(
            "gamma",
            "<profile>",
            "gamma correction (>1 darkens, useful on e-ink; 1 = none)",
        ),
        param("contrast", "0.0", "contrast adjustment from -1.0 to 1.0"),
    ],
};

struct Levels {
    auto: bool,
    black_clip: f32,
    white_clip: f32,
    gamma: Option<f32>,
    contrast: f32,
}

pub fn build(p: &mut Params) -> Result<Box<dyn Step>> {
    let gamma = p.opt_f32("gamma")?;
    if gamma.is_some_and(|g| !(0.1..=5.0).contains(&g)) {
        return Err(p.error("'gamma' must be between 0.1 and 5.0"));
    }
    Ok(Box::new(Levels {
        auto: p.bool("auto", true)?,
        black_clip: p.f32_in("black_clip", 0.5, 0.0, 20.0)?,
        white_clip: p.f32_in("white_clip", 0.5, 0.0, 20.0)?,
        gamma,
        contrast: p.f32_in("contrast", 0.0, -1.0, 1.0)?,
    }))
}

impl Levels {
    fn bounds(&self, image: &DynamicImage) -> (u8, u8) {
        if !self.auto {
            return (0, 255);
        }
        let mut hist = [0u64; 256];
        match image {
            DynamicImage::ImageLuma8(g) => g.pixels().for_each(|p| hist[p.0[0] as usize] += 1),
            other => other
                .to_luma8()
                .pixels()
                .for_each(|p| hist[p.0[0] as usize] += 1),
        }
        let total: u64 = hist.iter().sum();
        let lo_limit = (total as f64 * self.black_clip as f64 / 100.0) as u64;
        let hi_limit = (total as f64 * self.white_clip as f64 / 100.0) as u64;
        let mut acc = 0;
        let lo = (0..256).find(|&v| {
            acc += hist[v];
            acc > lo_limit
        });
        acc = 0;
        let hi = (0..256).rev().find(|&v| {
            acc += hist[v];
            acc > hi_limit
        });
        match (lo, hi) {
            // Avoid amplifying nearly uniform pages (blank pages, flat tones).
            (Some(lo), Some(hi)) if hi > lo + 64 => (lo as u8, hi as u8),
            _ => (0, 255),
        }
    }

    fn lut(&self, lo: u8, hi: u8, gamma: f32) -> [u8; 256] {
        let mut lut = [0u8; 256];
        let range = (hi as f32 - lo as f32).max(1.0);
        for (v, out) in lut.iter_mut().enumerate() {
            let mut x = ((v as f32 - lo as f32) / range).clamp(0.0, 1.0);
            x = x.powf(gamma);
            x = (x - 0.5) * (1.0 + self.contrast) + 0.5;
            *out = (x * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        lut
    }
}

impl Step for Levels {
    fn name(&self) -> &'static str {
        "levels"
    }

    fn apply(&self, page: Page, ctx: &PageContext) -> Result<Vec<Page>> {
        let gamma = self.gamma.unwrap_or(ctx.profile.gamma);
        let (lo, hi) = self.bounds(&page.image);
        let lut = self.lut(lo, hi, gamma);
        if lut.iter().enumerate().all(|(i, &v)| i as u8 == v) {
            return Ok(vec![page]);
        }
        Ok(vec![Page {
            image: map_subpixels(page.image, |v| lut[v as usize]),
            ..page
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lut_stretches_and_applies_gamma() {
        let l = Levels {
            auto: true,
            black_clip: 0.0,
            white_clip: 0.0,
            gamma: None,
            contrast: 0.0,
        };
        let lut = l.lut(20, 220, 1.0);
        assert_eq!((lut[0], lut[20], lut[220], lut[255]), (0, 0, 255, 255));
        let lut = l.lut(0, 255, 2.0);
        assert_eq!(lut[128], 64);
    }
}
