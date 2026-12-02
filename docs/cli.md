# Command line

`ferroshot` is the console front end.
It has no window: every run captures once, delivers the result and exits.
The flags follow the Spectacle man page.

```
ferroshot -f                         # save the whole desktop with the settings' name template
ferroshot -r 100,50,800x600 -o a.png
ferroshot -a -c                      # active window to the clipboard only
ferroshot -f -o - > shot.png         # PNG on stdout
```

## Capture mode

Only one of these may be given.
Without any, the `default_mode` of `settings.toml` applies.

| Flag | Meaning |
| --- | --- |
| `-f`, `--fullscreen` | The whole desktop |
| `-m`, `--current` | The monitor under the pointer |
| `-a`, `--activewindow` | The active window |
| `-u`, `--windowundercursor` | The window under the pointer |
| `-t`, `--transientonly` | Accepted; behaves like `-u` |
| `-r`, `--region X,Y,WxH` | A rectangle in desktop pixels. Use `--region=-800,0,400x300` for a negative X. Without a value it fails, because there is no interactive selection |
| `--monitor ID` | The monitor with this id from `--list-monitors` |

## Capture options

| Flag | Meaning |
| --- | --- |
| `-d`, `--delay MS` | Wait before capturing, 0 to 60000. Defaults to `delay_ms` of the settings |
| `-w`, `--onclick` | Wait for Enter on stdin first, before the delay. Fails when stdin ends |
| `-p`, `--pointer` | Include the pointer |
| `-e`, `--no-decoration` | Leave out window decorations |
| `-s`, `--no-shadow` | Leave out the window shadow |

Pointer, decorations and shadow otherwise follow the settings.

## Output

| Flag | Meaning |
| --- | --- |
| (none) | Save to `save_dir` as `filename_template` plus the `format` of the settings, add `-2`, `-3`... instead of replacing a file, and print the path to stdout |
| `-o`, `--output FILE` | Save to FILE. The format comes from the extension (`png`, `jpg`, `jpeg`, `webp`, `bmp`). The folder must exist. This is the only way to replace a file. Nothing is printed |
| `-o -` | Write a PNG to stdout |
| `-c`, `--copy-image` | Copy the image to the clipboard. Without `-o` no file is written |
| `-C`, `--copy-path` | Copy the absolute path of the saved file. Not possible with `-o -`. Excludes `-c` |

On Linux the clipboard content lives in the `ferroshot` process, so it stays running for up to 30 seconds or until another program takes the clipboard over.

## Monitors

`-l`, `--list-monitors` prints one tab separated row per monitor: id, name, geometry (`WxH+X+Y`), scale, primary.
`--json` prints the same as a JSON array of `{id, name, rect: {x, y, w, h}, scale, primary}`.

## Accepted for compatibility

`-b`/`--background` (always the case), `-n`/`--nonotify` and `-i`/`--new-instance` do nothing.
`-h`/`--help` and `-V`/`--version` behave as usual.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success |
| 2 | Usage error: bad flag or value, unusable `--output`, unknown `--monitor`, stdin closed during `--onclick` |
| 3 | The capture failed |
| 4 | The OS denied access or the platform cannot capture |
| 5 | Writing the file, stdout or the clipboard failed |

Errors go to stderr as `ferroshot: <message>`.
