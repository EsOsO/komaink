# Commands

```
komaink [GLOBAL OPTIONS] <COMMAND>
```

| Command | Description |
|---|---|
| [`convert`](#convert) | Convert volumes into optimized CBZ files |
| [`preview`](#preview) | Process one page and save it as an image |
| [`benchmark`](#benchmark) | Compare pipeline settings on one page |
| [`profiles list`, `profiles show <ID>`](#profiles) | Device profiles |
| [`steps list`, `steps show <NAME>`](#steps) | Pipeline steps and their parameters |
| [`config init`, `config path`](#config) | Configuration file |

## Global options

Accepted before or after the command.

| Option | Meaning |
|---|---|
| `--config <FILE>` | Additional [configuration file](configuration.md), read after the user one |
| `--no-user-config` | Ignore the user configuration file |
| `-v`, `--verbose` | More messages: `-v` info, `-vv` debug |
| `-q`, `--quiet` | Only errors (no progress bars, no summary) |
| `-h`, `--help` | Help for the command |
| `-V`, `--version` | Version |

The `KOMAINK_LOG` environment variable accepts a
[tracing filter](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html)
(e.g. `KOMAINK_LOG=komaink_core=trace`) and overrides `-v`/`-q`.

## convert

```
komaink convert [OPTIONS] --output <DIR> <INPUT>...
```

Converts every volume found in the inputs. An input is a `.cbz` file, a
folder of images (one volume) or a folder scanned recursively for volumes
(see [Input and output](input-output.md)).

Volumes are converted one after the other; the pages of a volume are
processed in parallel. If some volumes fail, the others are still converted
and the exit code is non-zero. Discovery and planning errors stop the run
before conversion starts.

On an interactive terminal, a page progress bar shows the current volume's
name, elapsed time and ETA. A total bar tracks completed volumes with its
own elapsed time and ETA. The volume estimate is based on processed pages;
the total estimate is based on completed volumes, so it becomes useful
after the first volume and may fluctuate with volume size. Reading inputs
and writing archives can add time beyond the page estimate. Bars refresh
while processing and are hidden with `--quiet` or redirected standard error.

### Processing options

Shared with `preview`.

| Option | Meaning |
|---|---|
| `-p, --profile <ID>` | Target device ([profiles](profiles.md)). Required unless `defaults.profile` is set |
| `-d, --direction <auto\|rtl\|ltr>` | Reading direction. `auto` (default): left-to-right if `ComicInfo.xml` has `Manga` = `No`, otherwise right-to-left |
| `-f, --format <auto\|png\|jpeg\|webp>` | Image format inside the CBZ. `auto` (default): PNG for gray pages, JPEG for color pages; WebP is lossless |
| `--quality <1-100>` | JPEG quality (default 85) |
| `--width <PX>`, `--height <PX>` | Override the profile screen resolution |
| `--pipeline <a,b,c>` | Replace the step order |
| `--step <name[:k=v,...]>` | Enable a step, or append it, and set parameters (repeatable) |
| `--set <name.key=value>` | Change one step parameter (repeatable) |
| `--no-step <name>` | Disable a step (repeatable) |

The last four are explained in [Pipeline](pipeline.md#changing-the-pipeline-from-the-command-line).

### Metadata options

Shared with `preview`. They override the `ComicInfo.xml` fields of every
converted volume (see [Metadata and KOReader](metadata-koreader.md)):

`--series`, `--title`, `--volume`, `--number`, `--writer`, `--penciller`,
`--publisher`, `--year`, `--language` (ISO code such as `ja`, `en`, `it`),
`--genre`, `--summary`.

They apply to all the volumes of the run, so use `--volume`/`--number`
only when converting a single volume.

### Output options

| Option | Meaning |
|---|---|
| `-o, --output <DIR>` | Output folder (required) |
| `--naming <TEMPLATE>` | Output path [template](metadata-koreader.md#naming-templates), e.g. `"{series}/{series}[ v{volume:02}]"` |
| `--koreader` / `--no-koreader` | Write (or not) the [KOReader sidecar](metadata-koreader.md#koreader). Default: off, or `defaults.koreader` |
| `--force` | Convert again even if the output is up to date |
| `-n, --dry-run` | Print the plan and the effective pipeline, write nothing |
| `-j, --jobs <N>` | Worker threads for page processing (default: all cores) |
| `--report <FILE>` | Write a [JSON report](input-output.md#json-report) |

### Examples

```sh
komaink convert "One Piece v01.cbz" -o out -p kobo-libra-colour
komaink convert ~/manga/OnePiece -o out -p kindle-paperwhite-5 --koreader
komaink convert vol.cbz -o out -p kobo-sage --step denoise --set sharpen.amount=1.0
komaink convert ~/manga -o out -p kobo-sage --report run.json -q
```

## preview

```
komaink preview [OPTIONS] --output <FILE> <INPUT>
```

Runs the pipeline on one page of a CBZ or image folder and saves the result,
to try settings before converting a whole library. Given a library folder,
it selects the first discovered volume. It accepts the same
processing and metadata options as `convert`.

| Option | Meaning |
|---|---|
| `--page <N>` | Page number, starting from 1 (default 1) |
| `-o, --output <FILE>` | Output image. The extension is replaced by the encoded format (`.png`, `.jpg`, or `.webp`) |

When a page produces multiple images, additional files use `FILE-2.ext`,
`FILE-3.ext`, and so on. Every written file is printed with its resolution
and size:

```
p3.png (1232x1920, 561.97 KiB)
```

## benchmark

```sh
komaink benchmark vol.cbz -p kobo-sage --page 5 \
  --vary levels.gamma=1.0,1.5,2.0 \
  --vary sharpen.amount=0.0,0.6 \
  --crop 100,200,400,400 --columns 3 -o comparison.png
```

The command tests every combination of the comma-separated values. Repeat
`--vary` for each step parameter. It accepts the processing and metadata
options of `preview`. Add a missing step with `--step`; use
`komaink steps show <name>` to see its parameters. Values use the same syntax
as `--set`; commas cannot be part of a value. The limit is 256 combinations.

The PNG shows the resized original page, followed by each processed page,
the parameter values, and the time in milliseconds. The
reference uses only the first `resize` step from the effective pipeline, with
its base settings before `--vary`. It runs even if that step is disabled. If
there is no `resize` step, the reference uses the default resize for the
selected profile. Other steps do not run on the reference.

Each time is one run: decoding the source page, running the complete pipeline,
and encoding all resulting images. It excludes
loading the volume, building the pipeline, and drawing the comparison. Times
can vary between runs and include any first-use costs.

`--crop X,Y,WIDTH,HEIGHT` is optional and uses pixels starting at the top
left. The resized original and all outputs must contain that rectangle.
Without `--crop`, the PNG shows full pages. If an output is larger than the
resized original, it is scaled to fit and its label says `scaled to fit`.
`--part` selects a 1-based output image when a page splits (default 1).
Changes to split,
autocrop, resize, or other geometry can move the content, so equal output
coordinates do not necessarily show the same source area. The comparison
image is limited to 100 million pixels and will not overwrite a file.

After opening the image, select a result number, a new profile ID, and a
new TOML file path. Enter `0` to skip saving. Run a later conversion with
`--config selected.toml`. The file includes the selected pipeline and the
effective image format, quality and direction as defaults. A global
`[pipeline]` in another loaded config still takes precedence; use
`--no-user-config` if necessary. Neither the PNG nor the config file
overwrites an existing file.

### Compare pipeline stages

```sh
komaink benchmark vol.cbz -p kobo-sage --page 5 \
  --vary levels.gamma=1.0,1.5,2.0 \
  --stages -o stages.html
```

`--stages` writes an HTML report and an image folder beside it. For
`stages.html`, the folder is named `stages_assets-<id>`. Keep the HTML and
the folder together when moving or sharing the report. The command does
not prompt in the terminal. `--html stages.html` can be used instead of
`-o stages.html`.
If both are supplied, `--html` selects the report path and `-o` is ignored;
no comparison sheet is written. Existing HTML files and folders are not
overwritten.

Open the report in a browser to compare a reference and an analysis image
side by side. Select the variant and stage for each image, link or unlink
the stages and scrolling, and adjust zoom. The initial reference is the
disabled baseline and the initial analysis is the first parameter
combination. The view selector shows the images, differences from variant
#1 at the same stage, or differences from the previous stage.

Enter a new profile ID and select **Download analysis profile** to download
the analysis variant as a TOML file. The complete pipeline is saved,
regardless of the stage displayed. Run a later conversion with
`--config <downloaded-file>`. The browser controls the download location
and filename conflicts. The report checks profile IDs against the profiles
loaded when it was generated. A global `[pipeline]` in another loaded
config still overrides the downloaded profile pipeline; use
`--no-user-config` if necessary.

The report includes the source, each step enabled in at least one
combination, and the encoded output. Variant #1 is a baseline with all steps named by
`--vary` disabled. For example, `--vary denoise.radius=1,2,3` gives four
variants: denoise disabled, then radius 1, 2, and 3. Other steps retain their
settings. If several steps are varied, the baseline disables all of them.
If a step name occurs more than once, `--vary` and the baseline affect its
first occurrence only.
In the other variants, varied steps are enabled even if the selected pipeline or
`--no-step` disabled them, unless `--vary` sets their `enabled` parameter.

A disabled step passes the image through. Labels show
the parameters, image dimensions, and step time; `*` marks a parameter that
differs from combination #1. Defaults shown as `<profile>` depend on the
selected profile. The time covers the step for all its input pages. It
excludes the time needed to save stage images. `--columns` has no effect in
this mode.

The selected `--part` follows its ancestors back through split steps.
Every requested combination must produce that part. If the disabled
baseline cannot produce it, or if the crop does not fit its output, its
images and baseline differences show as unavailable; the other variants
still work. Without `--crop`, each stage shows the full page at its original
pixel dimensions so you can zoom in. The report can use more disk space.
When specified, the crop uses final-output pixel coordinates after the last
enabled geometry step (`split`, `autocrop`,
`resize`, or `upscale-ai`). Earlier stages show the full page scaled to fit
the tile. The crop must fit every cropped stage. If combinations change
geometry, equal coordinates can show different content.

Differences are absolute 8-bit luma differences on the unscaled shown region;
red is amplified four times, and the report gives the mean difference and
percentage of pixels with a nonzero difference. If dimensions or crop
regions differ, no difference is shown. Difference metrics do not indicate
whether pixels correspond to the same source content. The HTML images are
reduced to at most 1200 pixels on each side when `--crop` is specified; without
it, images and heatmaps keep their full pixel dimensions. Metrics always use
the original region. The report does not include steps that are disabled in
every combination. The 256-combination limit excludes the baseline row.
Stage images use temporary disk space and are removed
when the command finishes. Set `TMPDIR` to select the temporary directory.

## profiles

```sh
komaink profiles list            # id, name, resolution, color, gray levels
komaink profiles show <ID>       # the profile and its pipeline as TOML
```

`profiles list` includes your custom profiles. `profiles show` prints a
`[profiles.<ID>]` table that can be pasted into the configuration file and
edited. See [Device profiles](profiles.md).

## steps

```sh
komaink steps list               # every step with a one-line summary
komaink steps show <NAME>        # parameters, defaults and descriptions
```

See [Pipeline](pipeline.md).

## config

```sh
komaink config init [--path FILE] [--force]
komaink config path
```

`config init` writes a commented example configuration to the user
configuration file (or to `--path`); it never overwrites an existing file
unless `--force` is given. `config path` prints the location of the user
configuration file. See [Configuration file](configuration.md).

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Success (volumes skipped because up to date count as success) |
| 1 | An error, or at least one volume failed |
| 2 | Invalid command line (unknown option, missing argument, bad value) |

Errors are printed on standard error; per-volume failures are labeled
`FAILED`.
