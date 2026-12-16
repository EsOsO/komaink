use image::{DynamicImage, ImageBuffer, Pixel};

use super::{normalize, param, StepInfo};
use crate::page::{Page, PageContext};
use crate::pipeline::{Params, Step};
use crate::Result;

pub const INFO: StepInfo = StepInfo {
    name: "denoise",
    geometry: false,
    summary: "Median filter removing JPEG artifacts and scan noise (disabled by default)",
    params: &[param(
        "radius",
        "1",
        "filter radius in pixels (1 = 3x3, 2 = 5x5, max 3)",
    )],
};

struct Denoise {
    radius: u32,
}

pub fn build(p: &mut Params) -> Result<Box<dyn Step>> {
    let radius = p.u32("radius", 1)?;
    if !(1..=3).contains(&radius) {
        return Err(p.error("'radius' must be between 1 and 3"));
    }
    Ok(Box::new(Denoise { radius }))
}

fn median<P>(buf: &ImageBuffer<P, Vec<u8>>, r: u32) -> ImageBuffer<P, Vec<u8>>
where
    P: Pixel<Subpixel = u8>,
{
    let (w, h) = buf.dimensions();
    let c = P::CHANNEL_COUNT as usize;
    let src: &[u8] = buf;
    let mut out = buf.clone();
    let dst: &mut [u8] = &mut out;
    let r = r as i64;
    let mut window = Vec::with_capacity(((2 * r + 1) * (2 * r + 1)) as usize);
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            for ch in 0..c {
                window.clear();
                for dy in -r..=r {
                    let yy = (y + dy).clamp(0, h as i64 - 1) as usize;
                    for dx in -r..=r {
                        let xx = (x + dx).clamp(0, w as i64 - 1) as usize;
                        window.push(src[(yy * w as usize + xx) * c + ch]);
                    }
                }
                let mid = window.len() / 2;
                let (_, m, _) = window.select_nth_unstable(mid);
                dst[(y as usize * w as usize + x as usize) * c + ch] = *m;
            }
        }
    }
    out
}

impl Step for Denoise {
    fn name(&self) -> &'static str {
        "denoise"
    }

    fn apply(&self, page: Page, _ctx: &PageContext) -> Result<Vec<Page>> {
        let image = match normalize(page.image) {
            DynamicImage::ImageLuma8(g) => DynamicImage::ImageLuma8(median(&g, self.radius)),
            DynamicImage::ImageRgb8(c) => DynamicImage::ImageRgb8(median(&c, self.radius)),
            other => other,
        };
        Ok(vec![Page { image, ..page }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, Luma};

    #[test]
    fn removes_salt_noise() {
        let mut g = GrayImage::from_pixel(5, 5, Luma([100]));
        g.put_pixel(2, 2, Luma([255]));
        let out = median(&g, 1);
        assert_eq!(out.get_pixel(2, 2).0[0], 100);
    }
}
