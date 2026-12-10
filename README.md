<p align="center">
  <img src="docs/assets/komaink-logo.jpg" alt="KomaInk logo" width="260">
</p>

# KomaInk

**Prepare manga for your e-reader.**

KomaInk converts CBZ volumes and image folders into e-reader-ready CBZ
files. It can resize pages, split spreads, optimize grayscale images, and
add KOReader settings.

## Install

Download the archive for your system from the
[latest GitHub release](https://github.com/EsOsO/komaink/releases/latest),
extract it, and run `komaink` (`komaink.exe` on Windows). Releases include
builds for Linux, macOS, and Windows.

To install from source, use Cargo (Rust 1.80 or newer):

```sh
cargo install --path crates/komaink-cli
```

## Convert a book

```sh
komaink convert "My Manga.cbz" -o ./converted -p kobo-sage
```

List supported devices with `komaink profiles list`.

## Documentation

See the [user guide](docs/README.md) for installation, setup, commands,
device profiles, and configuration. Start with [getting started](docs/getting-started.md)
or see the full [command reference](docs/commands.md). Read the
[changelog](CHANGELOG.md) for the release history.
