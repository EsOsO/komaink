use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("I/O error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("archive error in {path}: {source}")]
    Zip {
        path: PathBuf,
        #[source]
        source: zip::result::ZipError,
    },
    #[error("image error ({context}): {source}")]
    Image {
        context: String,
        #[source]
        source: image::ImageError,
    },
    #[error("PNG encoding error: {0}")]
    Png(#[from] png::EncodingError),
    #[error("invalid ComicInfo.xml: {0}")]
    ComicInfo(String),
    #[error("unknown profile '{0}' (see `komaink profiles list`)")]
    UnknownProfile(String),
    #[error("profile error: {0}")]
    Profile(String),
    #[error("unknown pipeline step '{0}' (see `komaink steps list`)")]
    UnknownStep(String),
    #[error("step '{step}': {message}")]
    StepParam { step: String, message: String },
    #[error("pipeline error: {0}")]
    Pipeline(String),
    #[error("AI upscaling model '{model}': {message}")]
    Upscale { model: String, message: String },
    #[error("{0}")]
    Input(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) trait IoContext<T> {
    fn io_ctx(self, path: &Path) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn io_ctx(self, path: &Path) -> Result<T> {
        self.map_err(|source| Error::Io {
            path: path.to_path_buf(),
            source,
        })
    }
}

pub(crate) trait ZipContext<T> {
    fn zip_ctx(self, path: &Path) -> Result<T>;
}

impl<T> ZipContext<T> for zip::result::ZipResult<T> {
    fn zip_ctx(self, path: &Path) -> Result<T> {
        self.map_err(|source| Error::Zip {
            path: path.to_path_buf(),
            source,
        })
    }
}
