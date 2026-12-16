use image::DynamicImage;

use super::{normalize, param, StepInfo};
use crate::page::{Page, PageContext};
use crate::pipeline::{Params, Step};
use crate::Result;

pub const INFO: StepInfo = StepInfo {
    name: "quantize",
    geometry: false,
    summary:
        "Reduce gray levels to what the panel can display (smaller files, no banding surprises)",
    params: &[
        param(
            "levels",
            "<profile>",
            "number of levels per channel (2-256), e-ink panels usually show 16",
        ),
        param("dither", "none", "none | floyd-steinberg | ordered"),
        param("color", "false", "also quantize color pages (per channel)"),
    ],
};

pub const DITHER_INFO: StepInfo = StepInfo {
    name: "dither",
    geometry: false,
    summary: "Same as `quantize` but with Floyd-Steinberg dithering enabled by default",
    params: &[
        param(
            "levels",
            "<profile>",
            "number of levels per channel (2-256)",
        ),
        param(
            "dither",
            "floyd-steinberg",
            "none | floyd-steinberg | ordered",
        ),
        param("color", "false", "also dither color pages (per channel)"),
    ],
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Dither {
    None,
    FloydSteinberg,
    Ordered,
}

struct Quantize {
    name: &'static str,
    levels: Option<u32>,
    dither: Dither,
    color: bool,
}

fn build_with(p: &mut Params, name: &'static str, default: Dither) -> Result<Box<dyn Step>> {
    let levels = p.opt_u32("levels")?;
    if levels.is_some_and(|l| !(2..=256).contains(&l)) {
        return Err(p.error("'levels' must be between 2 and 256"));
    }
    Ok(Box::new(Quantize {
        name,
        levels,
        dither: p.choice(
            "dither",
            default,
            &[
                ("none", Dither::None),
                ("floyd-steinberg", Dither::FloydSteinberg),
                ("fs", Dither::FloydSteinberg),
                ("ordered", Dither::Ordered),
            ],
        )?,
        color: p.bool("color", false)?,
    }))
}

pub fn build(p: &mut Params) -> Result<Box<dyn Step>> {
    build_with(p, "quantize", Dither::None)
}

pub fn build_dither(p: &mut Params) -> Result<Box<dyn Step>> {
    build_with(p, "dither", Dither::FloydSteinberg)
}

const BAYER4: [f32; 16] = [
    0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.,
];

/// Quantizes interleaved 8-bit data with `c` channels in place.
fn quantize(data: &mut [u8], width: usize, c: usize, levels: u32, dither: Dither) {
    let step = 255.0 / (levels - 1) as f32;
    let q = |v: f32| ((v / step).round() * step).round().clamp(0.0, 255.0);
    let row = width * c;
    match dither {
        Dither::None => data.iter_mut().for_each(|v| *v = q(*v as f32) as u8),
        Dither::Ordered => {
            for (i, v) in data.iter_mut().enumerate() {
                let (x, y) = ((i % row) / c, i / row);
                let t = (BAYER4[(y % 4) * 4 + x % 4] + 0.5) / 16.0 - 0.5;
                *v = q(*v as f32 + t * step) as u8;
            }
        }
        Dither::FloydSteinberg => {
            let height = data.len() / row;
            let mut buf: Vec<f32> = data.iter().map(|&v| v as f32).collect();
            for y in 0..height {
                for x in 0..width {
                    for ch in 0..c {
                        let i = y * row + x * c + ch;
                        let old = buf[i];
                        let new = q(old);
                        data[i] = new as u8;
                        let err = old - new;
                        if x + 1 < width {
                            buf[i + c] += err * 7.0 / 16.0;
                        }
                        if y + 1 < height {
                            if x > 0 {
                                buf[i + row - c] += err * 3.0 / 16.0;
                            }
                            buf[i + row] += err * 5.0 / 16.0;
                            if x + 1 < width {
                                buf[i + row + c] += err / 16.0;
                            }
                        }
                    }
                }
            }
        }
    }
}

impl Step for Quantize {
    fn name(&self) -> &'static str {
        self.name
    }

    fn apply(&self, page: Page, ctx: &PageContext) -> Result<Vec<Page>> {
        let levels = self.levels.unwrap_or(ctx.profile.gray_levels as u32);
        if levels >= 256 {
            return Ok(vec![page]);
        }
        let image = match normalize(page.image) {
            DynamicImage::ImageLuma8(mut g) => {
                let w = g.width() as usize;
                quantize(&mut g, w, 1, levels, self.dither);
                DynamicImage::ImageLuma8(g)
            }
            DynamicImage::ImageRgb8(mut b) if self.color => {
                let w = b.width() as usize;
                quantize(&mut b, w, 3, levels, self.dither);
                DynamicImage::ImageRgb8(b)
            }
            other => other,
        };
        Ok(vec![Page { image, ..page }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixteen_levels_are_multiples_of_17() {
        for dither in [Dither::None, Dither::Ordered, Dither::FloydSteinberg] {
            let mut data: Vec<u8> = (0..=255).collect();
            quantize(&mut data, 16, 1, 16, dither);
            assert!(data.iter().all(|v| v % 17 == 0), "{dither:?}");
        }
    }

    #[test]
    fn floyd_steinberg_preserves_mean() {
        let mut data = vec![100u8; 64 * 64];
        quantize(&mut data, 64, 1, 2, Dither::FloydSteinberg);
        let mean = data.iter().map(|&v| v as f64).sum::<f64>() / data.len() as f64;
        assert!((mean - 100.0).abs() < 4.0, "{mean}");
    }
}
