# Settings

Settings are stored in `settings.toml` in the config folder of the operating system:

| System | Path |
| --- | --- |
| Linux | `$XDG_CONFIG_HOME/ferroshot/settings.toml`, or `~/.config/ferroshot/settings.toml` |
| Windows | `%APPDATA%\ferroshot\settings.toml` |
| macOS | `~/Library/Application Support/ferroshot/settings.toml` |

A missing file means defaults.
A key that is missing, has the wrong type, or is out of range falls back to its default without discarding the other keys.
A file that is not valid TOML is ignored as a whole.
Numbers are clamped into their range.

Most values can be changed in the settings window; the file can also be edited by hand.
The command line reads the same file.

## Keys

| Key | Default | Meaning |
| --- | --- | --- |
| `save_dir` | `Pictures/Screenshots` if it exists, else `Pictures`, else the home folder | Where captures are saved. Created on save |
| `filename_template` | `"Screenshot_%Y%M%D_%H%m%S"` | See [file name template](features.md#file-name-template). An empty value restores the default |
| `format` | `"png"` | `"png"`, `"jpeg"`, `"webp"` or `"bmp"` |
| `quality` | `90` | 1 to 100, for JPEG and WebP |
| `after_capture` | `"open_editor"` | `"open_editor"`, `"save"`, `"copy_to_clipboard"` or `"save_and_copy"` |
| `default_mode` | `"FullScreen"` | Mode used when none is given |
| `delay_ms` | `0` | 0 to 60000 |
| `include_pointer` | `false` | Draw the mouse pointer into the capture |
| `include_decorations` | `true` | Keep window title bars and borders in window captures |
| `include_shadow` | `false` | Reserved, has no effect yet |
| `theme` | `"dark"` | `"system"` or a theme id such as `"dark"`, `"light"` or `"nord-dark"`; see [Themes](themes.md) |
| `language` | `"system"` | `"system"`, `"en"`, `"de"`, `"es"`, `"fr"`, `"uk"`, `"pl"`, `"zh-CN"` or `"ja"` |

`system` follows the operating system locale and uses English when that language has no catalog.

## Recording

The `[recording]` table and its sub-tables hold the settings of [screen recording](recording.md).
The rules above apply to every key inside them, so one bad value does not reset the table.
Sizes in pixels are for a monitor at scale 1 and grow with the scale of the recorded monitor.
Colours are written as `"#RRGGBB"`.

### `[recording]`

| Key | Default | Meaning |
| --- | --- | --- |
| `save_dir` | Videos folder, else the home folder | Where recordings are saved |
| `filename_template` | `"Recording_%Y%M%D_%H%m%S"` | See [file name template](features.md#file-name-template). An empty value restores the default |
| `fps` | `60` | 30 or 60. A value up to 45 becomes 30, a higher one 60 |
| `effects_mode` | `"burned_in"` | `"burned_in"` draws effects into the video, `"separate_layer"` stores them in a project file |
| `wayland_input_access` | `false` | Read clicks and keys from `/dev/input` on Wayland. Read the [risk](platforms.md#recording-on-wayland) first |
| `wayland_remember_screen` | `true` | Record the screen or window picked last on Wayland. `false` shows the screen sharing dialog for every recording |

The countdown before a recording uses the top-level `delay_ms`.

### `[recording.cursor]`

| Key | Default | Range | Meaning |
| --- | --- | --- | --- |
| `highlight` | `true` | | Halo around the pointer |
| `colour` | `"#FFD400"` | | Halo colour |
| `opacity` | `40` | 0 to 100 percent | Halo only |
| `radius` | `28` | 8 to 200 pixels | Halo size |
| `click_animation` | `true` | | Ring on each click |
| `click_colour` | `"#FF8C00"` | | Ring colour |
| `click_sound` | `false` | | Add a tick to the audio on each click |
| `click_volume` | `60` | 0 to 100 percent | Volume of the tick |

### `[recording.keys]`

| Key | Default | Range or values | Meaning |
| --- | --- | --- | --- |
| `show` | `false` | | Draw pressed keys |
| `filter` | `"shortcuts_only"` | `"shortcuts_only"`, `"all"` | Which keys are shown |
| `anchor` | `"bottom_centre"` | `"top_left"`, `"top_centre"`, `"top_right"`, `"bottom_left"`, `"bottom_centre"`, `"bottom_right"` | Position |
| `margin` | `32` | 0 to 1000 pixels | Distance from the edges |
| `size` | `40` | 16 to 200 pixels | Keycap height |
| `style` | `"dark"` | `"dark"`, `"light"`, `"outline"` | Look of the keycaps |
| `opacity` | `90` | 10 to 100 percent | |
| `display_ms` | `1500` | 200 to 10000 | How long a key stays |

### `[recording.audio]`

| Key | Default | Meaning |
| --- | --- | --- |
| `devices` | `[]` | Devices to record. Each entry has `id` (as Ferroshot reports it) and `volume` (0 to 100, default 100). Entries without an id and repeated ids are dropped |
| `track_layout` | `"mixed"` | `"mixed"` for one track, `"per_device"` for one per device |
| `separate_click_track` | `false` | Put the click sounds on their own track |

Pick devices in the settings window, because the ids depend on the system.

```toml
[recording]
fps = 30

[recording.keys]
show = true
anchor = "top_right"

[recording.audio]
devices = [{ id = "system", volume = 80 }]
```

The id `system` is the system audio on macOS; other systems use their own ids.

## Keymap

The `[keymap]` table maps a command id to a shortcut text.
The ids and defaults are listed under [Shortcuts](features.md#shortcuts).

```toml
[keymap]
save = "ctrl+shift+s"
quit = ""
```

Modifiers are `ctrl` (Command on macOS), `shift` and `alt`, joined with `+`.
A text that cannot be read is logged and leaves that command without a binding.
