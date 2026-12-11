# Changelog

Changes are grouped by commit type and generated from the commit history.

## [1.1.0] - 2026-12-11

### Features

- Add visual pipeline benchmark ([24da446](https://github.com/EsOsO/komaink/commit/24da44677d0dc8993b3a2ca18a2f59f28af6c46e))

### Fixes

- Include original crop in benchmark ([0bb68dd](https://github.com/EsOsO/komaink/commit/0bb68ddba1af1764d6b264dfca49328a4b8f1562))
- Resize benchmark reference before cropping ([19b8561](https://github.com/EsOsO/komaink/commit/19b8561ef030c6c47ce8c9b1097614586d832319))

## [1.0.1] - 2026-12-10

### Fixes

- Build static Linux releases with musl to remove the host glibc dependency.
- Check that Linux release binaries have no dynamic loader or shared-library dependencies.

## [1.0.0] - 2026-12-10

### Features

- Add optional AI image upscaling ([2d9bb77](https://github.com/EsOsO/komaink/commit/2d9bb772da50b110832708e567a6bfc230ed5d92))
- Show progress percentages and estimated times ([4641dc4](https://github.com/EsOsO/komaink/commit/4641dc46d53ef683b6c461234386d3435ddc54fa))
- Add lossless WebP output support ([d828169](https://github.com/EsOsO/komaink/commit/d828169c094ee02c14a6de15b6d3a47694e00b10))

### Improvements

- Clarify dry-run and report serialization errors ([91bf06b](https://github.com/EsOsO/komaink/commit/91bf06bc520ccbb65371f8732f554d474d2c21a0))

### Other changes

- Initial KomaInk implementation: core library, CLI, Nix flake, docs ([ba9e447](https://github.com/EsOsO/komaink/commit/ba9e447341738d062594b1d5bc3292671cfceb92))
- Infer metadata from file names, optional naming segments, output collision check ([6297409](https://github.com/EsOsO/komaink/commit/62974097c01b8aed45a11f15650404305c30a2d6))
- Docs audit: accurate README/architecture, paste-ready `profiles show` ([df6fdea](https://github.com/EsOsO/komaink/commit/df6fdeae7b7dba232491def18ab389062eceb2b0))
- Verify device profiles and drop unused DPI field ([7aa2628](https://github.com/EsOsO/komaink/commit/7aa262821a37765a86efe94f5a0bd1f15c324330))
- Add PocketBook device profiles ([dce43d4](https://github.com/EsOsO/komaink/commit/dce43d4cffbf68fe24a69c92a09ae23f981581fa))
- Move gamma from profiles to the levels step ([a5cf629](https://github.com/EsOsO/komaink/commit/a5cf629657c3208565c775a327f7e0a4f1c4ecfa))
