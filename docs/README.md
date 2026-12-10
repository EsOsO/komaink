# KomaInk documentation

KomaInk converts manga volumes (CBZ files or folders of images) into CBZ
files optimized for a specific e-reader or tablet.

## User guide

1. [Installation](installation.md): build and install the `komaink` binary.
2. [Getting started](getting-started.md): convert your first volume and
   copy it to the device.
3. [Commands](commands.md): every command and option.
4. [Device profiles](profiles.md): built-in devices, choosing one, custom
   profiles.
5. [Pipeline](pipeline.md): how pages are processed, every step and its
   parameters, changing the pipeline.
6. [Configuration file](configuration.md): defaults, profiles and pipeline
   in TOML.
7. [Input and output](input-output.md): what is read, what is written,
   image formats, skipping up-to-date volumes, reports.
8. [Metadata and KOReader](metadata-koreader.md): `ComicInfo.xml`, file
   name inference, naming templates, KOReader settings.
9. [Recipes and troubleshooting](recipes.md): common tasks and problems.

## Developer guide

- [Architecture](architecture.md): crates, modules, conversion flow, adding
  a step.
- [Releasing](releasing.md): SemVer tags and automated GitHub releases.

## Conventions

- Commands are shown for a Unix shell. On Windows, adapt paths and shell
  syntax; for example, `~/manga` is not expanded the same way everywhere.
- `komaink <command> --help` always shows the options of the installed
  version; `komaink steps show <name>` shows the parameters of a step.
