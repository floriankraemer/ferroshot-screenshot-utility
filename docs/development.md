# Development

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
make check
```

`make check` adds the coupling gate and the dependency audit.
Linux and Windows release artifacts are built in Docker with `make build`.
macOS needs a Mac host: `make build-osx`.

## Releases

Bump the workspace `version` in `Cargo.toml`, commit, and tag `vX.Y.Z`.
The release workflow checks that the tag matches the version, runs the tests, builds all platforms and creates a draft release.
Every push to the default branch refreshes the rolling `latest` pre-release.
