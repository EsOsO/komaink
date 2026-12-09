# Installation

KomaInk is a single command-line program, `komaink`, written in pure Rust:
it needs no system libraries (no ImageMagick, no unzip).

## With Nix

From a checkout of the repository, with flakes enabled:

```sh
nix run . -- --help                   # run without installing
nix build && ./result/bin/komaink --help
nix profile install .                 # install into your user profile
```

## With Cargo

Requires Rust 1.80 or newer:

```sh
cargo install --path crates/komaink-cli
```

The binary is installed in `~/.cargo/bin`, which must be in your `PATH`.

## Check the installation

```sh
komaink --version
komaink profiles list
```

## Optional: a configuration file

KomaInk works without any configuration. To avoid repeating options such
as the device profile, create the user configuration file:

```sh
komaink config init      # writes a commented example
komaink config path      # prints where it is
```

See [Configuration file](configuration.md).

Next: [Getting started](getting-started.md).
