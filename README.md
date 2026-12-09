# KomaInk

**KomaInk** converts and optimizes manga volumes (CBZ files or folders of
images) for e-readers and tablets. Every page flows through a fully
configurable image pipeline (split spreads, crop margins, resize to the
native resolution, sharpen, gray levels, dithering…) tuned by a **device
profile**, and the result is written as a clean CBZ with updated
`ComicInfo.xml` and optional **KOReader** settings.

```
komaink convert "~/manga/Vagabond" -o ~/out -p kobo-libra-colour --koreader
```

## Features

- Input: a single `.cbz`, a folder of images, or a library folder scanned
  recursively (the folder structure is mirrored in the output).
- Built-in profiles for Kobo, Kindle, PocketBook, Boox, reMarkable and tablets;
  custom profiles in TOML with inheritance.
- Composable pipeline: reorder, enable, disable and tune steps from TOML or
  from the command line.
- Smart encoding: 4-bit grayscale PNG for e-ink pages, JPEG for color pages.
- `ComicInfo.xml` preserved and updated (page list, page count, reading
  direction) with command-line overrides.
- KOReader: right-to-left page turning, `<book>.sdr/metadata.cbz.lua` sidecar,
  naming template for a tidy library.
- Parallel processing, progress bars, dry-run, single-page preview, JSON report.
- Incremental: up-to-date volumes are skipped (`--force` to redo).

## Installation

With Nix (flakes):

```sh
nix run github:komaink/komaink -- --help      # run directly
nix profile install .                          # from a checkout
nix build && ./result/bin/komaink --help
```

With Cargo (Rust ≥ 1.80):

```sh
cargo install --path crates/komaink-cli
```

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
| `preview <INPUT> --page N -o <FILE>` | Process one page and save it |
| `profiles list` / `profiles show <ID>` | Device profiles (`show` prints TOML you can copy) |
| `steps list` / `steps show <NAME>` | Pipeline steps and their parameters |
| `config init` / `config path` | Create/locate the configuration file |

Main `convert` / `preview` options:

| Option | Meaning |
|---|---|
| `-p, --profile <ID>` | Target device |
| `-d, --direction auto\|rtl\|ltr` | Reading direction (auto = ComicInfo `Manga`, else right-to-left) |
| `-f, --format auto\|png\|jpeg`, `--quality N` | Image encoding |
| `--width`, `--height` | Override the profile resolution |
| `--pipeline a,b,c` | Replace the step order |
| `--step name[:k=v,...]` | Enable/add a step and set parameters |
| `--set name.key=value` | Change one parameter |
| `--no-step name` | Disable a step |
| `--series --title --volume --number --writer --penciller --publisher --year --language --genre --summary` | ComicInfo overrides |
| `--naming <TEMPLATE>` | Output name, e.g. `{series}/{series}[ v{volume:02}][ c{number:03}]` |
| `--koreader` / `--no-koreader` | Write KOReader sidecar |
| `--force`, `-n/--dry-run`, `-j/--jobs N`, `--report FILE` | Run control |

## Device profiles

A profile describes the screen: `width`, `height` (portrait pixels), `dpi`,
`color`, `gray_levels` (16 on e-ink, 256 on LCD/OLED) and the default `gamma`.
Built-in profiles:

| ID | Device | Resolution | Color |
|---|---|---|---|
| `kobo-clara-bw` | Kobo Clara BW | 1072×1448 | no |
| `kobo-clara-colour` | Kobo Clara Colour | 1072×1448 | yes |
| `kobo-libra-colour` | Kobo Libra Colour | 1264×1680 | yes |
| `kobo-sage` | Kobo Sage | 1440×1920 | no |
| `kobo-elipsa-2e` | Kobo Elipsa 2E | 1404×1872 | no |
| `kindle-paperwhite-5` | Kindle Paperwhite 5 | 1236×1648 | no |
| `kindle-scribe` | Kindle Scribe | 1860×2480 | no |
| `kindle-colorsoft` | Kindle Colorsoft | 1264×1680 | yes |
| `pocketbook-inkpad-color-3` | PocketBook InkPad Color 3 | 1404×1872 | yes |
| `boox-palma` | Boox Palma | 824×1648 | no |
| `boox-page` | Boox Page | 1264×1680 | no |
| `boox-note-air-3c` | Boox Note Air 3 C | 1404×1872 | yes |
| `boox-tab-ultra-c-pro` | Boox Tab Ultra C Pro | 1860×2480 | yes |
| `remarkable-2` | reMarkable 2 | 1404×1872 | no |
| `remarkable-paper-pro` | reMarkable Paper Pro | 1620×2160 | yes |
| `tablet` | Generic tablet (iPad/Android) | 1536×2048 | yes |

Custom profiles go in the configuration file (see below):

```toml
[profiles.my-kobo]
inherits = "kobo-libra-colour"
gamma = 2.0

[profiles.kobo-sage]   # same id as a built-in: tweak the built-in
gray_levels = 8
```

## Pipeline

The default pipeline is derived from the profile:

```
split > autocrop > [denoise, disabled] > grayscale > levels > resize > sharpen > quantize (e-ink only)
```

| Step | What it does | Main parameters |
|---|---|---|
| `split` | Handles double-page spreads | `mode` split/rotate/keep/both, `order`, `ratio`, `skip_first` |
| `autocrop` | Removes white/black margins | `background`, `threshold`, `tolerance`, `max`, `padding` |
| `denoise` | Median filter | `radius` |
| `grayscale` | Converts to gray (B/W devices, gray-looking pages) | `mode` auto/always/detect, `tolerance`, `max_color` |
| `levels` | Auto-levels, gamma, contrast | `auto`, `black_clip`, `white_clip`, `gamma`, `contrast` |
| `resize` | Fits the screen | `mode` fit/width/height/stretch, `filter`, `upscale`, `downscale`, `width`, `height` |
| `sharpen` | Unsharp mask | `sigma`, `amount`, `threshold` |
| `quantize` | Reduces gray levels | `levels`, `dither` none/floyd-steinberg/ordered, `color` |
| `dither` | `quantize` with Floyd–Steinberg by default | same as `quantize` |

Use `komaink steps show <name>` for the full documentation and defaults.
Every step also accepts `enabled = false`.

A pipeline in TOML (in the config file or a file passed with `--config`)
replaces the profile default; steps run in the order written:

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

Command-line overrides are applied on top, in this order: `--pipeline`,
`--step`, `--set`, `--no-step`.

## Configuration file

`komaink config init` writes a commented example to
`~/.config/komaink/config.toml` (`komaink config path` prints the location).
It can contain `[defaults]` (`profile`, `format`, `quality`, `direction`,
`koreader`, `naming`), `[profiles.*]` and a `[[pipeline.step]]` list.
Precedence: built-in profile < user config < `--config FILE` < command line.
Use `--no-user-config` to ignore the user file.

## Metadata and KOReader

- An existing `ComicInfo.xml` is preserved (including unknown fields); KomaInk
  regenerates `<Pages>` and sets `PageCount` and `Manga` (`YesAndRightToLeft`
  for right-to-left volumes). `--series`, `--volume`, … override fields.
- Missing `Series`, `Volume`, `Number` and `Year` are guessed from the file
  name (e.g. `Chainsaw Man v01 (2020) (Digital)`, `Tower Dungeon c011 (2024)`,
  `Dandadan 220`). Values in `ComicInfo.xml` and CLI overrides take precedence.
- `--koreader` writes `<book>.sdr/metadata.cbz.lua` next to the CBZ with the
  title/series/authors, `inverse_reading_order` for right-to-left volumes and
  full-page zoom. Copy the `.sdr` folder along with the book.

### Naming templates

`--naming` sets the output path (without `.cbz`). Placeholders: `{stem}`
(input name), `{series}`, `{title}`, `{volume}`, `{number}`, `{writer}`,
`{publisher}`, `{year}`; `{volume:02}` zero-pads numbers. Text inside `[...]`
is dropped when one of its placeholders is empty, so one template works for
both volumes and chapters:

```
--naming "{series}/{series}[ v{volume:02}][ c{number:03}]"
#  Chainsaw Man v01 (2020) (Digital) (1r0n).cbz -> Chainsaw Man/Chainsaw Man v01.cbz
#  Chainsaw Man 176 (2024) (Digital) (1r0n).cbz -> Chainsaw Man/Chainsaw Man c176.cbz
```

A template containing `/` builds its own folder tree under the output folder
instead of mirroring the input folders. If two volumes would be written to the
same file, KomaInk stops before converting anything and lists them.

## Caching

Each output CBZ carries a fingerprint (input size/mtime + effective options +
KomaInk version) in its archive comment. Re-running the same command skips
up-to-date volumes; changing any option or the input re-converts them;
`--force` always re-converts.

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
  I/O, encoding, ComicInfo/KOReader, job orchestration (no terminal I/O, ready
  for a future TUI/GUI).
- `crates/komaink-cli` — the `komaink` binary.

See [docs/architecture.md](docs/architecture.md) for how to add a step.

## License

MIT
