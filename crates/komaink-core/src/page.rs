use image::DynamicImage;
use serde::{Deserialize, Serialize};

use crate::profile::Profile;

/// Reading direction of a volume.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReadingDirection {
    Rtl,
    Ltr,
}

/// A single image flowing through the pipeline.
#[derive(Clone, Debug)]
pub struct Page {
    pub image: DynamicImage,
    /// True when the page is a full double-page spread kept as one image.
    pub double: bool,
}

impl Page {
    pub fn new(image: DynamicImage) -> Self {
        Self {
            image,
            double: false,
        }
    }
}

/// Information available to every step while processing a page.
#[derive(Clone, Copy, Debug)]
pub struct PageContext<'a> {
    pub profile: &'a Profile,
    pub direction: ReadingDirection,
    /// Zero-based index of the source page in the volume.
    pub index: usize,
    pub total: usize,
}
