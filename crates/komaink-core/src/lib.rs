//! KomaInk core library.
//!
//! Everything needed to turn a manga volume (CBZ or image folder) into a CBZ
//! optimized for a target device lives here, without any terminal I/O, so the
//! same engine can back the CLI as well as a future TUI/GUI.

pub mod archive;
pub mod discover;
pub mod encode;
pub mod error;
pub mod job;
pub mod metadata;
pub mod page;
pub mod pipeline;
pub mod profile;
pub mod steps;

pub use error::{Error, Result};

/// Version of the library, embedded in cache fingerprints.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
