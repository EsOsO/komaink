# Input and output

## Inputs and discovery

Each input can be a `.cbz` ZIP archive, a folder directly containing
images (one volume), or a library folder to scan recursively. Multiple
inputs are accepted:

```sh
komaink convert "Volume 1.cbz" "Volume 2.cbz" -o out -p kobo-sage
komaink convert ~/manga -o out -p kobo-sage --dry-run
```

When an input folder directly contains images it is treated as one volume
rather than scanned for other volumes. During recursive discovery, each
image folder and CBZ found is a volume. Hidden entries, `.sdr` folders and
`__MACOSX` are skipped. Keep the output directory outside the input library
to avoid rediscovering generated CBZ files on later runs.

Pages are selected by extension: `jpg`, `jpeg`, `png`, `webp`, `gif`,
or `bmp` (case-insensitive). Within a CBZ, images in subfolders are
included; image folders use their directly contained images. Pages are
sorted naturally, so `2.png` precedes `10.png`. Hidden entries and macOS
resource files are ignored. Content is decoded independently of the
selected extension. CBR/RAR and PDF are not supported.

Unreadable image pages are skipped with a warning and listed in the
report. A volume fails if it has no decodable pages. Errors while reading
or planning an input can stop the run before conversion.

## Output

Without a naming template, output paths mirror subfolders under the input
library and use the input name with `.cbz`. A
[naming template](metadata-koreader.md#naming-templates) can override
the name or directory layout. KomaInk checks for collisions among planned
volumes before processing; a matching existing output may be replaced
when reconversion is needed, so choose the destination carefully.

Each CBZ contains `ComicInfo.xml` followed by pages named `000.png`,
`001.jpg`, etc. Pages are written to a temporary `.cbz.part` file and
renamed on completion. `--dry-run` prints the planned paths and effective
pipeline without writing output.

With `--format auto`, gray pages are PNG and color pages are JPEG (quality
85 by default). Gray PNGs whose pixels all lie on the 16-level grid are
stored at 4-bit depth; other gray PNGs use 8-bit. Use `--format png`,
`--format jpeg`, or `--format webp` to force a format. WebP output is
lossless. Resizing or format changes can make output larger than the input.

## Skipping up-to-date volumes

The output ZIP comment stores a fingerprint of the KomaInk version, input
file names, sizes and modification times, and effective content options.
For image folders, the `ComicInfo.xml` size and modification time are
included too. This is not a content hash: changes preserving those file
attributes may not be detected. If the fingerprint matches, KomaInk skips
the volume; when KOReader output is requested, the sidecar must also
exist. Use `--force` to reprocess:

```sh
komaink convert ~/manga -o out -p kobo-sage --force
```

## JSON report

`--report run.json` writes a report after conversion. Its top-level fields
are `profile`, `pipeline`, and `volumes`. Each volume has `input`, `output`,
`status` (`converted`, `skipped`, or `failed`), `pages_in`, `pages_out`,
`bytes_in`, `bytes_out`, and `millis`; `error`, `direction`, and
`skipped_pages` appear when applicable. Skipped volumes are not
reprocessed, so their input and page counts are not populated. Dry runs
do not write a report.
