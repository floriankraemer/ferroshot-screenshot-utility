# Features

Ferroshot copies the functions of KDE Spectacle.
The Status column tells where each function stands today:

- **Done**: implemented, tested and reachable by the user.
- **Implemented**: built and reachable, but not or only partly run on real hardware.

## Capture modes

| Mode | Command line | GUI shortcut | Status |
| --- | --- | --- | --- |
| Full screen (all monitors) | `-f` | `Ctrl+1` | Done |
| Current monitor (under the pointer) | `-m` | `Ctrl+2` | Done |
| Active window | `-a` | `Ctrl+3` | Done on X11, Windows and macOS |
| Window under cursor | `-u` | `Ctrl+4` | Done on X11, Windows and macOS |
| Rectangular region | `-r X,Y,WxH` | `Ctrl+5` | Done |

Every mode is served from one shot of the whole desktop that is then cropped.
The Wayland portal gives no window list, so the window modes fail there; see [Platforms](platforms.md).

The region selection model supports dragging a new rectangle, moving and resizing it by its handles, accepting on mouse release, and reusing the last region.
It lives in `ferroshot-app/src/region.rs`; the overlay window in `ferroshot-gui/src/views/overlay` uses it.

## Delay and options

| Option | Range or default | Status |
| --- | --- | --- |
| Delay | 0 to 60000 ms, default 0 | Done |
| Wait for Enter first (`--onclick`) | CLI only | Done |
| Include the pointer | off | Done on X11, Windows, macOS |
| Include window decorations | on | Done |
| Include the window shadow | off | Stored, but no backend draws a shadow yet |

The capture session counts the delay down on a clock, can cancel it, runs the capture on a worker thread, drops the result of a superseded request, and keeps a history of captures.
This is in `ferroshot-app/src/session.rs`.

## Annotation tools

The editor model in `ferroshot-app/src/editor` and the drawing engine in `ferroshot-core/src/annotate` provide:

| Tool | Notes |
| --- | --- |
| Select | Click a shape to select it, drag to move it |
| Pen | Free-hand stroke |
| Highlighter | Free-hand stroke, semi-transparent |
| Line | |
| Arrow | |
| Rectangle | Optional fill |
| Ellipse | Optional fill |
| Text | DejaVu Sans, adjustable size |
| Step marker | Numbered circle |
| Blur | Blurs the area under the rectangle |
| Pixelate | Pixelates the area under the rectangle |
| Crop | Pending crop rectangle that is applied or discarded, and can be restored |

Colour, line width, fill and text size are part of the editor style.
Undo and redo cover every change.
Shapes are stored in image pixel coordinates and rendered onto the base image on save and copy.
Status: Done.

## Saving and clipboard

| Function | Status |
| --- | --- |
| Save with a file name template | Done |
| Formats PNG, JPEG, WebP, BMP | Done |
| JPEG and WebP quality 1 to 100 | Done |
| Never overwrite: `-2`, `-3` are appended | Done |
| Atomic writes, so a failed save leaves no partial file | Done |
| Save as to a chosen path | Done |
| Copy the image to the clipboard | Done |
| Copy the file path | Done |
| Open the containing folder, open with another program | Done |
| After capture: open editor, save, copy, save and copy | Done |

Annotations are included in what is saved and copied.

### File name template

The default template is `Screenshot_%Y%M%D_%H%m%S`.

| Field | Meaning |
| --- | --- |
| `%Y`, `%y` | Year with four or two digits |
| `%M`, `%D` | Month, day |
| `%H`, `%m`, `%S` | Hour, minute, second |
| `%T` | Window title, sanitized so it cannot leave the save folder |
| `%d`, `%N` | Counter; `%3d` pads it to three digits |
| `%%` | A literal percent sign |

An unknown field stays as written.

## Screen recording

[Screen recording](recording.md) explains how to use these.
Recording on Linux and macOS is experimental: it has never run on a real desktop there.
The [roadmap](recording-roadmap.md#state-of-testing) lists what ran on which system.

| Function | Status |
| --- | --- |
| Record what the capture mode says (one monitor, a window or a region) to MP4 (H.264, AAC), 30 or 60 fps | Implemented; no single window on X11 |
| Pause, resume, stop from the window, the tray or global shortcuts | Implemented; no global shortcuts on Wayland |
| Pointer halo, click animation, click sound | Implemented |
| Pressed keys as keycaps, with a filter and a pause shortcut | Implemented, off by default |
| Microphones and system audio, mixed or one track per device | Implemented |
| Effects drawn into the video, or kept as a layer and exported later | Implemented |

## Shortcuts

Shortcuts apply inside the Ferroshot window.
`Ctrl` means Command on macOS.

| Command | Default | Id in `[keymap]` |
| --- | --- | --- |
| Full screen | `Ctrl+1` | `capture_full_screen` |
| Current monitor | `Ctrl+2` | `capture_current_monitor` |
| Active window | `Ctrl+3` | `capture_active_window` |
| Window under cursor | `Ctrl+4` | `capture_window_under_cursor` |
| Rectangular region | `Ctrl+5` | `capture_region` |
| Save | `Ctrl+S` | `save` |
| Copy to clipboard | `Ctrl+C` | `copy` |
| Undo | `Ctrl+Z` | `undo` |
| Redo | `Ctrl+Y` | `redo` |
| Start or stop recording | `Ctrl+R` | `record_toggle` |
| Pause or resume recording | `Ctrl+P` | `record_pause` |
| Show or hide pressed keys | `Ctrl+H` | `record_keys` |
| Open recording project | `Ctrl+O` | `open_project` |
| Settings | `Ctrl+,` | `settings` |
| Quit | `Ctrl+Q` | `quit` |

Change a binding in the `[keymap]` table of [settings.toml](settings.md).
An empty text unbinds the command.

The platform's copy keys run the command bound to `Ctrl+C`: `Cmd+C` on macOS, `Ctrl+C` and `Ctrl+Insert` on Windows and Linux.
The copied image includes the annotations and can be pasted into other applications.

### Global shortcuts

`ferroshot-app/src/hotkey.rs` parses shortcut specs such as `ctrl+shift+PrintScreen` and detects conflicts between them.
They are registered with the operating system through `global-hotkey`, except on Wayland.
Wayland has no portable way to do it; see [Platforms](platforms.md).

Recording has three global shortcuts:

| Command | Default | Id in `[keymap]` |
| --- | --- | --- |
| Start or stop recording | `Ctrl+Alt+R` | `global_record_toggle` |
| Pause or resume recording | `Ctrl+Alt+P` | `global_record_pause` |
| Show or hide pressed keys | `Ctrl+Alt+H` | `global_record_keys` |

## Tray and notifications

- A tray icon offers one entry per capture mode, then start or stop and pause or resume recording, then opening the window and quit.
  A click on the icon shows the window, or hides it when it is shown.
  Windows and macOS use `tray-icon`.
  Linux serves a StatusNotifierItem on D-Bus through `ksni`, so the desktop needs a StatusNotifier host: KDE has one, GNOME needs the AppIndicator extension.
  Without a host the app runs without a tray icon.
  The code is in `ferroshot-gui/src/system/tray/`.
- `ferroshot-app/src/notice.rs` translates every outcome and error (saved, copied, folder opened, permission denied and so on) into the user's language.
  While the window is on screen, each one appears as a toast in its lower right corner: 4 seconds for info, 8 seconds for errors.
  While the window is hidden, it is sent as an operating system notification through `notify-rust`.
  Clicking a toast that names a saved file opens its folder.
  On Linux, clicking the system notification does the same.
  The countdown of a delayed capture is always sent as a system notification.
- A second start of `ferroshot-gui` asks the running instance to act instead of opening another window.
  The instance shows its window, or starts the capture that the command line of the second start asks for.
  The guard is in `ferroshot-app/src/instance.rs`.

## Languages

English, German, Spanish, French, Ukrainian, Polish, Simplified Chinese and Japanese.
Add another one with [Translating](translating.md).
