<p align="center">
  <img src="docs/assets/komaink-logo.jpg" alt="KomaInk logo" width="260">
</p>

# KomaInk

**Prepare manga for your e-reader.**

KomaInk converts CBZ volumes and image folders into e-reader-ready CBZ
files. It can resize pages, split spreads, optimize grayscale images, and
add KOReader settings.

## Install

From a repository checkout, install with Nix:

```sh
nix profile install .
```

Or install with Cargo (Rust 1.80 or newer):

```sh
cargo install --path crates/komaink-cli
```

To run without installing, use Nix:

```sh
nix run . -- --help
```

## Convert a book

```sh
komaink convert "My Manga.cbz" -o ./converted -p kobo-sage
```

List supported devices with `komaink profiles list`.

## Documentation

See the [user guide](docs/README.md) for installation, setup, commands,
device profiles, and configuration. Start with [getting started](docs/getting-started.md)
or see the full [command reference](docs/commands.md).
