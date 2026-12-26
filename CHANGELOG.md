# Changelog

All notable changes to ferroshot are listed here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.3.1] - 2026-12-26

### Fixed

- Recordings follow the capture mode.
  Before, the **Record** button ignored it and recorded the whole monitor unless a second list, **Record what**, was changed too.

### Added

- Recording of the window under the cursor.

### Changed

- The monitor to record is picked when the countdown ends, not when you click **Record**.

### Removed

- The **Record what** list, and with it the choice of a monitor by name.
  Move the pointer to the monitor during the countdown instead.

## [0.3.0] - 2026-12-26

### Added

- Screen recording to MP4 (H.264, AAC) of a monitor, a region or the active window, with pause and resume.
  It is tried on one Windows machine and experimental on Linux and macOS.
- Pointer highlight, animated clicks and click sound, with adjustable colours, sizes and transparency.
- Pressed keys drawn on screen, off by default, with a filter and adjustable position, look and size.
- Recording of one or more audio devices, mixed into one track or as one track per device.
- Separate layer mode that keeps effects out of the video until you export it.

### Changed

- macOS 13 or newer is now required.
- The Linux builds of `ferroshot-gui` now need the GStreamer 1.0 and PipeWire libraries to start.
  The `.deb` installs them; for the AppImage and the `.tar.gz` see [Platforms](docs/platforms.md#recording-on-linux).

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
