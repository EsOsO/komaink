# Releasing

KomaInk uses SemVer. The version in the root `Cargo.toml` must match the
release tag. Use tags such as `v0.2.0`; Cargo prerelease versions such as
`0.2.0-rc.1` use the matching tag `v0.2.0-rc.1`.

## Create a release

1. Update `workspace.package.version` in the root `Cargo.toml`.
2. Run `cargo check --workspace` to update `Cargo.lock`.
3. Run the checks used by CI:

   ```sh
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   ```

4. Commit and push the version change to `main`.
5. Install `git-cliff` once with `cargo install git-cliff --version 2.14.2 --locked`.
   Generate the changelog for the next tag, then commit and push it:

   ```sh
   git cliff --tag v0.2.0 --output CHANGELOG.md
   git add CHANGELOG.md
   git commit -m "docs(changelog): prepare v0.2.0"
   git push origin main
   ```

6. Create and push a matching tag:

   ```sh
   git tag -a v0.2.0 -m "Release v0.2.0"
   git push origin v0.2.0
   ```

The release workflow checks that the tag matches the CLI version. It tests
that the changelog contains the release version, then tests and builds on
Linux, Windows, and macOS. It creates a GitHub Release with a platform
archive and `SHA256SUMS`. The `cliff.toml` file groups commit messages by
type; use conventional commit messages such as `feat:`, `fix:`, and
`refactor:` for clear entries.

Linux releases target `x86_64-unknown-linux-musl`. The workflow tests this
target and checks that the release binary has no dynamic loader or
shared-library dependencies before it packages the archive.

CI and release builds cache Cargo downloads and compiled dependencies with
`Swatinem/rust-cache`. Their cache keys are separate and include the platform
and target; the action also accounts for the Rust compiler and dependency
files. The first run builds without a cache. GitHub scopes release caches
to their tag, so these caches help retries of that tag, not later release
tags. Compare runs with the same toolchain, dependencies, and target to
measure the gain; runner queue time is not affected.
