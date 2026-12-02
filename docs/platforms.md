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
| Release artifacts | tar.gz, .deb, AppImage | same binaries | zip | dmg (Apple Silicon) |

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

The release is an unsigned dmg for Apple Silicon.
There is no Intel build.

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
