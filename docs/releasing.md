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
5. Create and push a matching tag:

   ```sh
   git tag -a v0.2.0 -m "Release v0.2.0"
   git push origin v0.2.0
   ```

The release workflow checks that the tag matches the CLI version. It tests
and builds on Linux, Windows, and macOS. It then creates a GitHub Release
with a platform archive and `SHA256SUMS`.
