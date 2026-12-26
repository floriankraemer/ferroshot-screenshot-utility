<p align="center"><img src="assets/icon.png" alt="Ferroshot icon" width="128"></p>

# Ferroshot

[![CI](https://github.com/floriankraemer/ferroshot-screenshot-utility/actions/workflows/test.yml/badge.svg?branch=master)](https://github.com/floriankraemer/ferroshot-screenshot-utility/actions/workflows/test.yml)
[![Tests](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/floriankraemer/ferroshot-screenshot-utility/badges/tests.json)](https://github.com/floriankraemer/ferroshot-screenshot-utility/actions/workflows/quality.yml)
[![Coverage](https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/floriankraemer/ferroshot-screenshot-utility/badges/coverage.json)](https://github.com/floriankraemer/ferroshot-screenshot-utility/actions/workflows/quality.yml)
[![codecov](https://codecov.io/gh/floriankraemer/ferroshot-screenshot-utility/graph/badge.svg)](https://codecov.io/gh/floriankraemer/ferroshot-screenshot-utility)
[![Quality Gate](https://sonarcloud.io/api/project_badges/measure?project=floriankraemer_ferroshot-screenshot-utility&metric=alert_status)](https://sonarcloud.io/summary/new_code?id=floriankraemer_ferroshot-screenshot-utility)
[![Maintainability](https://sonarcloud.io/api/project_badges/measure?project=floriankraemer_ferroshot-screenshot-utility&metric=sqale_rating)](https://sonarcloud.io/summary/new_code?id=floriankraemer_ferroshot-screenshot-utility)
[![Reliability](https://sonarcloud.io/api/project_badges/measure?project=floriankraemer_ferroshot-screenshot-utility&metric=reliability_rating)](https://sonarcloud.io/summary/new_code?id=floriankraemer_ferroshot-screenshot-utility)
[![Security](https://sonarcloud.io/api/project_badges/measure?project=floriankraemer_ferroshot-screenshot-utility&metric=security_rating)](https://sonarcloud.io/summary/new_code?id=floriankraemer_ferroshot-screenshot-utility)
[![CodeQL](https://github.com/floriankraemer/ferroshot-screenshot-utility/actions/workflows/codeql.yml/badge.svg?branch=master)](https://github.com/floriankraemer/ferroshot-screenshot-utility/actions/workflows/codeql.yml)
[![License](https://img.shields.io/github/license/floriankraemer/ferroshot-screenshot-utility)](LICENSE)

A screenshot, annotation and screen recording tool written in Rust with egui, modelled on KDE Spectacle.
It runs on Linux (X11 and Wayland), Windows and macOS.

> Ferroshot is under construction.
> The capture backends, annotation engine, settings, command line and application layer are done and tested.
> Screen recording is new: tried on one Windows machine, experimental on Linux and macOS.
> [docs/features.md](docs/features.md) marks what works today.

## Features

- Capture modes: full screen, current monitor, active window, window under cursor, rectangular region.
- Delay, pointer, window decoration options.
- Annotation tools: pen, highlighter, line, arrow, rectangle, ellipse, text, step markers, blur, pixelate, crop, with undo and redo.
- Save as PNG, JPEG, WebP or BMP with a Spectacle style file name template, or copy to the clipboard.
- Screen recording to MP4 with pointer highlight, click animation and sound, pressed keys on screen, and audio from several devices. See [docs/recording.md](docs/recording.md).
- Spectacle compatible command line (`ferroshot`).
- Light and dark theme, eight languages, remappable shortcuts.

## Install

Download a package from the [latest stable release](https://github.com/floriankraemer/ferroshot-screenshot-utility/releases) or the rolling [latest build](https://github.com/floriankraemer/ferroshot-screenshot-utility/releases/tag/latest).

| System | Package | Notes |
| --- | --- | --- |
| Linux x86_64 | `.AppImage`, `.deb`, `.tar.gz` | `chmod +x` the AppImage and run it, or `sudo apt install ./ferroshot-*.deb` |
| Linux arm64 | `.deb`, `.tar.gz` | |
| Windows x86_64 | `.msi`, `.zip` | Run the installer, or unzip and run `ferroshot-gui.exe` |
| macOS 13+ (Apple Silicon only) | `.dmg` | Unsigned: run `xattr -cr /Applications/ferroshot.app`, then grant Screen Recording |

On Linux, install the [GStreamer packages](docs/platforms.md#recording-on-linux) too.
Each file has a `.sha256` next to it.
Platform limits, such as Wayland and the macOS permission, are in [docs/platforms.md](docs/platforms.md).

## Build

You need Rust 1.100 or newer.
On Linux you also need the X11, Wayland and OpenGL development headers.
Recording on Linux needs the `gstreamer` feature, see [docs/development.md](docs/development.md#recording-on-linux).

```
cargo build --workspace --release
make gui     # start the GUI (ferroshot-gui)
make cli     # run the console binary (ferroshot)
make check   # fmt, clippy, tests, coupling, audit
```

## Documentation

- [Features](docs/features.md)
- [Screen recording](docs/recording.md)
- [Settings](docs/settings.md)
- [Themes](docs/themes.md)
- [Platforms](docs/platforms.md)
- [Command line](docs/cli.md)
- [Architecture](docs/architecture.md)
- [Development, builds and releases](docs/development.md)
- [Translating](docs/translating.md)
- [Recording roadmap](docs/recording-roadmap.md)

## Contributing

Commit messages and pull request titles follow [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/).
`fix` bumps the patch version, `feat` the minor version, and `!` or `BREAKING CHANGE` a breaking release.

## License

GPL-3.0-only, see [LICENSE](LICENSE).
Bundled icons keep their own licenses in `third_party/`.
