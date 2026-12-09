# KomaInk

**KomaInk** converts and optimizes manga volumes (CBZ files or folders of
images) for e-readers and tablets. Every page flows through a configurable
image pipeline (split spreads, crop margins, resize to the screen
resolution, sharpen, reduce gray levels, dithering…) tuned by a **device
profile**. The result is a clean CBZ with an updated `ComicInfo.xml` and,
optionally, **KOReader** settings.

```
komaink convert ~/manga/Vagabond -o ~/out -p kobo-libra-colour --koreader
```

For installation, examples and complete usage instructions, see the
[user guide](docs/README.md).

## Features

- Input: a single `.cbz`, a folder of images, or a library folder scanned
  recursively. By default the input folder structure is mirrored in the
  output; a naming template can build its own tree instead.
- 34 built-in device profiles (Kobo, Kindle, PocketBook, Boox, reMarkable,
  generic tablet); custom profiles in TOML with inheritance.
- Composable pipeline: reorder, enable, disable and tune steps from TOML or
  from the command line.
- Smart encoding: grayscale pages as PNG (4-bit when reduced to 16 gray
  levels), color pages as JPEG.
- `ComicInfo.xml` metadata fields carried forward and updated (page list, page count, reading
  direction), missing series/volume/number/year guessed from the file name,
  command-line overrides.
- KOReader: `<book>.sdr/metadata.cbz.lua` sidecar (right-to-left page turns,
  full-page zoom, book info) and a naming template for a tidy library.
- Parallel page processing, per-volume and overall progress bars with ETA,
  dry-run, single-page preview,
  JSON report.
- Incremental: up-to-date volumes are skipped (`--force` to redo).

## Installation

From a checkout of this repository, with Nix (flakes enabled):

```sh
nix run . -- --help                   # run without installing
nix build && ./result/bin/komaink --help
nix profile install .                 # install into your profile
```

With Cargo (Rust ≥ 1.80):

```sh
cargo install --path crates/komaink-cli
```

KomaInk is pure Rust and needs no system libraries.

## Quick start

```sh
# Which devices are supported?
komaink profiles list

# Convert one volume
komaink convert "Berserk v01.cbz" -o out -p kindle-paperwhite-5

# Convert a whole library, grouping output by series and adding KOReader settings
komaink convert ~/manga -o /media/KOBOeReader/manga -p kobo-sage \
  --koreader --naming "{series}/{series}[ v{volume:02}][ c{number:03}]"

# Try settings on a single page before converting everything
komaink preview "Berserk v01.cbz" --page 12 -o /tmp/p12.png -p kobo-sage \
  --set levels.gamma=1.4 --step "sharpen:amount=1.0"

# See exactly what would happen
komaink convert ~/manga -o out -p kobo-sage --dry-run
```

## Commands

| Command | Description |
|---|---|
| `convert <INPUT>... -o <DIR>` | Convert volumes |
| `preview <INPUT> [--page N] -o <FILE>` | Process one page and save it as an image |
| `profiles list` / `profiles show <ID>` | Device profiles (`show` prints TOML you can paste into the config file) |
| `steps list` / `steps show <NAME>` | Pipeline steps, their parameters and defaults |
| `config init [--path FILE] [--force]` | Write a commented example configuration (never overwrites without `--force`) |
| `config path` | Print the location of the user configuration file |

Global options (before or after the command): `--config FILE`,
`--no-user-config`, `-v` (info) / `-vv` (debug), `-q` (errors only). The
`KOMAINK_LOG` environment variable accepts a
[tracing filter](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html)
(e.g. `KOMAINK_LOG=komaink_core=trace`) and overrides `-v`/`-q`.

Options shared by `convert` and `preview`:

| Option | Meaning |
|---|---|
| `-p, --profile <ID>` | Target device (required unless `defaults.profile` is set) |
| `-d, --direction auto\|rtl\|ltr` | Reading direction. `auto`: left-to-right if `ComicInfo.xml` has `Manga` = `No`, otherwise right-to-left |
| `-f, --format auto\|png\|jpeg\|webp` | Image format inside the CBZ (WebP output is lossless; see [Encoding](#encoding)) |
| `--quality N` | JPEG quality 1–100 (default 85) |
| `--width`, `--height` | Override the profile resolution |
| `--pipeline a,b,c` | Replace the step order (steps already configured keep their parameters) |
| `--step name[:k=v,...]` | Enable a step, or append it if absent, and set parameters (repeatable) |
| `--set name.key=value` | Change one parameter of a step in the pipeline; `name.enabled=false` disables it (repeatable) |
| `--no-step name` | Disable a step (repeatable) |
| `--series --title --volume --number --writer --penciller --publisher --year --language --genre --summary` | `ComicInfo.xml` overrides (`--language` is the ISO code, e.g. `ja`) |

`convert` only:

| Option | Meaning |
|---|---|
| `-o, --output <DIR>` | Output folder |
| `--naming <TEMPLATE>` | Output path template, e.g. `{series}/{series}[ v{volume:02}][ c{number:03}]` |
| `--koreader` / `--no-koreader` | Write (or not) the KOReader sidecar; default off |
| `--force` | Re-convert volumes even if up to date |
| `-n, --dry-run` | Show the plan and the effective pipeline, write nothing |
| `-j, --jobs N` | Worker threads for page processing (default: all cores) |
| `--report FILE` | Write a JSON report |

`preview` only: `--page N` (1-based, default 1) and `-o FILE`. The extension
of `FILE` is replaced by the one of the encoded format (`.png`, `.jpg`, or
`.webp`).
When the page yields multiple images, additional files use `FILE-2.ext`,
`FILE-3.ext`, and so on. Each written file is printed with its size and
resolution.

## Device profiles

A profile describes the target screen:

| Field | Used by |
|---|---|
| `width`, `height` | `resize` (portrait pixels; landscape spreads are handled by `split`) |
| `color` | `grayscale` in `auto` mode (black-and-white devices get gray pages) |
| `gray_levels` | `quantize` (2–256); the default pipeline adds `quantize` only when < 256 |
| `pipeline` | Optional pipeline that replaces the derived default |

Profiles combine screen properties with optional processing settings. DPI
is not used by the current pixel-based pipeline and is not a profile field;
actual display scaling depends on the reader and its settings. Gamma is
a pipeline setting (`levels.gamma`, see [Pipeline](#pipeline)), not a
device profile field.

Built-in profiles (`komaink profiles list`):

| ID | Device | Resolution | Color | Levels |
|---|---|---|---|---|
| `kobo-clara-bw` | Kobo Clara BW | 1072×1448 | no | 16 |
| `kobo-clara-colour` | Kobo Clara Colour | 1072×1448 | yes | 16 |
| `kobo-libra-colour` | Kobo Libra Colour | 1264×1680 | yes | 16 |
| `kobo-sage` | Kobo Sage | 1440×1920 | no | 16 |
| `kobo-elipsa-2e` | Kobo Elipsa 2E | 1404×1872 | no | 16 |
| `kindle-paperwhite-5` | Kindle Paperwhite 5 (11th gen) | 1236×1648 | no | 16 |
| `kindle-paperwhite-6` | Kindle Paperwhite 6 (12th gen) | 1272×1696 | no | 16 |
| `kindle-scribe` | Kindle Scribe (1st/2nd gen) | 1860×2480 | no | 16 |
| `kindle-scribe-3` | Kindle Scribe (3rd gen) | 1986×2648 | no | 16 |
| `kindle-scribe-colorsoft` | Kindle Scribe Colorsoft | 1986×2648 | yes | 16 |
| `kindle-colorsoft` | Kindle Colorsoft | 1272×1696 | yes | 16 |
| `pocketbook-verse` | PocketBook Verse | 758×1024 | no | 16 |
| `pocketbook-verse-pro` | PocketBook Verse Pro | 1072×1448 | no | 16 |
| `pocketbook-verse-pro-color` | PocketBook Verse Pro Color | 1072×1448 | yes | 16 |
| `pocketbook-verta` | PocketBook Verta | 1072×1448 | no | 16 |
| `pocketbook-verta-color` | PocketBook Verta Color | 1072×1448 | yes | 16 |
| `pocketbook-q` | PocketBook Q | 788×1576 | no | 16 |
| `pocketbook-era` | PocketBook Era | 1264×1680 | no | 16 |
| `pocketbook-era-lite` | PocketBook Era Lite | 1264×1680 | no | 16 |
| `pocketbook-era-color` | PocketBook Era Color | 1264×1680 | yes | 16 |
| `pocketbook-inkpad-4` | PocketBook InkPad 4 | 1404×1872 | no | 16 |
| `pocketbook-inkpad-color-2` | PocketBook InkPad Color 2 | 1404×1872 | yes | 16 |
| `pocketbook-inkpad-color-3` | PocketBook InkPad Color 3 | 1404×1872 | yes | 16 |
| `pocketbook-inkpad-x-pro` | PocketBook InkPad X Pro | 1404×1872 | no | 16 |
| `pocketbook-inkpad-eo` | PocketBook InkPad Eo | 1860×2480 | yes | 16 |
| `pocketbook-color-note` | PocketBook Color Note | 1404×1872 | yes | 16 |
| `boox-palma` | Boox Palma | 824×1648 | no | 16 |
| `boox-page` | Boox Page | 1264×1680 | no | 16 |
| `boox-note-air-3c` | Boox Note Air 3 C | 1404×1872 | yes | 16 |
| `boox-tab-ultra-c-pro` | Boox Tab Ultra C Pro | 1860×2480 | yes | 16 |
| `remarkable-2` | reMarkable 2 | 1404×1872 | no | 16 |
| `remarkable-paper-pro` | reMarkable Paper Pro | 1620×2160 | yes | 16 |
| `remarkable-paper-pro-move` | reMarkable Paper Pro Move | 954×1696 | yes | 16 |
| `tablet` | Generic tablet (iPad / Android) | 1536×2048 | yes | 256 |

The table lists the portrait pixel dimensions configured for each device;
if your device differs, use `--width`/`--height` or a custom profile.
Some color e-ink screens have a lower effective color resolution than their
grayscale resolution.

Custom profiles go in the configuration file (see below):

```toml
[profiles.my-kobo]             # inherit and change what you need
inherits = "kobo-libra-colour"
color = false                  # always grayscale

[profiles.kobo-sage]           # same id as a built-in: tweak the built-in
gray_levels = 8

[profiles.my-device]           # from scratch: width and height are required,
width = 1200                   # the rest defaults to name = id, color = false,
height = 1600                  # gray_levels = 16

[[profiles.my-device.pipeline.step]]   # optional profile pipeline
name = "resize"

[[profiles.my-device.pipeline.step]]
name = "dither"
```

An inherited profile without `name` is named after its id. Profiles may
inherit from other custom profiles (cycles are rejected).
`komaink profiles show <ID>` prints a complete `[profiles.<ID>]` table,
including its pipeline, ready to be copied and edited.

## Pipeline

Unless configuration or the profile defines a pipeline, it is derived from
the profile:

```
split > autocrop > denoise (disabled) > grayscale > levels > resize > sharpen > quantize
```

On e-ink profiles (`gray_levels` < 256) `levels` gets `gamma = 1.8`,
which darkens midtones that e-ink renders too light (an empirical value,
not a panel spec), and `quantize` is added. Other profiles get neutral
`levels` and no `quantize`. Change it with `--set levels.gamma=2.0` or in
your own pipeline (where `levels` is neutral unless you set `gamma`).

| Step | What it does | Parameters (default) |
|---|---|---|
| `split` | Handles landscape double-page spreads | `mode` split/rotate/keep/both (`split`), `order` auto/rtl/ltr (`auto` = reading direction), `ratio` (1.0: width/height above which a page is a spread), `skip_first` (false) |
| `autocrop` | Removes uniform white/black margins | `background` auto/white/black (`auto`), `threshold` (24), `tolerance` (0.005), `max` (0.2: max fraction removed per side), `padding` (0 px) |
| `denoise` | Median filter, for JPEG artifacts and scan noise | `radius` 1–3 (1) |
| `grayscale` | Converts to gray | `mode` auto/always/detect (`auto`: always on B/W profiles, only for gray-looking pages on color profiles), `tolerance` (16), `max_color` (0.005) |
| `levels` | Auto-levels, gamma, contrast | `auto` (true), `black_clip` (0.5 %), `white_clip` (0.5 %), `gamma` (1.0), `contrast` (0.0) |
| `resize` | Fits the screen keeping the aspect ratio | `mode` fit/width/height/stretch (`fit`), `filter` lanczos3/catmull-rom/gaussian/triangle/nearest (`lanczos3`), `upscale` (true), `downscale` (true), `width`/`height` (profile) |
| `sharpen` | Unsharp mask | `sigma` (1.0), `amount` (0.6), `threshold` (2) |
| `quantize` | Reduces gray levels | `levels` (profile), `dither` none/floyd-steinberg/ordered (`none`), `color` (false: color pages are left alone) |
| `dither` | `quantize` with `dither = "floyd-steinberg"` by default | same as `quantize` |

`komaink steps show <name>` prints the exact description of every
parameter. Every step also accepts `enabled = false`. Unknown steps or
parameters and invalid values are reported as errors before anything is
converted.

A `[[pipeline.step]]` list in the configuration file (or in a file passed
with `--config`) replaces the profile pipeline for every profile; steps run
in the order written and parameters not listed keep their defaults:

```toml
[[pipeline.step]]
name = "split"
mode = "rotate"

[[pipeline.step]]
name = "autocrop"
padding = 4

[[pipeline.step]]
name = "resize"
filter = "catmull-rom"

[[pipeline.step]]
name = "dither"
levels = 16
```

The effective pipeline is chosen as follows (first match wins), then the
command-line overrides are applied in this order: `--pipeline`, `--step`,
`--set`, `--no-step`.

1. the `[pipeline]` of the last configuration file that has one
   (`--config FILE`, then the user configuration);
2. the `pipeline` of the selected profile;
3. the pipeline derived from the profile.

`komaink convert ... --dry-run` prints the effective pipeline as TOML.

Tips:

- Low-resolution sources (e.g. 784 px web chapters) are upscaled to the
  screen by default, which makes files bigger; use
  `--set resize.upscale=false` to keep them small and let the reader scale.
- `--set split.mode=rotate` keeps spreads whole and rotates them;
  `both` emits the whole spread rotated followed by its two halves.

## Encoding

- `auto` (default): pages that are grayscale after the pipeline are written
  as PNG, color pages as JPEG (`--quality`, default 85).
- `webp`: lossless WebP for every page.
- Gray PNGs are stored with 4-bit depth when every pixel is one of the 16
  levels 0, 17, …, 255 (that is, after `quantize`/`dither` with 16, 4 or 2
  levels); otherwise 8-bit.
- `png`, `jpeg` or `webp` force one format for every page.

## Input and output

- A `.cbz` file, or a folder that directly contains images, is one volume.
  Any other folder is scanned recursively (in natural order) for `.cbz`
  files and image folders; hidden entries, `*.sdr` folders and `__MACOSX`
  are skipped. Only CBZ (ZIP) archives are supported, not CBR/RAR/PDF.
- Pages are the images in the volume (`jpg`, `jpeg`, `png`, `webp`, `gif`,
  `bmp`) in natural order (`2.png` before `10.png`); the format is detected
  from the content, so mislabeled files work. Pages that cannot be decoded
  are skipped and reported.
- Each output CBZ contains `ComicInfo.xml` as the first entry followed by
  the pages renamed `000.png`, `001.jpg`, … It is written to a temporary
  file and renamed, so an interrupted run never leaves a truncated CBZ.
- Default output path: `<DIR>/<input subfolders>/<input name>.cbz`.
- If two volumes would be written to the same file, KomaInk stops before
  converting anything and lists them.
- The exit code is non-zero if any volume failed; the other volumes are
  still converted.

The dry-run lists, for every volume, `convert` or `skip` (up to date), the
page count and the output path. The JSON report (`--report`) contains the
`profile`, the `pipeline` summary and, per volume, `input`, `output`,
`status`, `error`, `pages_in`, `pages_out`, `bytes_in`, `bytes_out`,
`millis`, `direction` and `skipped_pages`.

## Metadata and KOReader

- Existing `ComicInfo.xml` metadata fields are carried forward (including
  unknown fields, but not top-level field attributes);
  KomaInk regenerates `<Pages>` and sets `PageCount` and `Manga`
  (`YesAndRightToLeft` for right-to-left volumes, `No` for left-to-right
  volumes that had no value). `--series`, `--volume`, … override fields.
- Missing `Series`, `Volume`, `Number` and `Year` are guessed from the file
  name, e.g. `Chainsaw Man v01 (2020) (Digital)` → series *Chainsaw Man*,
  volume 1, year 2020; `Tower Dungeon c011 (2024)` → chapter 11;
  `Dandadan 220` → chapter 220. Bracketed groups are ignored. Values in
  `ComicInfo.xml` and command-line overrides take precedence.
- `--koreader` writes `<book>.sdr/metadata.cbz.lua` next to the CBZ. It
  contains `doc_props` (title, authors from Writer/Penciller, series,
  series index from Volume or Number, language, description from Summary),
  `doc_pages`, `inverse_reading_order` (true for right-to-left volumes,
  so the page-turn taps/swipes are mirrored) and `zoom_mode = "page"`.
  These are KOReader's own setting keys; KOReader may refresh the book
  info from the file when it opens it. Copy the `.sdr` folder along with
  the book. The title is `Series vN` for volumes and `Series #N` for
  chapters, unless `ComicInfo.xml` has a `Title`.

### Naming templates

`--naming` (or `defaults.naming`) sets the output path relative to the
output folder, without `.cbz`. Placeholders: `{stem}` (input name),
`{series}`, `{title}`, `{volume}`, `{number}`, `{writer}`, `{publisher}`,
`{year}`; `{volume:02}` zero-pads numbers (also decimals: `43.5` →
`043.5` with `:03`). Text inside `[...]` is dropped when one of its
placeholders is empty, so one template works for both volumes and
chapters:

```
--naming "{series}/{series}[ v{volume:02}][ c{number:03}]"
#  Chainsaw Man v01 (2020) (Digital) (1r0n).cbz -> Chainsaw Man/Chainsaw Man v01.cbz
#  Chainsaw Man 176 (2024) (Digital) (1r0n).cbz -> Chainsaw Man/Chainsaw Man c176.cbz
```

A template containing `/` builds its own folder tree directly under the
output folder instead of mirroring the input folders. Characters not
allowed in file names are replaced. If a template produces the same name
for different volumes (e.g. `{series}` alone), add `{number}` or `{stem}`.

## Configuration file

`komaink config init` writes a commented example to
`~/.config/komaink/config.toml` (`komaink config path` prints the
location; `--path FILE` writes elsewhere). Sections:

- `[defaults]`: `profile`, `format`, `quality`, `direction`, `koreader`,
  `naming` (the last two apply to `convert`);
- `[profiles.<id>]`: custom profiles (see above);
- `[[pipeline.step]]`: a pipeline for every profile.

The user file is read first, then the file given with `--config`
(`--no-user-config` skips the user file). `[defaults]` values are merged key
by key (the later file wins), profiles from both files are added, and a
`[pipeline]` replaces the earlier one entirely. Command-line options always
win. See [`examples/kobo-dither.toml`](examples/kobo-dither.toml).

## Caching

Each output CBZ stores a fingerprint in its ZIP comment: KomaInk version,
input size and modification time (of every image for image folders) and
all effective options that affect the content (profile, pipeline, encoding,
direction, metadata overrides, KOReader). Re-running the same command skips
up-to-date volumes; changing any of these or the input re-converts them, as
does a missing KOReader sidecar when `--koreader` is on. `--force` always
re-converts.

## Development

Development happens inside the Nix dev shell (Rust toolchain, clippy,
rustfmt, rust-analyzer):

```sh
nix develop          # or `direnv allow` with the provided .envrc
cargo test
cargo clippy --all-targets -- -D warnings
cargo run -p komaink-cli -- convert ...
```

Layout:

- `crates/komaink-core` — library: profiles, pipeline engine and steps, CBZ
  I/O, encoding, ComicInfo/KOReader, job orchestration (no terminal I/O,
  ready for a future TUI/GUI).
- `crates/komaink-cli` — the `komaink` binary.

See [docs/architecture.md](docs/architecture.md) for the internals and how
to add a step.

## License

MIT