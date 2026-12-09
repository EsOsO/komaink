# Metadata and KOReader

## ComicInfo.xml

KomaInk reads `ComicInfo.xml` from the archive or the root of an image
folder. It carries forward metadata fields, including unknown fields, and
regenerates the page list and `PageCount` for the output. The XML is
rewritten rather than preserved verbatim: for example, attributes on
top-level fields are not retained. Invalid XML is ignored with a warning.
The first output page is marked as the cover.

Missing series, volume, chapter number and year can be inferred from the
input name, for example `Chainsaw Man v01 (2020) (Digital).cbz` or
`Tower Dungeon c011 (2024).cbz`. Existing metadata takes precedence over
inference; command-line metadata overrides take precedence over both:

```sh
komaink convert volume.cbz -o out -p kobo-sage \
  --series "My Series" --volume 1 --writer "Author" --language ja
```

Overrides apply to every volume in a run. See
[metadata options](commands.md#metadata-options) for the full list.

`--direction auto` uses left-to-right when `Manga` is `No`, otherwise
right-to-left. Use `--direction rtl` or `--direction ltr` to override it.
Right-to-left output sets `Manga` to `YesAndRightToLeft`; left-to-right
sets it to `No` only if no value was present. Check existing metadata
when explicitly overriding direction.

## Naming templates

`--naming` or `defaults.naming` sets an output name without `.cbz`:

```sh
komaink convert ~/manga -o out -p kobo-sage \
  --naming "{series}/{series}[ v{volume:02}][ c{number:03}]"
```

Available placeholders are `{stem}`, `{series}`, `{title}`, `{volume}`,
`{number}`, `{writer}`, `{publisher}`, and `{year}`. Numeric formatting
such as `{volume:02}` adds leading zeroes. A bracketed optional segment is
omitted if any placeholder within it is empty. A template containing `/`
builds its tree relative to the output root instead of mirroring input
subfolders. Unsafe filename characters are replaced.

For example, `Chainsaw Man v01 (2020).cbz` becomes
`Chainsaw Man/Chainsaw Man v01.cbz`. Templates can collide when metadata
is missing or duplicated; `--dry-run` checks for collisions, and adding
`{stem}` may help distinguish inputs.

## KOReader

`--koreader` writes a sidecar next to each converted book:

```text
Book.cbz
Book.sdr/metadata.cbz.lua
```

Copy both the CBZ and its `.sdr` directory together. The sidecar includes
page count, `inverse_reading_order`, `zoom_mode = "page"` and available
book properties derived from ComicInfo. KOReader may refresh metadata on
opening, and behavior can vary with its version and settings; verify on
your device. `--no-koreader` overrides a configured `koreader = true`.
Disabling it does not remove existing sidecars.
