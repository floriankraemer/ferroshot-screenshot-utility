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
