# Recipes and troubleshooting

## Test one page first

```sh
komaink preview volume.cbz -o preview.png -p kobo-sage --page 5 \
  --set levels.gamma=1.4
```

Open the image and compare it with other settings. The actual extension
depends on the output format; a spread can produce multiple files.

To see how a parameter affects later steps, make a stage comparison:

```sh
komaink benchmark volume.cbz -p kobo-sage --page 5 \
  --vary levels.gamma=1.0,1.4 \
  --stages -o stages.html
```

Open the HTML report to compare full pages, zoom in, and download a profile.
Add `--crop` to compare a smaller region. See the
[benchmark reference](commands.md#compare-pipeline-stages) for crop and
comparison limits.

## Preserve spreads or margins

```sh
komaink convert volume.cbz -o out -p kobo-sage --set split.mode=rotate
komaink convert volume.cbz -o out -p kobo-sage --no-step autocrop
```

Use `split.mode=keep` to leave spreads intact, or `both` to output a
rotated spread and both halves. `--direction` controls the default split
order. Preview representative pages before processing the entire library.

## Enable dithering or denoising

```sh
komaink convert volume.cbz -o out -p kobo-sage \
  --set quantize.dither=floyd-steinberg --step denoise
```

`denoise` is disabled by default in the derived pipeline. These options
assume the derived e-ink pipeline includes `quantize`; inspect a custom
pipeline with `--dry-run`.

## Output files are bigger than the input

Lossless PNG, enlargement and processing may increase file size. Try
disabling enlargement or forcing JPEG, and compare the visual result:

```sh
komaink convert volume.cbz -o out -p kobo-sage --set resize.upscale=false
komaink convert volume.cbz -o out -p kobo-sage --format jpeg --quality 80
```

The reader may still scale smaller images when displaying them.

## The wrong pages or names appear

Pages use natural filename order; rename source files if their names do not
reflect reading order. To correct metadata for a single volume, pass
`--series`, `--volume`, or `--number`. If the naming template causes
collisions, add `{stem}` or adjust metadata. See
[metadata](metadata-koreader.md).

## A conversion is skipped or a page is missing

Use `--force` to reprocess an up-to-date volume. Check warnings and
`--report run.json` for unreadable pages; verify the source archive and
image files if pages cannot be decoded. A volume with no decodable pages
fails. See [input and output](input-output.md).

## A profile or parameter is rejected

Run `komaink profiles list` and `komaink steps show <name>` to check
available names and parameters. Use `--dry-run` to inspect the effective
pipeline. `--set` requires the step to be present; use `--step` to add it.
Configuration files are validated, including unknown fields.
