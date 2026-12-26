# Architecture

A short arc42-style overview.
The Mermaid diagrams render on GitHub; the mdBook site shows them as code.

## 1. Goals

- A function-wise clone of KDE Spectacle on Linux, Windows and macOS.
- Screen recording with little processor load: frames go to a hardware encoder.
- All logic is testable without a window, a screen or an operating system service.
- One GUI and one console front end share the same core.

## 2. Constraints

- Rust edition 2024, MSRV 1.100, GPL-3.0-only.
- GUI with egui and eframe.
- CI fails on complexity (clippy), on module cycles and weak coupling grades (cargo-coupling) and on known vulnerable dependencies (cargo-audit).
- No user-facing string literal in `ferroshot-gui`; every text comes from a catalog.

## 3. Context

```mermaid
flowchart LR
    user([User])
    gui[ferroshot-gui]
    cli[ferroshot]
    user --> gui
    user --> cli
    gui --> os[(Screen, clipboard, files)]
    cli --> os
    os --- x11[X11 server]
    os --- portal[xdg-desktop-portal]
    os --- win[Windows desktop]
    os --- mac[macOS CoreGraphics]
    os --- media[Encoders and audio devices]
```

The user starts either binary.
Both capture the screen through the operating system, write image files and talk to the clipboard.
Only the GUI records video.

## 4. Solution strategy

- Layers with dependencies pointing down only; the coupling gate keeps them honest.
- Ports for everything the OS provides: `CaptureBackend`, `RecorderBackend`, `ClipboardSink`, `Launcher`, clocks.
  Tests inject mocks, so the `Session` state machine and the editor run without a display.
- One capture path: every mode takes one shot of the desktop and crops it.
  A platform backend only delivers the desktop, the monitor layout, the window list and the pointer.
- Settings are read leniently, so a hand-edited file never blocks startup.

## 5. Building blocks

```mermaid
flowchart TD
    gui[ferroshot-gui<br/>egui views, commands, themes]
    cli[ferroshot-cli<br/>flags, delivery, exit codes]
    app[ferroshot-app<br/>Session, Editor, region, output, i18n, hotkeys, instance guard]
    core[ferroshot-core<br/>geometry, capture backends, annotate, encode, naming, settings]
    record[ferroshot-record<br/>RecorderBackend, per-OS recorders, effects, audio mixer, project file, MP4]
    gui --> app
    gui --> record
    gui --> core
    cli --> core
    app --> record
    app --> core
    record --> core
```

| Crate | Binary | Role |
| --- | --- | --- |
| `ferroshot-core` | | Domain without UI: `Rect`, `Monitor`, `CaptureBackend` and the per-OS backends, `Document` with shapes, undo and rendering, encoders, file name templates, `Settings` |
| `ferroshot-record` | | Screen recording without UI: the `RecorderBackend` and `Recording` traits and the per-OS backends, plus the pure code they share (effect sprites, audio mixer, timeline, project file, MP4 writer) |
| `ferroshot-app` | | UI-agnostic application layer: `Session` capture state machine, `RecordingSession`, `Editor`, region selection, `Output` (save, copy, open), i18n catalogs, hotkey specs, single-instance guard |
| `ferroshot-gui` | `ferroshot-gui` | egui presentation. Views raise `Action`s, `App` runs them against the `Session` |
| `ferroshot-cli` | `ferroshot` | Console front end with Spectacle compatible flags, see [Command line](cli.md) |
| `icon-theme` | | Embedded Material icon theme, packed from `third_party/`; used by the GUI |

The diagram shows the layering; each crate's `Cargo.toml` lists its exact dependencies.
Dependencies point downward only.

## 6. Runtime: one capture

```mermaid
sequenceDiagram
    participant U as User
    participant G as ferroshot-gui App
    participant S as Session
    participant B as CaptureBackend
    U->>G: Ctrl+1
    G->>S: request_capture(mode)
    S->>S: CountingDown until the delay is over
    S->>B: capture(mode, options) on a worker
    B-->>S: Capture
    S-->>G: SessionEvent::Captured
    G->>U: status text
```

`Session` moves through `Idle`, `CountingDown`, `Capturing` and `Captured`.
A newer request replaces an older one, and the old result is dropped.

### Recording

`RecordingSession` in `ferroshot-app/src/recording.rs` is separate from `Session`.
It moves through `Idle`, `CountingDown`, `Starting`, `Recording`, `Paused`, `Saving` and `Exporting`.

```mermaid
flowchart LR
    screen[Screen capture] --> blend[Blend sprites]
    input[Pointer, clicks, keys] --> fx[effects::Renderer]
    fx --> blend
    blend --> enc[H.264 encoder] --> mp4[(MP4)]
    devices[Audio devices] --> mixer[audio::Mixer] --> aac[AAC encoder] --> mp4
    input -. layer mode .-> project[(.ferroshot-project)]
    project -. export .-> fx
```

- Each backend delivers frames and events; the shared `effects` module turns events into small sprites, and only those are blended over the frame.
- In layer mode nothing is blended while recording. Export decodes the clean video, draws the same sprites and encodes a new file, copying the audio unchanged.
- One `Timeline` stamps video, audio and input, so pauses vanish from all of them.

| System | Capture | Blend and encode | MP4 written by |
| --- | --- | --- | --- |
| Windows | Windows Graphics Capture | Direct2D, Media Foundation | `ferroshot-record/src/mp4` |
| macOS | ScreenCaptureKit | CoreImage, AVAssetWriter | AVAssetWriter |
| Linux | XShm or ScreenCast portal and PipeWire | GStreamer | `ferroshot-record/src/mp4`; exports by GStreamer `mp4mux` |

## 7. Deployment

One workspace builds two binaries.
Linux and Windows artifacts come from Docker builds, macOS from a native runner.
See [Development](development.md#releases).

## 8. Cross-cutting concepts

- **i18n**: TOML catalogs in `crates/ferroshot-app/locales/`, English is the fallback, a test checks every catalog against English.
- **Errors**: backend errors map to a small set (unsupported, permission denied, no window, invalid region) that the CLI turns into exit codes and the GUI into translated notices.
- **Settings**: one `settings.toml`, shared by GUI and CLI. Recording uses its `[recording]` table.
- **Privacy**: key display is off by default, keys pass a filter before they are stored, and no log or error message contains a key.

## 9. Decisions

- Portal instead of compositor protocols on Wayland: one code path for every desktop, at the price of no window or monitor information.
- Crop from a full shot instead of per-mode grabs: one tested compositing path for all platforms.
- Unsigned macOS and Windows builds until a signing account exists.
- Each system records with its own media APIs, without FFmpeg, to keep frames on the GPU.
- Fragmented MP4, so that a crash keeps what was recorded.
- Effects are burned in by default; a separate layer file is optional. Layers inside the video file are not possible with H.264 in MP4.

## 10. Quality

The gates are listed in [Development](development.md#quality-gates).

## 11. Risks and debt

- The GUI covers a fraction of the library; see [Features](features.md).
- No window or monitor capture on Wayland.
- The window shadow option has no effect.
- No recording backend has run on real hardware yet, see the [roadmap](recording-roadmap.md).
- On Linux the tray icon needs a StatusNotifier host, and global shortcuts are not registered on Wayland.
