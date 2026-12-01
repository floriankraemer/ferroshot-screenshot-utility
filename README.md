# Speccraft

A screenshot and annotation tool written in Rust with egui, modelled on KDE Spectacle.
It runs on Linux, Windows and macOS.

Speccraft is under construction: the workspace and its contracts exist, the capture backends do not yet.

## Build

```
cargo build --workspace
make gui     # start the GUI (speccraft-gui)
make cli     # run the console binary (speccraft)
make check   # fmt, clippy, tests, coupling, audit
```

Documentation is in [docs/](docs/README.md).

## Contributing

Commit messages and pull request titles follow [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/).
`fix` bumps the patch version, `feat` the minor version, and `!` or `BREAKING CHANGE` a breaking release.

## License

GPL-3.0-only, see [LICENSE](LICENSE).
Bundled icons keep their own licenses in `third_party/`.
