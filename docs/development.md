# Development

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
make check
```

## Make targets

Run `make` for the list.

| Target | What it does |
| --- | --- |
| `make gui` | Release build, then start `ferroshot-gui` |
| `make cli ARGS="--version"` | Release build, then run `ferroshot` |
| `make debug`, `make release` | Build the workspace |
| `make test` | Tests on the host |
| `make lint` | Clippy with `-D warnings` |
| `make fmt` | Format all crates |
| `make coupling` | Coupling gate, needs `cargo install --locked cargo-coupling` |
| `make audit` | RustSec advisories for `Cargo.lock`, needs `cargo install --locked cargo-audit` |
| `make check` | fmt check, lint, test, coupling and audit |
| `make coverage` | Line coverage with cargo-llvm-cov, fails under 85 percent; `ferroshot-gui` is excluded |
| `make mutants ARGS="-p ferroshot-core"` | Mutation tests with cargo-mutants, slow and manual |
| `make test-container` | fmt, clippy and tests in the Linux Docker image under Xvfb |
| `make build-linux`, `make build-windows` | Release binaries from Docker into `dist/linux/` and `dist/windows/` |
| `make build-osx` | Release binaries on a Mac into `dist/macos/` |

Building the GUI on Linux needs the X11, Wayland and OpenGL development libraries; the Docker image lists them.
`make build-osx` copies the two binaries only; the app bundle and dmg are assembled by the build workflow.

## Recording on Linux

The Linux recorder sits behind the `gstreamer` feature, because building it needs extra development packages.
Without the feature it is not compiled, and every recording call reports "not supported".
`make gui`, `make check` and `cargo test --workspace` do not enable it; `make build-linux` and `make test-container-recording` do.

On Debian and Ubuntu, building needs:

```
sudo apt install libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev libpipewire-0.3-dev libclang-dev
```

Running needs the [GStreamer plugins](platforms.md#recording-on-linux).

```
cargo run --release -p ferroshot-gui --features gstreamer
cargo clippy -p ferroshot-record --all-targets --features gstreamer -- -D warnings
```

An ignored end-to-end test records whatever `DISPLAY` shows, so run it on a virtual X server only.
It needs `xdotool`:

```
FERROSHOT_E2E=1 xvfb-run -a cargo test -p ferroshot-record --features gstreamer -- --ignored
```

`make test-container-recording` runs clippy, all tests and the end-to-end test with the feature in the Linux image, so the host needs none of these packages.

## Benchmark

`ferroshot-record` has a benchmark for the Windows recorder.
It records your screen, so run it on purpose.

```
cargo run --release -p ferroshot-record --example bench -- --seconds 60 --fps 60
```

The options are `--seconds N`, `--fps 30|60`, `--monitor ID`, `--region X,Y,WxH`, `--effects on|off`, `--layered`, `--audio ID` (repeatable), `--output FILE` and `--list`.
With `--layered` it also exports the project and prints how long that took.
Setting `FERROSHOT_RECORD_STATS` makes any Windows recording print per-stage timings when it ends; the benchmark sets it.

## Quality gates

CI fails when code crosses these thresholds:

- Complexity: clippy's `excessive_nesting` (4), `cognitive_complexity` (15), `too_many_lines` (80) and `too_many_arguments` (7), enabled in the workspace `Cargo.toml` with limits in `clippy.toml`.
- Coupling: `make coupling` runs [cargo-coupling](https://crates.io/crates/cargo-coupling) per crate and fails on any circular module dependency or a health grade below C.
  Settings live in `.coupling.toml`.
- Dependencies: `make audit` checks `Cargo.lock` against the [RustSec advisory database](https://rustsec.org).
- Quality: `.github/workflows/quality.yml` measures line coverage with `make coverage-lcov`, uploads it to Codecov and SonarCloud, and publishes the test and coverage badge data to the `badges` branch.
  SonarCloud runs only when the `SONAR_TOKEN` secret is set.
  `.github/workflows/codeql.yml` runs CodeQL on the Rust sources.
- Tests, formatting and clippy run on Linux, Windows and macOS, followed by a smoke run of `ferroshot --version`.

Fix a finding by splitting the code, not by raising a threshold or adding `#[allow]`.

## Architecture

Six crates with downward dependencies; see [Architecture](architecture.md).

| Crate | Role |
| --- | --- |
| `ferroshot-core` | Domain without UI: geometry, capture backends, annotation engine, encoders, naming, settings |
| `ferroshot-record` | Screen recording: backends, effects, audio mixer, project file, MP4 writer |
| `ferroshot-app` | Session and recording state machines, editor model, output, i18n, hotkey specs |
| `ferroshot-gui` | egui presentation, binary `ferroshot-gui` |
| `ferroshot-cli` | Console front end, binary `ferroshot` |
| `icon-theme` | Embedded Material icon theme |

Rules that matter when you add code:

- No user-facing string literal in `ferroshot-gui`.
  Use `t`, `tr` or `tn` from `ferroshot_app::i18n` and add the key to all eight catalogs.
- Views raise `Action`s and hold no logic; `App` executes them.
- The content of every window and dialog is padded with `views::CONTENT_PADDING`.
- Icons come from the Material icon theme first, then from Lucide in `third_party/lucide/`.

## Releases

Commit messages and pull request titles follow [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/).
`fix` bumps the patch version, `feat` the minor version, and `!` or `BREAKING CHANGE` the major version.

1. Bump `version` in the workspace `Cargo.toml`.
2. Commit it.
3. Tag the commit `vX.Y.Z`, or `vX.Y.Z-rc.1` for a pre-release, and push the tag.

`.github/workflows/release.yml` then:

1. Rejects a tag that is not strict semver or does not match the version in `Cargo.toml`.
2. Runs the tests on all three systems.
3. Builds through `build.yml`, which stamps the version, smoke-tests each binary and uploads the packages.
4. Creates a **draft** release with a `SHA256SUMS` file and generated notes.

Edit the notes and publish the draft by hand.
Run the workflow from the Actions tab without a tag to dry-run the builds without publishing.

Every push to the default branch rebuilds the rolling `latest` pre-release through `latest.yml`.
It replaces the previous one and keeps GitHub's "Latest" badge on the newest stable tag.

| Platform | Assets |
| --- | --- |
| Linux x86_64 | `.tar.gz`, `.deb`, `.AppImage` |
| Linux arm64 | `.tar.gz`, `.deb` |
| Windows x86_64 | `.msi`, `.zip` |
| macOS arm64 | `.dmg`, unsigned |

The Windows and macOS legs may fail without blocking the Linux artifacts.

## Documentation

The book in `docs/` is built with [mdBook](https://rust-lang.github.io/mdBook/) and published to GitHub Pages by `docs.yml`.
Preview it with `mdbook serve`.
Write each sentence on its own line.
