# Installation

KomaInk is a single command-line program, `komaink`, written in pure Rust:
it needs no system libraries (no ImageMagick, no unzip).

## Download a release

Download the archive for your operating system from the
[latest GitHub release](https://github.com/EsOsO/komaink/releases/latest).
The asset name includes the version and target platform.

On Linux or macOS, extract the `.tar.gz` archive:

```sh
tar -xzf komaink-v1.0.1-x86_64-unknown-linux-musl.tar.gz
```

Use the exact asset name from the release. On Windows, extract the `.zip`
archive and add the folder that contains `komaink.exe` to `PATH`, or run
the program from that folder.

Starting with version 1.0.1, Linux releases use static musl binaries.
They do not require a specific host glibc version and also run on NixOS.

On Linux and macOS, place `komaink` in a folder on `PATH`. Then check the
installation:

```sh
komaink --version
komaink profiles list
```

## Build from source

Requires Rust 1.80 or newer:

```sh
cargo install --path crates/komaink-cli
```

The binary is installed in `~/.cargo/bin`, which must be in your `PATH`.

## Optional: a configuration file

KomaInk works without any configuration. To avoid repeating options such
as the device profile, create the user configuration file:

```sh
komaink config init      # writes a commented example
komaink config path      # prints where it is
```

See [Configuration file](configuration.md).

Next: [Getting started](getting-started.md).
