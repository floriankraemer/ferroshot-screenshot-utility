# Recording roadmap

This page lists what screen recording does not do yet, why, and where to continue.

## State of testing

| System | What ran | What never ran |
| --- | --- | --- |
| Windows | On an RTX 5070 at 60 frames per second: one minute of a 2560 x 1440 desktop with system audio and drawn-in effects (3553 frames, none dropped, 0.10 % processor load), 25 seconds in layer mode with export (0.41 %), and 12 seconds of a region; halo and click ripple sit on the pointer, a beep comes 6 to 56 ms after its flash, playback delay included | Keycaps, click sound, windows, microphones, 4K, recordings longer than a minute, pause and resume, AMD and Intel encoders, the recording controls of the app itself |
| Linux X11 | A few seconds of a virtual screen (Xvfb) with the software encoder, in both effect modes, with export and a virtual PulseAudio device; the click sound is within 10 ms of the click | A real desktop, real audio devices, VA-API and NVENC, drawing effects on the graphics card |
| Linux Wayland | Nothing | Everything |
| macOS | Nothing, the code is only type-checked | Everything |

The speed target of 4K at 60 frames per second with under 10 % total processor load and under 1 % dropped frames is not measured yet.

Start here:

1. Run a one-minute 4K60 recording with two audio devices on each system and measure load, dropped frames and sync.
   On Windows use the [bench example](development.md#benchmark).
2. Check every effect in the resulting video, both drawn into the video and exported from a separate layer.

## Left out

| Feature | Why | Where to continue |
| --- | --- | --- |
| Webcam overlay | A second capture source with its own device choice, layout and sync | `ferroshot-record/src/effects` for placement, one capture path per `sys` backend |
| GIF output | A different encoder with a palette and no audio | A step after export, on a finished MP4 |
| Trimming | Needs a timeline editor | The export path (`sys/*/export.rs`) already decodes and re-encodes |
| HEVC and AV1 | H.264 plays everywhere, others would need per-system codec probing | Encoder setup in `sys/*` and the MP4 writer in `ferroshot-record/src/mp4` |
| Recording from the command line | The GUI came first | `ferroshot-cli` on top of `RecorderBackend` |
| Full screen over several monitors | A capture item is one monitor or one window | Compose several captures in each `sys` backend |
| Single window on X11 | The XShm grab reads the whole root window | `sys/linux/engine/x11_capture.rs` |
| Cancelling an export | The recorder contract has no cancel call | `RecorderBackend::export` and `ferroshot-app/src/recording.rs` |
| Opening a project file from the file manager | No file association is registered | Packaging files in `assets/` and the GUI command line |

Layers inside the video file are ruled out, not postponed.
H.264 has no transparency, few players show a second video track, and MP4 subtitle tracks cannot carry keycaps.

## Limits that could be lifted

| Limit | System | Idea |
| --- | --- | --- |
| At most five key combinations on screen | all | `MAX_CHIPS` in `effects/keys.rs` |
| Characters outside DejaVu Sans appear as boxes | all | Font fallback in `effects/keycaps.rs` |
| Only two channels of a device are recorded | all | Downmix in `audio/resample.rs` |
| No low-pass filter when resampling devices faster than 48 kHz | all | `audio/resample.rs` |
| Click sounds cannot be changed on export | all | Store clicks only in layer mode and mix at export, which re-encodes audio |
| Project and video must share folder and name | all | Store a relative video name in the project header |
| Countdown shares the screenshot delay | all | A separate `[recording]` setting |
| A region must lie on one monitor, at least 64 x 64 pixels | Windows | Capture several monitors and compose them |
| Export needs GPU video decoding | Windows | A software decoding path |
| Yellow capture border stays on Windows 10 | Windows | Windows offers no way to remove it there |
| A region over two displays records only the larger part | macOS | Compose two streams |
| Only the first keyboard layout group gives key labels | Linux X11 | Follow XKB group changes |
| Key labels come from the system layout, not the compositor's | Wayland | No protocol offers the active layout |
| Devices plugged in during a recording are ignored for clicks and keys | Wayland | Watch `/dev/input` |
| Clicks and keys need the `input` group | Wayland | A small privileged helper that forwards only what the filter allows |
| No global shortcuts | Wayland | The GlobalShortcuts portal |
| An unchanged screen is still encoded at the full frame rate | Wayland | Skip repeated PipeWire buffers, as the X11 path skips unchanged pictures |
| A changed screen resolution ends the recording | Linux | Scale full-screen frames too, at the cost of a copy to system memory |
| The delay of `fdkaacenc` is taken from its documentation, not measured | Linux | The test in `sys/linux/engine/codecs.rs` checks it on a machine that has only this encoder |
