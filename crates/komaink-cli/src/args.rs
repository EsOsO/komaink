use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use komaink_core::encode::ImageFormat;
use komaink_core::metadata::DirectionChoice;

#[derive(Parser, Debug)]
#[command(
    name = "komaink",
    version,
    about = "Convert and optimize manga CBZ volumes for e-readers and tablets",
    after_help = "Examples:\n  komaink convert \"One Piece v01.cbz\" -o out -p kobo-libra-colour\n  komaink convert ~/manga/OnePiece -o out -p kindle-paperwhite-5 --koreader\n  komaink convert vol.cbz -o out -p kobo-sage --step denoise --set sharpen.amount=1.0\n  komaink preview vol.cbz --page 5 -o page5.png -p kobo-sage"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,

    /// Additional configuration file (profiles, defaults, pipeline)
    #[arg(long, global = true, value_name = "FILE")]
    pub config: Option<PathBuf>,

    /// Ignore the user configuration file (~/.config/komaink/config.toml)
    #[arg(long, global = true)]
    pub no_user_config: bool,

    /// More output (-v info, -vv debug)
    #[arg(short, long, global = true, action = clap::ArgAction::Count)]
    pub verbose: u8,

    /// Only print errors
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Convert CBZ files and image folders into optimized CBZ files
    Convert(ConvertArgs),
    /// Run the pipeline on a single page and save the result as an image
    Preview(PreviewArgs),
    /// Compare a grid of pipeline parameter values on one page
    Benchmark(BenchmarkArgs),
    /// List or inspect device profiles
    Profiles {
        #[command(subcommand)]
        cmd: ProfilesCmd,
    },
    /// List or inspect pipeline steps and their parameters
    Steps {
        #[command(subcommand)]
        cmd: StepsCmd,
    },
    /// Manage the configuration file
    Config {
        #[command(subcommand)]
        cmd: ConfigCmd,
    },
}

#[derive(Subcommand, Debug)]
pub enum ProfilesCmd {
    /// List available profiles
    List,
    /// Show a profile and its pipeline as TOML (ready to paste into the config file)
    Show { id: String },
}

#[derive(Subcommand, Debug)]
pub enum StepsCmd {
    /// List available steps
    List,
    /// Show the parameters of a step
    Show { name: String },
}

#[derive(Subcommand, Debug)]
pub enum ConfigCmd {
    /// Write a commented example configuration file
    Init {
        /// Destination (default: ~/.config/komaink/config.toml)
        #[arg(long)]
        path: Option<PathBuf>,
        /// Overwrite an existing file
        #[arg(long)]
        force: bool,
    },
    /// Print the path of the user configuration file
    Path,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum FormatArg {
    Auto,
    Png,
    Jpeg,
    Webp,
}

impl From<FormatArg> for ImageFormat {
    fn from(f: FormatArg) -> Self {
        match f {
            FormatArg::Auto => ImageFormat::Auto,
            FormatArg::Png => ImageFormat::Png,
            FormatArg::Jpeg => ImageFormat::Jpeg,
            FormatArg::Webp => ImageFormat::Webp,
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum DirectionArg {
    Auto,
    Rtl,
    Ltr,
}

impl From<DirectionArg> for DirectionChoice {
    fn from(d: DirectionArg) -> Self {
        match d {
            DirectionArg::Auto => DirectionChoice::Auto,
            DirectionArg::Rtl => DirectionChoice::Rtl,
            DirectionArg::Ltr => DirectionChoice::Ltr,
        }
    }
}

/// Options shared by `convert` and `preview`.
#[derive(Args, Debug, Clone)]
pub struct ProcessArgs {
    /// Target device profile (see `komaink profiles list`)
    #[arg(short, long, value_name = "ID")]
    pub profile: Option<String>,

    /// Reading direction (auto: left-to-right if ComicInfo has Manga=No, otherwise right-to-left)
    #[arg(short, long, value_enum)]
    pub direction: Option<DirectionArg>,

    /// Output image format: auto, png, jpeg, or lossless webp; auto uses PNG for gray and JPEG for color
    #[arg(short, long, value_enum)]
    pub format: Option<FormatArg>,

    /// JPEG quality for auto color pages or jpeg output (1-100)
    #[arg(long, value_parser = clap::value_parser!(u8).range(1..=100))]
    pub quality: Option<u8>,

    /// Override the profile screen width in pixels
    #[arg(long)]
    pub width: Option<u32>,

    /// Override the profile screen height in pixels
    #[arg(long)]
    pub height: Option<u32>,

    /// Replace the pipeline order, e.g. "split,autocrop,resize,sharpen"
    #[arg(long, value_name = "STEPS")]
    pub pipeline: Option<String>,

    /// Enable/add a step with optional parameters, e.g. "sharpen:sigma=1.2,amount=0.8" (repeatable)
    #[arg(long = "step", value_name = "STEP[:K=V,..]")]
    pub steps: Vec<String>,

    /// Set a step parameter, e.g. "resize.filter=catmull-rom" (repeatable)
    #[arg(long = "set", value_name = "STEP.KEY=VALUE")]
    pub sets: Vec<String>,

    /// Disable a step (repeatable)
    #[arg(long = "no-step", value_name = "STEP")]
    pub no_steps: Vec<String>,

    #[command(flatten)]
    pub meta: MetadataArgs,
}

#[derive(Args, Debug, Clone, Default)]
#[command(next_help_heading = "Metadata (ComicInfo.xml overrides)")]
pub struct MetadataArgs {
    #[arg(long)]
    pub series: Option<String>,
    #[arg(long)]
    pub title: Option<String>,
    #[arg(long)]
    pub volume: Option<String>,
    #[arg(long)]
    pub number: Option<String>,
    #[arg(long)]
    pub writer: Option<String>,
    #[arg(long)]
    pub penciller: Option<String>,
    #[arg(long)]
    pub publisher: Option<String>,
    #[arg(long)]
    pub year: Option<String>,
    /// Language ISO code (e.g. ja, en, it)
    #[arg(long)]
    pub language: Option<String>,
    #[arg(long)]
    pub genre: Option<String>,
    #[arg(long)]
    pub summary: Option<String>,
}

#[derive(Args, Debug)]
pub struct ConvertArgs {
    /// CBZ files, image folders, or libraries (images: BMP, GIF, JPEG, PNG, WebP)
    #[arg(required = true, value_name = "INPUT")]
    pub inputs: Vec<PathBuf>,

    /// Output folder for CBZ files (input folders are mirrored unless --naming contains "/")
    #[arg(short, long, value_name = "DIR")]
    pub output: PathBuf,

    #[command(flatten)]
    pub process: ProcessArgs,

    /// Output name template, e.g. "{series}/{series}[ v{volume:02}][ c{number:03}]"
    #[arg(long, value_name = "TEMPLATE")]
    pub naming: Option<String>,

    /// Write KOReader sidecar settings (<book>.sdr/metadata.cbz.lua)
    #[arg(long, overrides_with = "no_koreader")]
    pub koreader: bool,

    /// Do not write KOReader sidecar settings
    #[arg(long, overrides_with = "koreader")]
    pub no_koreader: bool,

    /// Re-convert volumes even if the output is up to date
    #[arg(long)]
    pub force: bool,

    /// Show what would be done without converting anything
    #[arg(short = 'n', long)]
    pub dry_run: bool,

    /// Number of worker threads (default: all cores)
    #[arg(short, long)]
    pub jobs: Option<usize>,

    /// Write a JSON report of the run
    #[arg(long, value_name = "FILE")]
    pub report: Option<PathBuf>,
}

#[derive(Args, Debug)]
pub struct PreviewArgs {
    /// CBZ file or image folder (images: BMP, GIF, JPEG, PNG, WebP)
    pub input: PathBuf,

    /// Page number (1-based)
    #[arg(long, default_value_t = 1)]
    pub page: usize,

    /// Output image path (extension is adjusted to PNG, JPG, or WebP)
    #[arg(short, long)]
    pub output: PathBuf,

    #[command(flatten)]
    pub process: ProcessArgs,
}

#[derive(Args, Debug)]
pub struct BenchmarkArgs {
    /// CBZ file or image folder
    pub input: PathBuf,
    /// Page number (1-based)
    #[arg(long, default_value_t = 1)]
    pub page: usize,
    /// Output image number for pages split into several images (1-based)
    #[arg(long, default_value_t = 1)]
    pub part: usize,
    /// Crop in processed image pixels: X,Y,WIDTH,HEIGHT (default: full page)
    #[arg(long, value_name = "X,Y,WIDTH,HEIGHT")]
    pub crop: Option<String>,
    /// Values for a parameter, e.g. levels.gamma=1.0,1.5,2.0 (repeatable)
    #[arg(long = "vary", required = true, value_name = "STEP.KEY=VALUE,...")]
    pub vary: Vec<String>,
    /// Maximum number of comparison columns
    #[arg(long, default_value_t = 3)]
    pub columns: u32,
    /// Create an interactive HTML report and image folder (ignores --columns)
    #[arg(long)]
    pub stages: bool,
    /// HTML report path for --stages (alternative to --output)
    #[arg(long, requires = "stages", value_name = "FILE")]
    pub html: Option<PathBuf>,
    /// Output PNG file, or HTML with --stages; existing files are not overwritten
    #[arg(short, long, value_name = "FILE", required_unless_present = "html")]
    pub output: Option<PathBuf>,
    #[command(flatten)]
    pub process: ProcessArgs,
}
