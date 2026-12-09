# Device profiles

A profile describes the screen of the target device. Select it with
`-p <ID>` or `defaults.profile` in the [configuration file](configuration.md).

## Fields

| Field | Meaning | Used by |
|---|---|---|
| `name` | Display name | messages |
| `width`, `height` | Native resolution in pixels, portrait orientation | [`resize`](pipeline.md#resize) |
| `color` | Whether the screen shows color | [`grayscale`](pipeline.md#grayscale) in `auto` mode: on black-and-white devices every page becomes gray |
| `gray_levels` | Gray levels the panel displays (2–256) | [`quantize`](pipeline.md#quantize); the derived pipeline adds `quantize` and `levels.gamma = 1.8` only when < 256 |
| `pipeline` | Optional pipeline that replaces the derived one | see [Pipeline](pipeline.md) |

Profiles combine screen properties with optional processing settings:

- **No DPI.** The current pipeline resizes in pixels and does not use DPI.
  The reader and its settings determine how the result is displayed.
- **No gamma.** Gamma is a processing choice, set with the
  [`levels`](pipeline.md#levels) step.

## Built-in profiles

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

The table lists the portrait pixel dimensions configured in KomaInk.
Some color e-ink screens have a lower effective color resolution than
their grayscale resolution. Actual display scaling depends on the reader.

## Choosing a profile

- Your device is listed: use its profile.
- Similar screen to a listed device: use that profile or adjust its
  resolution, color and gray levels to suit your device.
- Not listed: run `--width`/`--height` with the closest profile, or define
  a [custom profile](#custom-profiles).
- Black-and-white e-ink: the derived pipeline converts pages to gray and
  reduces them to 16 levels; automatic encoding writes them as 4-bit PNG.
- Color e-ink: color pages stay in color (JPEG); pages that look gray are
  converted to gray (PNG) to save space.
- `tablet`: LCD/OLED screens; no gray reduction and neutral contrast.

## Inspecting a profile

`komaink profiles show <ID>` prints the profile and the pipeline it uses,
as TOML ready to be pasted into the configuration file:

```toml
[profiles.kobo-sage]
name = "Kobo Sage"
width = 1440
height = 1920
color = false
gray_levels = 16

[[profiles.kobo-sage.pipeline.step]]
name = "split"
...
```

## Custom profiles

Custom profiles go in the [configuration file](configuration.md) under
`[profiles.<id>]`. Ids are free text; use lowercase and dashes for
consistency.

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

Rules:

- `inherits` copies another profile: a built-in one, or a custom one
  defined in the same file or in a file loaded earlier (the user
  configuration is loaded before `--config`). The fields you write replace
  the inherited ones. Inheritance chains are allowed, cycles are rejected.
- A profile with the id of an existing one and no `inherits` modifies it.
- Without `inherits` and without an existing profile of that id, `width`
  and `height` are required; the other fields default to `name` = the id,
  `color = false`, `gray_levels = 16`.
- An inherited profile without `name` is named after its id.
- Unknown fields are errors (for example `dpi` or `gamma`, which are not
  profile fields).
- If the profile has a `pipeline`, it replaces the derived pipeline (see
  [which pipeline is used](pipeline.md#which-pipeline-is-used)).

The new profile appears in `komaink profiles list`.
