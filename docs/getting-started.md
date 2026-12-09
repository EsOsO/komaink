# Getting started

This walk-through converts a volume for a Kobo Sage. Replace the profile
with your device: `komaink profiles list` shows them all (see
[Device profiles](profiles.md)).

## 1. Pick the device profile

```sh
komaink profiles list
```

```
ID                           NAME                                RESOLUTION COLOR  LEVELS
...
kobo-sage                    Kobo Sage                            1440x1920 no         16
...
```

The profile tells KomaInk the screen resolution, whether it shows color,
and how many gray levels it displays.

## 2. Look before converting (optional)

`--dry-run` (`-n`) prints what would be done and the exact pipeline, and
writes nothing:

```sh
komaink convert "Chainsaw Man 176 (2024) (Digital).cbz" -o out -p kobo-sage -n
```

```
Profile:  Kobo Sage (1440x1920, grayscale)
Pipeline: split > autocrop > grayscale > levels > resize > sharpen > quantize

convert            Chainsaw Man 176 (2024) (Digital).cbz (18 pages)
                   -> out/Chainsaw Man 176 (2024) (Digital).cbz

Effective pipeline:
[[pipeline.step]]
name = "split"
...
```

To see the result on one page, `preview` runs the pipeline on a single page
and saves it as an image you can open on your computer:

```sh
komaink preview "Chainsaw Man 176 (2024) (Digital).cbz" --page 3 -o p3.png -p kobo-sage
```

```
p3.png (1232x1920, 561.97 KiB)
```

## 3. Convert

```sh
komaink convert "Chainsaw Man 176 (2024) (Digital).cbz" -o out -p kobo-sage
```

```
  converted  Chainsaw Man 176 (2024) (Digital).cbz: 18 -> 19 pages, 3.58 MiB -> 10.86 MiB (+203.7%) in 1.1s

Done: 1 converted, 0 skipped, 0 failed. Size: 3.58 MiB -> 10.86 MiB (+203.7%)
```

Here the page count grew because a double-page spread was split in two, and
the size grew because the source pages were smaller than the screen and
were enlarged (see [Recipes](recipes.md#output-files-are-bigger-than-the-input)
to keep them small).

Running the same command again does nothing, because the output is up to date:

```
  skipped    Chainsaw Man 176 (2024) (Digital).cbz (up to date: out/Chainsaw Man 176 (2024) (Digital).cbz)
```

Use `--force` to convert again anyway.

## 4. A whole library, KOReader-ready

Pass a folder: it is scanned recursively and every CBZ (or folder of
images) is converted. A naming template groups the output by series, and
`--koreader` adds KOReader settings next to each book:

```sh
komaink convert ~/manga -o out -p kobo-sage --koreader \
  --naming "{series}/{series}[ v{volume:02}][ c{number:03}]"
```

```
out/
└── Chainsaw Man/
    ├── Chainsaw Man c176.cbz
    └── Chainsaw Man c176.sdr/
        └── metadata.cbz.lua
```

Series, volume and chapter numbers come from `ComicInfo.xml` or, when it
is missing, from the file name. See
[Metadata and KOReader](metadata-koreader.md).

## 5. Copy to the device

Copy the output folder to the device (USB or SD card), keeping each
`.sdr` folder next to its `.cbz`. The sidecar requests right-to-left
page turns and full-page zoom for this example; behavior can depend on
the KOReader version and its settings. Other readers may ignore it.

## 6. Save your choices

Instead of repeating `-p`, `--koreader` and `--naming`, put them in the
configuration file:

```sh
komaink config init
```

```toml
[defaults]
profile = "kobo-sage"
koreader = true
naming = "{series}/{series}[ v{volume:02}][ c{number:03}]"
```

Now `komaink convert ~/manga -o out` is enough. See
[Configuration file](configuration.md).

## Next steps

- Tune the image processing: [Pipeline](pipeline.md).
- All options: [Commands](commands.md).
