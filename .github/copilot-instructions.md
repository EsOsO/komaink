# Copilot instructions for KomaInk

## Project shape

- Cargo workspace with Rust edition 2021 and minimum Rust 1.80:
  - `crates/komaink-core`: reusable conversion library and image pipeline.
  - `crates/komaink-cli`: `komaink` executable, clap arguments, TOML configuration, terminal progress, and JSON reports.
- The core crate must not perform terminal I/O. Progress uses `job::Event`; CLI presentation belongs in `komaink-cli`.
- The normal conversion flow is: resolve profile and pipeline options, discover and plan volumes, process pages in parallel, encode, update metadata, write the CBZ atomically, and optionally write a KOReader sidecar.

## Build and test

Use the repository's Nix development shell for the complete toolchain:

```sh
nix develop
# or
direnv allow
```

Common Cargo commands:

```sh
cargo build
cargo build --release
cargo run -p komaink-cli -- <command arguments>
cargo test
cargo test -p komaink-core
cargo test -p komaink-cli
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

After each code change, run `cargo build` so the debug binary is ready for user testing. Run `cargo build --release` only when preparing a release.

Run one test by name:

```sh
cargo test -p komaink-core <test_name>
cargo test -p komaink-cli --test cli <test_name>
cargo test -p komaink-cli --test cli converts_single_cbz_with_metadata_and_koreader
```

Run the CLI integration suite without the unit suites:

```sh
cargo test -p komaink-cli --test cli
```

Build and run the packaged binary with Nix:

```sh
nix build
./result/bin/komaink --help
nix run . -- --help
```

## Architecture and key data flow

- `crates/komaink-core/src/profile.rs` owns built-in and custom profiles. Profiles set dimensions, color behavior, gray levels, inheritance, and optional pipelines.
- `crates/komaink-core/src/pipeline/` defines `StepSpec`, `PipelineSpec`, CLI/TOML override application, parameter parsing, validation, and pipeline execution.
- `crates/komaink-core/src/steps/` contains the step registry and implementations. Steps implement `Step::apply(Page, &PageContext) -> Result<Vec<Page>>`; one input page may produce zero or multiple output pages.
- `crates/komaink-core/src/job.rs` plans conversions, fingerprints options/input state, detects output collisions, processes pages with Rayon, and reports volume/page events.
- `crates/komaink-core/src/archive.rs` handles CBZ and image-folder inputs and atomic CBZ output. Keep `ComicInfo.xml` as the first archive entry and add the cache marker as the ZIP comment.
- `crates/komaink-core/src/metadata/` preserves and updates ComicInfo, infers missing fields from filenames, renders naming templates, and writes KOReader sidecars.
- `crates/komaink-cli/src/config.rs` merges the user config with `--config`, resolves effective profiles and pipelines, and applies CLI precedence.
- `crates/komaink-cli/src/args.rs` contains clap definitions. `crates/komaink-cli/src/main.rs` owns command dispatch and terminal progress/report output.

## Configuration and pipeline precedence

- Read input configuration before resolving options: user config first, then `--config FILE`.
- Defaults are merged key-by-key. Profiles are added to the registry; a later global `[pipeline]` replaces an earlier global pipeline.
- Effective profile and pipeline selection is:
  1. Global `[pipeline]` from configuration.
  2. Pipeline declared by the selected profile.
  3. The profile-derived default pipeline.
- Apply command-line pipeline overrides in this fixed order regardless of argument position: `--pipeline`, `--step`, `--set`, `--no-step`.
- `Pipeline::build` validates every step, including disabled steps. Unknown steps and unknown parameters are errors.

## Adding or changing a pipeline step

When adding a step under `crates/komaink-core/src/steps/`:

1. Export `StepInfo` as `pub const INFO`, including name, summary, and parameter documentation.
2. Implement `build(&mut Params) -> Result<Box<dyn Step>>` and use `Params` accessors for typed, range-checked values.
3. Implement `Step::apply(page, ctx) -> Result<Vec<Page>>`; preserve `double` when the step represents an unsplit spread.
4. Register both the info and builder in `REGISTRY` in `steps/mod.rs`.
5. Add focused unit tests beside the implementation or update the CLI integration tests when user-visible behavior changes.

Parameter parsing rejects unconsumed keys via `Params::finish`, so every accepted parameter must be read by the builder. Use the existing step implementations and `komaink steps show <name>` as the source of truth for parameter behavior.

## Repository-specific conventions

- Make small, focused commits regularly after changes pass the relevant checks. Update the workspace version using SemVer for each release-worthy change: patch for fixes, minor for backward-compatible features, and major for breaking changes. Set the version in the root `Cargo.toml` and keep `Cargo.lock` in sync; workspace crates inherit this version.
- Natural image and volume ordering is important. Use existing discover/archive helpers rather than ordinary lexicographic sorting.
- Input pages may be CBZ entries or image folders. CBZ-only output is supported; do not add CBR/RAR/PDF assumptions to archive code.
- Invalid or unreadable individual pages should be reported and skipped according to existing volume-report behavior. Do not let one bad page prevent the remaining pages or volumes from being handled.
- Cache fingerprinting includes the library version, source fingerprint, effective profile, pipeline, encoding, direction, metadata, and KOReader state. Naming determines the output path but is not hashed; `--force` bypasses the cache.
- Metadata precedence is existing ComicInfo, then filename inference for missing fields, then CLI/config metadata overrides.
- Archive writes must remain atomic: write a temporary file and rename only after successful completion.
- CLI integration tests use `assert_cmd`, `predicates`, `tempfile`, and generated CBZ fixtures under `crates/komaink-cli/tests/cli.rs`. Set an isolated `HOME`/`XDG_CONFIG_HOME` as those tests do to avoid the real user config.
- Use the existing `Error` variants in `crates/komaink-core/src/error.rs`; add a variant only when it is needed across a meaningful subsystem boundary.
- Rust files use rustfmt defaults. Run clippy with `--all-targets -- -D warnings` before changes are considered complete.

# IMPORTANT

Alway reply in ASD-STE100 Simplified Technical English (STE).
