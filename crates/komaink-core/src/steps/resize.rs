use image::imageops::FilterType;
use image::GenericImageView;

use super::{param, StepInfo};
use crate::page::{Page, PageContext};
use crate::pipeline::{Params, Step};
use crate::Result;

pub const INFO: StepInfo = StepInfo {
    name: "resize",
    geometry: true,
    summary: "Scale the page to the device resolution (keeping aspect ratio)",
    params: &[
        param(
            "mode",
            "fit",
            "fit (whole page visible) | width | height | stretch",
        ),
        param(
            "filter",
            "lanczos3",
            "lanczos3 | catmull-rom | gaussian | triangle | nearest",
        ),
        param(
            "upscale",
            "true",
            "allow enlarging pages smaller than the screen",
        ),
        param(
            "downscale",
            "true",
            "allow shrinking pages larger than the screen",
        ),
        param("width", "<profile>", "target width in pixels"),
        param("height", "<profile>", "target height in pixels"),
    ],
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Fit,
    Width,
    Height,
    Stretch,
}

struct Resize {
    mode: Mode,
    filter: FilterType,
    upscale: bool,
    downscale: bool,
    width: Option<u32>,
    height: Option<u32>,
}

pub fn build(p: &mut Params) -> Result<Box<dyn Step>> {
    let step = Resize {
        mode: p.choice(
            "mode",
            Mode::Fit,
            &[
                ("fit", Mode::Fit),
                ("width", Mode::Width),
                ("height", Mode::Height),
                ("stretch", Mode::Stretch),
            ],
        )?,
        filter: p.choice(
            "filter",
            FilterType::Lanczos3,
            &[
                ("lanczos3", FilterType::Lanczos3),
                ("catmull-rom", FilterType::CatmullRom),
                ("gaussian", FilterType::Gaussian),
                ("triangle", FilterType::Triangle),
                ("nearest", FilterType::Nearest),
            ],
        )?,
        upscale: p.bool("upscale", true)?,
        downscale: p.bool("downscale", true)?,
        width: p.opt_u32("width")?,
        height: p.opt_u32("height")?,
    };
    if step.width == Some(0) || step.height == Some(0) {
        return Err(p.error("'width' and 'height' must be > 0"));
    }
    Ok(Box::new(step))
}

/// Computes the new size, or `None` if the page must stay untouched.
fn target_size(w: u32, h: u32, tw: u32, th: u32, mode: Mode) -> (u32, u32) {
    let (sx, sy) = (tw as f64 / w as f64, th as f64 / h as f64);
    let scale = match mode {
        Mode::Fit => sx.min(sy),
        Mode::Width => sx,
        Mode::Height => sy,
        Mode::Stretch => return (tw, th),
    };
    let nw = ((w as f64 * scale).round() as u32).max(1);
    let nh = ((h as f64 * scale).round() as u32).max(1);
    (nw, nh)
}

impl Step for Resize {
    fn name(&self) -> &'static str {
        "resize"
    }

    fn apply(&self, page: Page, ctx: &PageContext) -> Result<Vec<Page>> {
        let (w, h) = page.image.dimensions();
        let tw = self.width.unwrap_or(ctx.profile.width);
        let th = self.height.unwrap_or(ctx.profile.height);
        let (nw, nh) = target_size(w, h, tw, th, self.mode);
        let growing = nw as u64 * nh as u64 > w as u64 * h as u64;
        if (nw, nh) == (w, h) || (growing && !self.upscale) || (!growing && !self.downscale) {
            return Ok(vec![page]);
        }
        Ok(vec![Page {
            image: page.image.resize_exact(nw, nh, self.filter),
            ..page
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_keeps_aspect_ratio() {
        assert_eq!(target_size(1000, 2000, 1072, 1448, Mode::Fit), (724, 1448));
        assert_eq!(target_size(2000, 2000, 1072, 1448, Mode::Fit), (1072, 1072));
        assert_eq!(
            target_size(1000, 2000, 1072, 1448, Mode::Width),
            (1072, 2144)
        );
        assert_eq!(
            target_size(1000, 2000, 1072, 1448, Mode::Stretch),
            (1072, 1448)
        );
    }
}
