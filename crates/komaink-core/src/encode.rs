//! Image encoding: PNG (with 4-bit gray when possible), JPEG or lossless WebP.

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, GenericImageView};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageFormat {
    /// PNG for grayscale pages, JPEG for color pages.
    #[default]
    Auto,
    Png,
    Jpeg,
    Webp,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EncodeOptions {
    pub format: ImageFormat,
    /// JPEG quality (1-100).
    pub quality: u8,
}

impl Default for EncodeOptions {
    fn default() -> Self {
        Self {
            format: ImageFormat::Auto,
            quality: 85,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Encoded {
    pub bytes: Vec<u8>,
    pub ext: &'static str,
    pub width: u32,
    pub height: u32,
}

pub fn encode(img: &DynamicImage, opts: &EncodeOptions) -> Result<Encoded> {
    let (width, height) = img.dimensions();
    let is_gray = matches!(
        img,
        DynamicImage::ImageLuma8(_) | DynamicImage::ImageLuma16(_) | DynamicImage::ImageLumaA8(_)
    );
    let format = match opts.format {
        ImageFormat::Auto if is_gray => ImageFormat::Png,
        ImageFormat::Auto => ImageFormat::Jpeg,
        f => f,
    };
    let (bytes, ext) = match format {
        ImageFormat::Jpeg => (encode_jpeg(img, opts.quality)?, "jpg"),
        ImageFormat::Webp => (encode_webp(img)?, "webp"),
        ImageFormat::Png | ImageFormat::Auto => (encode_png(img)?, "png"),
    };
    Ok(Encoded {
        bytes,
        ext,
        width,
        height,
    })
}

fn encode_jpeg(img: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut buf, quality.clamp(1, 100));
    let res = match img {
        DynamicImage::ImageLuma8(g) => enc.encode_image(g),
        DynamicImage::ImageRgb8(c) => enc.encode_image(c),
        DynamicImage::ImageLuma16(_) | DynamicImage::ImageLumaA8(_) => {
            enc.encode_image(&img.to_luma8())
        }
        other => enc.encode_image(&other.to_rgb8()),
    };
    res.map_err(|source| Error::Image {
        context: "JPEG encoding".into(),
        source,
    })?;
    Ok(buf)
}

fn encode_png(img: &DynamicImage) -> Result<Vec<u8>> {
    let (w, h) = img.dimensions();
    let (color, depth, data) = match img {
        DynamicImage::ImageLuma8(g) => gray_data(g.as_raw(), w as usize),
        DynamicImage::ImageLuma16(_) | DynamicImage::ImageLumaA8(_) => {
            let g = img.to_luma8();
            gray_data(g.as_raw(), w as usize)
        }
        DynamicImage::ImageRgb8(c) => (
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            c.as_raw().clone(),
        ),
        other => (
            png::ColorType::Rgb,
            png::BitDepth::Eight,
            other.to_rgb8().into_raw(),
        ),
    };
    let mut buf = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut buf, w, h);
        enc.set_color(color);
        enc.set_depth(depth);
        let mut writer = enc.write_header()?;
        writer.write_image_data(&data)?;
        writer.finish()?;
    }
    Ok(buf)
}

fn encode_webp(img: &DynamicImage) -> Result<Vec<u8>> {
    let (width, height) = img.dimensions();
    let rgb = img.to_rgb8();
    let mut buf = Vec::new();
    image::codecs::webp::WebPEncoder::new_lossless(&mut buf)
        .encode(rgb.as_raw(), width, height, image::ExtendedColorType::Rgb8)
        .map_err(|source| Error::Image {
            context: "WebP encoding".into(),
            source,
        })?;
    Ok(buf)
}

/// Packs gray data as 4-bit when it only uses the 16 levels produced by `quantize`.
fn gray_data(raw: &[u8], width: usize) -> (png::ColorType, png::BitDepth, Vec<u8>) {
    if !raw.iter().all(|v| v % 17 == 0) {
        return (
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            raw.to_vec(),
        );
    }
    let stride = width.div_ceil(2);
    let mut packed = Vec::with_capacity(stride * (raw.len() / width.max(1)));
    for row in raw.chunks(width) {
        for pair in row.chunks(2) {
            let hi = pair[0] / 17;
            let lo = pair.get(1).map_or(0, |v| v / 17);
            packed.push((hi << 4) | lo);
        }
    }
    (png::ColorType::Grayscale, png::BitDepth::Four, packed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, Luma};

    #[test]
    fn quantized_gray_is_stored_as_4bit_and_roundtrips() {
        let img = GrayImage::from_fn(33, 7, |x, y| Luma([(((x + y) % 16) * 17) as u8]));
        let enc = encode(
            &DynamicImage::ImageLuma8(img.clone()),
            &EncodeOptions::default(),
        )
        .unwrap();
        assert_eq!(enc.ext, "png");
        let decoder = png::Decoder::new(std::io::Cursor::new(&enc.bytes));
        let reader = decoder.read_info().unwrap();
        assert_eq!(reader.info().bit_depth, png::BitDepth::Four);
        let back = image::load_from_memory(&enc.bytes).unwrap().to_luma8();
        assert_eq!(back, img);
    }

    #[test]
    fn auto_uses_jpeg_for_color() {
        let img = DynamicImage::ImageRgb8(image::RgbImage::new(8, 8));
        let enc = encode(&img, &EncodeOptions::default()).unwrap();
        assert_eq!(enc.ext, "jpg");
    }

    #[test]
    fn webp_is_lossless() {
        let img = DynamicImage::ImageRgb8(image::RgbImage::from_fn(8, 8, |x, y| {
            image::Rgb([(x * 17) as u8, (y * 17) as u8, 42])
        }));
        let enc = encode(
            &img,
            &EncodeOptions {
                format: ImageFormat::Webp,
                quality: 85,
            },
        )
        .unwrap();
        assert_eq!(enc.ext, "webp");
        assert_eq!(image::load_from_memory(&enc.bytes).unwrap(), img);
    }
}
