# Image pipeline

Each input page passes through the enabled steps in order. A step can
produce more than one page: for example, `split` can turn a spread into
two pages. See the [command reference](commands.md) for all options.

## Which pipeline is used

The first available pipeline is selected:

1. The global `[pipeline]` from configuration (`--config` takes precedence
   over the user file).
2. The selected profile's pipeline.
3. A pipeline derived from the profile.

The derived pipeline is `split`, `autocrop`, `denoise` (disabled),
`grayscale`, `levels`, `resize`, `sharpen`, and, for profiles with fewer
than 256 gray levels, `quantize`. In that case `levels.gamma` is set to
`1.8`; otherwise it is `1.0`. Gamma is a processing adjustment, not a
panel specification. A manually specified `levels` step defaults to
`1.0` unless explicitly set.

Inspect the effective pipeline before converting:

```sh
komaink convert volume.cbz -o out -p kobo-sage --dry-run
komaink steps list
komaink steps show levels
```

## Changing the pipeline from the command line

Overrides are applied in this order, regardless of their position on the
command line:

1. `--pipeline split,resize,sharpen` replaces the order and enables the
   listed steps. Existing steps keep their configured parameters; new
   ones use their defaults.
2. Each `--step name[:key=value,...]` enables or updates a step; if absent,
   it is appended.
3. Each `--set name.key=value` changes a parameter of an existing step.
   `--set name.enabled=false` disables it.
4. Each `--no-step name` disables all steps with that name.

Both `--set` and `--no-step` require the step to be in the pipeline.
Unknown steps, parameters and invalid values are errors, including in
disabled steps.

```sh
komaink preview volume.cbz -o preview.png -p kobo-sage --page 2 \
  --step denoise --set levels.gamma=1.4 --no-step autocrop
komaink convert volume.cbz -o out -p kobo-sage \
  --set quantize.dither=floyd-steinberg
```

To insert a new step at a particular position, specify the complete order
with `--pipeline`. Do not add `dither` after `quantize` unless you
deliberately want both operations.

## Steps and parameters

`enabled` defaults to `true` for every individual step. Defaults below
are for an individual step, unless marked as profile-dependent. Use
`komaink steps show <name>` for the installed version.
The output also identifies geometry-changing steps. Stage comparisons use
this information to decide where to apply the output crop; see
[`benchmark --stages`](commands.md#compare-pipeline-stages).

### split

Detects a spread when width > height × `ratio`.

| Parameter | Default | Meaning |
|---|---|---|
| `mode` | `split` | `split`, `rotate`, `keep`, or `both` (rotated spread then halves) |
| `order` | `auto` | `auto` follows reading direction; `rtl` or `ltr` selects the first half |
| `ratio` | `1.0` | Spread threshold, 0.5–4 |
| `skip_first` | `false` | Leave the first page unchanged |

### autocrop

Removes uniform margins.

| Parameter | Default | Meaning |
|---|---|---|
| `background` | `auto` | `auto`, `white`, or `black` |
| `threshold` | `24` | Distance from pure background, 0–254 |
| `tolerance` | `0.005` | Allowed fraction of non-background pixels in a blank line |
| `max` | `0.2` | Maximum fraction removed from each side |
| `padding` | `0` | Pixels of margin retained |

### denoise

Median filter for scan noise and JPEG artifacts. Disabled in the derived
pipeline; enable with `--step denoise`.

| Parameter | Default | Meaning |
|---|---|---|
| `radius` | `1` | Filter radius in pixels, 1–3 |

### grayscale

| Parameter | Default | Meaning |
|---|---|---|
| `mode` | `auto` | `auto` converts on B/W profiles or if detected gray; `always` or `detect` |
| `tolerance` | `16` | Channel difference under which a pixel counts as gray |
| `max_color` | `0.005` | Maximum fraction of colored pixels for gray detection |

### levels

| Parameter | Default | Meaning |
|---|---|---|
| `auto` | `true` | Stretch the histogram |
| `black_clip`, `white_clip` | `0.5` each | Percentage clipped at each end |
| `gamma` | `1.0` | Greater than 1 darkens midtones; 1 is neutral |
| `contrast` | `0.0` | Adjustment from -1 to 1 |

### resize

| Parameter | Default | Meaning |
|---|---|---|
| `mode` | `fit` | `fit`, `width`, `height`, or `stretch` |
| `filter` | `lanczos3` | `lanczos3`, `catmull-rom`, `gaussian`, `triangle`, or `nearest` |
| `upscale`, `downscale` | `true` each | Allow enlargement or reduction |
| `width`, `height` | profile | Target dimensions in pixels |

`fit` preserves aspect ratio; `stretch` does not. CLI `--width` and
`--height` change the profile dimensions, but explicit step dimensions
still take precedence.

### sharpen

Unsharp mask, usually after resize.

| Parameter | Default | Meaning |
|---|---|---|
| `sigma` | `1.0` | Blur radius |
| `amount` | `0.6` | Effect strength |
| `threshold` | `2` | Minimum pixel difference to sharpen |

### quantize

Reduces levels per channel; by default color pages are left unchanged.

| Parameter | Default | Meaning |
|---|---|---|
| `levels` | profile | Levels per channel, 2–256 |
| `dither` | `none` | `none`, `floyd-steinberg`, or `ordered` |
| `color` | `false` | Also process color pages |

### dither

Same parameters and behavior as `quantize`, except `dither` defaults to
`floyd-steinberg`.

## Configuration example

This replaces the whole pipeline, not just the listed steps:

```toml
[[pipeline.step]]
name = "split"
mode = "rotate"

[[pipeline.step]]
name = "resize"
filter = "catmull-rom"

[[pipeline.step]]
name = "dither"
levels = 16
```

See [Configuration](configuration.md) for saving it globally or in a
profile. Preview results before converting a library.
