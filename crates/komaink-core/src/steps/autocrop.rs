use image::{GenericImageView, GrayImage};

use super::{param, StepInfo};
use crate::page::{Page, PageContext};
use crate::pipeline::{Params, Step};
use crate::Result;

pub const INFO: StepInfo = StepInfo {
    name: "autocrop",
    geometry: true,
    summary: "Remove uniform white/black margins around the page",
    params: &[
        param(
            "background",
            "auto",
            "auto (detected per side) | white | black",
        ),
        param(
            "threshold",
            "24",
            "max distance (0-255) from pure white/black to be considered background",
        ),
        param(
            "tolerance",
            "0.005",
            "fraction of non-background pixels allowed in a blank line",
        ),
        param(
            "max",
            "0.2",
            "maximum fraction of width/height removed from each side",
        ),
        param("padding", "0", "pixels of margin kept after cropping"),
    ],
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Background {
    Auto,
    White,
    Black,
}

struct AutoCrop {
    background: Background,
    threshold: u8,
    tolerance: f32,
    max: f32,
    padding: u32,
}

pub fn build(p: &mut Params) -> Result<Box<dyn Step>> {
    let threshold = p.u32("threshold", 24)?;
    if threshold > 254 {
        return Err(p.error("'threshold' must be between 0 and 254"));
    }
    Ok(Box::new(AutoCrop {
        background: p.choice(
            "background",
            Background::Auto,
            &[
                ("auto", Background::Auto),
                ("white", Background::White),
                ("black", Background::Black),
            ],
        )?,
        threshold: threshold as u8,
        tolerance: p.f32_in("tolerance", 0.005, 0.0, 0.5)?,
        max: p.f32_in("max", 0.2, 0.0, 0.45)?,
        padding: p.u32("padding", 0)?,
    }))
}

#[derive(Clone, Copy)]
enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

impl AutoCrop {
    fn is_bg(&self, v: u8, white: bool) -> bool {
        if white {
            v >= 255 - self.threshold
        } else {
            v <= self.threshold
        }
    }

    /// Whether the `offset`-th line from `side` is blank for the given background.
    fn blank(&self, g: &GrayImage, side: Side, offset: u32, white: bool) -> bool {
        let (w, h) = g.dimensions();
        let (len, pixel): (u32, Box<dyn Fn(u32) -> u8>) = match side {
            Side::Top => (w, Box::new(move |i| g.get_pixel(i, offset).0[0])),
            Side::Bottom => (w, Box::new(move |i| g.get_pixel(i, h - 1 - offset).0[0])),
            Side::Left => (h, Box::new(move |i| g.get_pixel(offset, i).0[0])),
            Side::Right => (h, Box::new(move |i| g.get_pixel(w - 1 - offset, i).0[0])),
        };
        let allowed = (len as f32 * self.tolerance) as u32;
        let mut foreground = 0;
        for i in 0..len {
            if !self.is_bg(pixel(i), white) {
                foreground += 1;
                if foreground > allowed {
                    return false;
                }
            }
        }
        true
    }

    fn margin(&self, g: &GrayImage, side: Side, limit: u32) -> u32 {
        let candidates: &[bool] = match self.background {
            Background::White => &[true],
            Background::Black => &[false],
            Background::Auto => &[true, false],
        };
        let Some(&white) = candidates
            .iter()
            .find(|&&white| self.blank(g, side, 0, white))
        else {
            return 0;
        };
        let mut n = 0;
        while n < limit && self.blank(g, side, n, white) {
            n += 1;
        }
        n
    }
}

impl Step for AutoCrop {
    fn name(&self) -> &'static str {
        "autocrop"
    }

    fn apply(&self, page: Page, _ctx: &PageContext) -> Result<Vec<Page>> {
        let (w, h) = page.image.dimensions();
        if w < 16 || h < 16 {
            return Ok(vec![page]);
        }
        let g = page.image.to_luma8();
        let max_x = (w as f32 * self.max) as u32;
        let max_y = (h as f32 * self.max) as u32;
        let top = self
            .margin(&g, Side::Top, max_y)
            .saturating_sub(self.padding);
        let bottom = self
            .margin(&g, Side::Bottom, max_y)
            .saturating_sub(self.padding);
        let left = self
            .margin(&g, Side::Left, max_x)
            .saturating_sub(self.padding);
        let right = self
            .margin(&g, Side::Right, max_x)
            .saturating_sub(self.padding);
        if top + bottom + left + right == 0 {
            return Ok(vec![page]);
        }
        let nw = w - left - right;
        let nh = h - top - bottom;
        Ok(vec![Page {
            image: page.image.crop_imm(left, top, nw, nh),
            ..page
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::ReadingDirection;
    use crate::profile::ProfileRegistry;
    use image::{DynamicImage, Luma};

    #[test]
    fn crops_white_margins_and_respects_padding() {
        let mut img = GrayImage::from_pixel(100, 200, Luma([255]));
        for y in 20..180 {
            for x in 10..90 {
                img.put_pixel(x, y, Luma([(x + y) as u8 % 120]));
            }
        }
        let reg = ProfileRegistry::builtin();
        let ctx = PageContext {
            profile: reg.get("kobo-sage").unwrap(),
            direction: ReadingDirection::Rtl,
            index: 0,
            total: 1,
        };
        let step = build(&mut Params::new("autocrop", &Default::default())).unwrap();
        let out = step
            .apply(Page::new(DynamicImage::ImageLuma8(img.clone())), &ctx)
            .unwrap();
        assert_eq!(out[0].image.dimensions(), (80, 160));

        let mut t = toml::Table::new();
        t.insert("padding".into(), 2.into());
        let step = build(&mut Params::new("autocrop", &t)).unwrap();
        let out = step
            .apply(Page::new(DynamicImage::ImageLuma8(img)), &ctx)
            .unwrap();
        assert_eq!(out[0].image.dimensions(), (84, 164));
    }

    #[test]
    fn blank_page_crop_is_bounded_by_max() {
        let img = GrayImage::from_pixel(100, 100, Luma([255]));
        let reg = ProfileRegistry::builtin();
        let ctx = PageContext {
            profile: reg.get("kobo-sage").unwrap(),
            direction: ReadingDirection::Rtl,
            index: 0,
            total: 1,
        };
        let step = build(&mut Params::new("autocrop", &Default::default())).unwrap();
        let out = step
            .apply(Page::new(DynamicImage::ImageLuma8(img)), &ctx)
            .unwrap();
        assert_eq!(out[0].image.dimensions(), (60, 60));
    }
}
