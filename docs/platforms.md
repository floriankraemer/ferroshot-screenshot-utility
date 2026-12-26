# Platforms

Ferroshot captures through a different mechanism on each system.
This page lists what each one can and cannot do.

| | Linux X11 | Linux Wayland | Windows | macOS |
| --- | --- | --- | --- | --- |
| Full screen | yes | yes | yes | yes |
| Current monitor | yes | no, see below | yes | yes |
| Active window | yes | no | yes | yes |
| Window under cursor | yes | no | yes | yes |
| Region | yes | yes | yes | yes |
| Pointer in capture | yes | no | yes | yes |
| Mechanism | x11rb (RandR, XFixes) | xdg-desktop-portal | xcap | xcap |
| Release artifacts | tar.gz, .deb, AppImage | same binaries | msi, zip | dmg (Apple Silicon) |

## Recording

The Windows recorder has run on one machine with an NVIDIA card.
Recording on Linux and macOS is experimental: the Linux recorder has only run on a virtual screen, and the macOS one has never been run.
The table shows what the code is built to do.

| | Linux X11 | Linux Wayland | Windows | macOS |
| --- | --- | --- | --- | --- |
| Monitor | yes | chosen in the system dialog | yes | yes |
| Region | yes | crops the chosen screen | on one monitor | on one display |
| Active window, window under cursor | no | chosen in the system dialog | yes | yes |
| Halo | yes | yes, if the desktop reports the pointer | yes | yes |
| Clicks and keys | yes | opt-in only | yes | yes, keys need a permission |
| Global shortcuts | yes | no | yes | yes |
| Mechanism | XShm, GStreamer | ScreenCast portal, PipeWire, GStreamer | Windows Graphics Capture, Media Foundation, WASAPI | ScreenCaptureKit, AVAssetWriter |

### Recording on Linux

Recording needs a binary built with the `gstreamer` feature, which the Linux release builds are.
Such a binary links against GStreamer and PipeWire, so install them.
Without the GStreamer and PipeWire libraries `ferroshot-gui` does not start, not even for screenshots.
The `.deb` installs what it needs; for the AppImage and the `.tar.gz` install the packages yourself.
On Debian and Ubuntu:

```
sudo apt install gstreamer1.0-plugins-base gstreamer1.0-plugins-good \
    gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly gstreamer1.0-libav \
    gstreamer1.0-gl gstreamer1.0-pipewire gstreamer1.0-pulseaudio libxkbcommon0
```

Ferroshot tries the hardware encoders first (VA-API, NVENC) and then the software ones (x264, OpenH264).
`libxkbcommon` is needed for showing keys.

On X11 the whole screen is grabbed into main memory once per frame, and a single window cannot be recorded.

### Recording on Wayland

The desktop's **screen sharing** dialog picks what is recorded.
A region is cut out of whatever you pick there, so pick the screen you drew it on.
The dialog remembers your choice.
To be asked again, open the settings, **Recording**, and untick **Record the last picked screen without asking (Wayland)**.
A window that is resized during a recording is scaled into the size it had at the start.

Wayland has no global shortcuts, so stop a recording from the tray icon or from the minimized window.
You may have to open the window again from the task bar.

#### Clicks and keys need an opt-in

Wayland does not tell programs which keys you press or when you click.
Without extra access, the halo still follows the pointer, but there is no click animation, no click sound and no keycaps.

The only other way is to read the input devices of the computer directly, in the folder `/dev/input`.
Understand what that means before you allow it:

- To get that access you add your user account to the system group `input`.
- The access is for your **account**, not for Ferroshot alone.
- From then on, any program you run can record every key you press in any window, passwords included, without asking you.
  This also works while Ferroshot is closed.

A malicious or compromised program could use this to steal your passwords.
If you are not sure, leave it off.

To turn it on:

1. Run `sudo usermod -aG input "$USER"`.
2. Log out and log in again.
3. In Ferroshot, open the settings, **Recording**, and tick **Read input devices directly (Wayland)**.
   The box stays greyed out until your account can read the devices.

To undo it, run `sudo gpasswd -d "$USER" input`, log out and log in, and untick the box.

Ferroshot opens keyboards only while the key display is on.
With the box unticked, the recording runs without clicks and keys, and a notice says so.
Keycap labels follow the system keyboard layout, which may differ from the layout your desktop uses.
A keyboard or mouse plugged in during a recording is not noticed.

### Recording on Windows

- A region must lie on one monitor and be at least 64 x 64 pixels.
- A window that is resized during a recording is scaled into the size it had at the start.
- Windows 10 draws a yellow border around what is captured.
- Keys and clicks in windows of programs that run as administrator are not seen.
- HDR screens may look washed out, and protected content, such as some video players, appears black.
- Export needs a graphics card that can decode video.

### Recording on macOS

Recording needs macOS 13 or newer on Apple Silicon.
Allow these under System Settings, Privacy & Security, then restart Ferroshot:

| Permission | When it is needed |
| --- | --- |
| Screen Recording | Always |
| Microphone | Only when a microphone is ticked |
| Input Monitoring | Only when pressed keys are shown |

Without Input Monitoring, the recording runs without keys, and a notice says so.
macOS hides keys from all programs while you type into a password field (secure input), so they do not show.
A region that spans two displays records the display that holds most of it.
If the area is larger than the hardware H.264 encoder supports, Ferroshot uses the software encoder.

## Linux

Ferroshot reads `WAYLAND_DISPLAY`, `XDG_SESSION_TYPE` and `DISPLAY`.
Wayland wins whenever it runs, because under XWayland an X11 grab sees only X clients.

### X11

Windows come from the EWMH properties `_NET_CLIENT_LIST_STACKING` and `_NET_ACTIVE_WINDOW`.
A window manager that does not set them makes the window modes fail with "not supported".

### Wayland

The compositor hides windows, monitors and the pointer from applications.
The only portable way is the Screenshot request of `xdg-desktop-portal`, so Ferroshot asks for one picture of the whole desktop and crops it.
The consequences:

- The window modes fail, because the portal gives no window list.
- The portal does not enumerate monitors, so the layout is one monitor at scale 1.
  The current-monitor mode has no pointer to pick a monitor with; use the region mode.
- The pointer is never part of the picture.
- The compositor may ask for permission on the first capture.
  Declining ends in "Permission denied".
- A portal backend for your desktop must be installed (`xdg-desktop-portal-gnome`, `-kde`, `-wlr` and so on).
  Without one the capture fails with "not supported".

### Global shortcuts on Wayland

Applications cannot grab keys globally on Wayland.
Bind a key in your desktop environment to the command line instead, for example `ferroshot -f` for the whole desktop.
The GUI registers them on X11, Windows and macOS.

### Clipboard

The CLI keeps the clipboard content in its own process on Linux.
It stays running for up to 30 seconds, or until another program takes the clipboard over.

## Windows

The GUI process is per-monitor DPI aware, so coordinates are physical pixels.
The release is a zip with `ferroshot-gui.exe` and `ferroshot.exe`.
The binaries are not code-signed, so SmartScreen may warn on first start.

## macOS

The release is an unsigned dmg for Apple Silicon and needs macOS 13 or newer.
Intel Macs are not supported.

### Screen Recording permission

macOS refuses screen capture until the user allows it.

1. Start Ferroshot and take a capture.
   The first attempt fails with "Permission denied".
2. Open System Settings, Privacy & Security, Screen Recording.
3. Switch Ferroshot on.
4. Quit Ferroshot and start it again.
   macOS applies the permission only to processes that start afterwards.

The command line needs the permission for the terminal program that runs it.

### Unsigned dmg

There is no Apple Developer account behind the release yet, so Gatekeeper refuses to open the app.
Copy `ferroshot.app` to `/Applications`, then remove the quarantine flag:

```
xattr -cr /Applications/ferroshot.app
```

Right-click the app and choosing Open works as well.
Re-grant the Screen Recording permission after you replace the app with a new version.
