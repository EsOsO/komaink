use image::GenericImageView;

use super::{param, StepInfo};
use crate::page::{Page, PageContext, ReadingDirection};
use crate::pipeline::{Params, Step};
use crate::Result;

pub const INFO: StepInfo = StepInfo {
    name: "split",
    geometry: true,
    summary: "Detect double-page spreads (landscape pages) and split, rotate or keep them",
    params: &[
        param(
            "mode",
            "split",
            "split | rotate | keep | both (rotated spread followed by the two halves)",
        ),
        param(
            "order",
            "auto",
            "auto (from reading direction) | rtl (right half first) | ltr",
        ),
        param(
            "ratio",
            "1.0",
            "a page is a spread when width > height * ratio",
        ),
        param("skip_first", "false", "never split the first page (cover)"),
    ],
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Split,
    Rotate,
    Keep,
    Both,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Order {
    Auto,
    Rtl,
    Ltr,
}

struct Split {
    mode: Mode,
    order: Order,
    ratio: f32,
    skip_first: bool,
}

pub fn build(p: &mut Params) -> Result<Box<dyn Step>> {
    Ok(Box::new(Split {
        mode: p.choice(
            "mode",
            Mode::Split,
            &[
                ("split", Mode::Split),
                ("rotate", Mode::Rotate),
                ("keep", Mode::Keep),
                ("both", Mode::Both),
            ],
        )?,
        order: p.choice(
            "order",
            Order::Auto,
            &[
                ("auto", Order::Auto),
                ("rtl", Order::Rtl),
                ("ltr", Order::Ltr),
            ],
        )?,
        ratio: p.f32_in("ratio", 1.0, 0.5, 4.0)?,
        skip_first: p.bool("skip_first", false)?,
    }))
}

impl Step for Split {
    fn name(&self) -> &'static str {
        "split"
    }

    fn apply(&self, page: Page, ctx: &PageContext) -> Result<Vec<Page>> {
        let (w, h) = page.image.dimensions();
        let is_spread = w as f32 > h as f32 * self.ratio;
        if !is_spread || page.double || (self.skip_first && ctx.index == 0) {
            return Ok(vec![page]);
        }
        let rtl = match self.order {
            Order::Auto => ctx.direction == ReadingDirection::Rtl,
            Order::Rtl => true,
            Order::Ltr => false,
        };
        Ok(match self.mode {
            Mode::Keep => vec![Page {
                double: true,
                ..page
            }],
            Mode::Rotate => vec![rotate(&page, rtl)],
            Mode::Split => halves(&page, rtl),
            Mode::Both => {
                let mut v = vec![rotate(&page, rtl)];
                v.extend(halves(&page, rtl));
                v
            }
        })
    }
}

/// Rotates so the half read first ends up on top.
fn rotate(page: &Page, rtl: bool) -> Page {
    let image = if rtl {
        page.image.rotate270()
    } else {
        page.image.rotate90()
    };
    Page {
        image,
        double: true,
    }
}

fn halves(page: &Page, rtl: bool) -> Vec<Page> {
    let (w, h) = page.image.dimensions();
    let mid = w / 2;
    let left = Page::new(page.image.crop_imm(0, 0, mid, h));
    let right = Page::new(page.image.crop_imm(mid, 0, w - mid, h));
    if rtl {
        vec![right, left]
    } else {
        vec![left, right]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::ProfileRegistry;
    use image::{DynamicImage, GrayImage, Luma};

    #[test]
    fn rtl_split_puts_right_half_first() {
        let mut img = GrayImage::new(200, 100);
        for (x, _, p) in img.enumerate_pixels_mut() {
            *p = Luma([if x < 100 { 0 } else { 255 }]);
        }
        let reg = ProfileRegistry::builtin();
        let ctx = PageContext {
            profile: reg.get("kobo-sage").unwrap(),
            direction: ReadingDirection::Rtl,
            index: 3,
            total: 10,
        };
        let step = build(&mut Params::new("split", &Default::default())).unwrap();
        let out = step
            .apply(Page::new(DynamicImage::ImageLuma8(img)), &ctx)
            .unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].image.to_luma8().get_pixel(0, 0).0[0], 255);
        assert_eq!(out[1].image.to_luma8().get_pixel(0, 0).0[0], 0);
        assert_eq!(out[0].image.dimensions(), (100, 100));
    }
}
