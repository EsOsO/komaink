# Configuration

Configuration is optional, but a device profile must be selected using
`-p` or `defaults.profile`.

```sh
komaink config path
komaink config init
komaink config init --path my-settings.toml
```

`init` creates a commented example; it refuses to overwrite an existing
file unless `--force` is supplied. The usual Linux user path is
`~/.config/komaink/config.toml`; use `config path` for the actual location.
Edit the file to uncomment and change the settings you want.

## Defaults

For example:

```toml
[defaults]
profile = "kobo-sage"
format = "auto"
quality = 85
direction = "auto"
koreader = true
naming = "{series}/{series}[ v{volume:02}][ c{number:03}]"
```

`format` is `auto`, `png`, `jpeg`, or `webp` (lossless); `quality` is 1–100
and applies to JPEG. `direction` is `auto`, `rtl`, or `ltr`. `koreader` and
`naming` apply to conversion.
See [commands](commands.md) for the corresponding CLI options.

## Profiles and pipeline

Custom definitions live under `[profiles.<id>]`; they can inherit from a
built-in profile or specify dimensions. A profile may contain its own
`[[profiles.<id>.pipeline.step]]` list. See
[device profiles](profiles.md#custom-profiles).

A global `[[pipeline.step]]` list replaces the selected profile's
pipeline for every profile. See [pipeline](pipeline.md#configuration-example)
and [`examples/kobo-dither.toml`](../examples/kobo-dither.toml).

## Loading and precedence

KomaInk loads the user file if it exists, then the file specified with
`--config FILE`. Use `--no-user-config` to ignore the user file:

```sh
komaink --no-user-config --config my-settings.toml convert volume.cbz -o out
```

Default values merge individually, with the later file winning. Profile
definitions are applied in load order; inheritance can refer to profiles in
the same file or a previously loaded file. A later global pipeline replaces
the earlier one completely. Explicit CLI options override configuration;
pipeline overrides have their own
[application order](pipeline.md#changing-the-pipeline-from-the-command-line).
Unknown configuration fields are errors.
