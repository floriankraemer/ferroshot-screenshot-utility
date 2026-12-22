# Changelog

All notable changes to ferroshot are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.0] - 2026-12-22

First published release; the `v0.1.0` build failed and was never released.

### Added

- Screen, window and region capture with an annotation editor, undo/redo and crop.
- `ferroshot-gui` desktop app and `ferroshot` console binary for Linux, Windows and macOS.
- Settings window with search, built-in themes and remappable shortcuts.
- Interface in English, German, Spanish, French, Ukrainian, Polish, Chinese and Japanese.
- Application icon.
- Packages: Windows `.msi` and `.zip`, Linux `.AppImage`, `.deb` and `.tar.gz`, macOS `.dmg`.

### Fixed

- The capture button and mode picker stay on one row.
- Annotation edges are smooth in the editor at low zoom.
- Release binaries keep their build stamp.

### Security

- Dependency updates for RustSec advisories and fixes for SonarCloud findings.
