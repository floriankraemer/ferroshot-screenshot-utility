# Screen recording

Ferroshot records a screen, a region or a window into an MP4 file with H.264 video and AAC audio.
It can highlight the pointer, animate clicks, add a click sound and draw the keys you press.

Recording is new and has seen little real hardware yet.
[Recording roadmap](recording-roadmap.md) says what is unverified and what was left out.

The GUI records.
The command line does not.
Linux needs GStreamer, see [Platforms](platforms.md#recording-on-linux).

## Start and stop

1. Open the main window of `ferroshot-gui`.
2. Choose what to record in **Capture mode**, the same setting that screenshots use.
3. Click **Record**.
4. Click **Stop** when you are done.

The countdown uses the delay of your screenshot settings (`delay_ms`), and **Cancel** calls it off.
With a delay of zero there is still a short pause while the window gets out of the way.
The main window is then minimized, and the settings and export windows close.

![The main window during a recording: the elapsed time and the Pause, Stop and Hide keys buttons above the preview area](assets/screenshots/main-recording.png)

Notices arrive as system notifications while a recording runs, so that they do not end up in the video.

You can control a running recording in these ways:

| Action | Window shortcut | Global shortcut | Tray menu |
| --- | --- | --- | --- |
| Start or stop | `Ctrl+R` | `Ctrl+Alt+R` | **Start or stop recording** |
| Pause or resume | `Ctrl+P` | `Ctrl+Alt+P` | **Pause or resume recording** |
| Show or hide pressed keys | `Ctrl+H` | `Ctrl+Alt+H` | |

Window shortcuts work while a Ferroshot window has the focus, and `Ctrl` means Command there on macOS.
Global shortcuts also work from other programs, except on Wayland.
You can change all of them in [`[keymap]`](settings.md#keymap) or in the settings window.

Paused time is left out of the video.
If you quit Ferroshot during a recording, it finishes the file first.

## What you can record

The **Capture mode** decides, whether you start with the button, a shortcut or the tray icon.

| Capture mode | What ends up in the video |
| --- | --- |
| Full screen | The same as **Current monitor**, because a video covers one monitor at most |
| Current monitor | The monitor under the pointer when the countdown ends, else the primary one |
| Active window | The window in front when the countdown ends |
| Window under cursor | The window under the pointer when the countdown ends |
| Rectangular region | A region you drag on the screen first |

To record another monitor, set a delay and move the pointer there during the countdown, or press `Ctrl+Alt+R` while the pointer is on it.
Where a single window cannot be recorded, **Record** is greyed out in the two window modes.

Each system has its own rules for regions and windows, listed in [Platforms](platforms.md#recording).
On Wayland the system dialog decides what is shared, see [Recording on Wayland](platforms.md#recording-on-wayland).

## Where files go

Recordings are saved to your Videos folder as `Recording_%Y%M%D_%H%m%S.mp4`.
The folder and the [file name template](features.md#file-name-template) are in the **Recording** tab of the settings.
Ferroshot never overwrites a file; it appends `-2`, `-3` and so on.

Frame rate is 30 or 60 frames per second.
The video is written in fragments, so a crash or power loss keeps what was recorded, apart from the last two or three seconds.
Ferroshot uses the hardware encoder of your graphics card.
If none works, it tells you and uses a software encoder, which costs much more processor time.

## Pointer and click effects

![The Recording tab of the settings: a preview of the pointer effects above the recording folder, frame rate, effects mode and file name](assets/screenshots/settings-recording.png)

| Setting | What you see or hear |
| --- | --- |
| **Highlight the pointer** | A coloured halo around the pointer, on by default, in yellow |
| **Highlight colour**, **opacity**, **radius** | The look of the halo; the opacity changes the halo only |
| **Animate clicks** | A ring that spreads from the pointer on each click, in its own colour |
| **Play a click sound** | A short tick on each click, at the volume you set |

The click sound is added to the recording only; you do not hear it from your speakers.

## Pressed keys

Turn on **Show pressed keys in the video** to draw the keys as keycaps.
It is off by default.

**Which keys** has two values:

- **Only shortcuts** (the default) shows keys pressed together with `Ctrl`, `Alt` or the Windows, Command or Super key, and keys that type no character, such as `Enter`, `Backspace`, the arrows and `F5`.
- **All keys** also shows everything you type.

You can set the position (six places along the top and bottom edges), the distance from the edge, the size, the style (dark, light or outline), the opacity and the display time.
The video shows at most five key combinations at once, newest on the right.
Characters that the built-in DejaVu Sans font lacks, such as Chinese or Japanese ones, appear as boxes.

### Privacy

Everyone who sees the video can read the keys you pressed, passwords included, if you choose **All keys**.
With **Only shortcuts**, plain typing is left out, including characters typed with AltGr or Option.
`Enter`, `Backspace` and the arrows still show.

- Press `Ctrl+Alt+H` (or `Ctrl+H` in the window) before you type a password, and again afterwards. Hidden keys are not drawn and not stored.
- Keys are never written to the application log.
- With a separate effects layer, the keys that passed the filter are stored on disk in the project file, see below.

## Audio

In the **Audio** group of the **Recording** tab, tick the devices to record and set the volume of each.
Devices can be microphones or the sound your computer plays (system audio).
No device is ticked by default, so a new installation records no sound.

| Setting | Effect |
| --- | --- |
| **Audio tracks**: **One mixed track** (default) | Everything in one track |
| **Audio tracks**: **One track per device** | A track for each device |
| **Put click sounds on their own track** | Clicks leave the other tracks; needs the click sound |

With one track per device and no click track, the clicks go on the first device's track.
Most video players play only the first audio track, so use the split settings only if you will edit the video.

If a device is unplugged, its audio becomes silence, you get a notice, and the recording goes on.
Only the first two channels of a device with more channels are recorded.

## Separate layer and export

The **Effects** setting decides how effects get into the video.

| Value | What happens |
| --- | --- |
| **Drawn into the video** (default) | The effects are part of the picture; the file is ready to share |
| **Separate layer, export later** | The video stays clean, and pointer, clicks and keys go into a project file |

With a separate layer you get two files side by side, such as `Demo.mp4` and `Demo.ferroshot-project`.
Keep them in the same folder with the same name, or the project cannot find its video.

After such a recording the **Export recording** window opens.
You can also open it later with **Export with effects…** (last recording) or **Open recording project…** (`Ctrl+O`, any project file).
The window shows a preview and the pointer and key settings; changes apply to this export only.

![The Export recording window: a preview with halo, click ring and the keys Ctrl and S above the effect settings, the Export and Close buttons at the bottom](assets/screenshots/export-recording.png)

**Export** writes `<name>_export.mp4` next to the recording and leaves the recording untouched.

The export can change how the halo, the ripples and the keys look and where they appear, and it can leave them out.
It cannot:

- change or remove click sounds, because they are part of the recorded audio. Put them on their own track if you want to be able to drop them later.
- add keys that were not stored. Keys are only stored while the key display is on and not hidden, and only those that pass the filter at recording time.
- be cancelled. Quitting Ferroshot waits for the export to finish.

The project file holds pointer positions, clicks and the keys that passed the filter.
Only your user can read it, and on Windows administrators of the computer cannot open it without taking ownership.
Delete it, or tick **Delete the project file after exporting**, when you no longer need it.
The box is off by default, and the file is deleted only after a successful export.

## Troubleshooting

| Problem | What to check |
| --- | --- |
| "Not supported on this system: this build has no GStreamer support for recording" | The Linux binary was built without the `gstreamer` feature, see [Development](development.md#recording-on-linux) |
| "The package … is missing" | Install the package the message names |
| `ferroshot-gui` does not start on Linux | Install the [GStreamer packages](platforms.md#recording-on-linux) |
| No clicks or keys on Wayland; the recording runs without them and a notice says so | See [Recording on Wayland](platforms.md#recording-on-wayland) |
| Permission denied on macOS | See [macOS permissions](platforms.md#recording-on-macos) |
| Wayland no longer asks which screen to share | Untick **Record the last picked screen without asking (Wayland)** in the **Video** group of the **Recording** tab |
| "The size of the recorded screen changed" | The resolution changed or the screen was turned; what was recorded until then is kept |
| "Audio device … was lost" | Reconnect it; it is used again from the next recording |
| Frames were dropped | The computer was too busy; try 30 frames per second |
| "No hardware encoder is available" | Update the graphics driver; on Linux see the [encoder packages](platforms.md#recording-on-linux) |
| The project cannot be opened | The video must lie next to the project file under the same name; a project from a newer Ferroshot needs an update |
