# Themes

A theme is a TOML file with a name, a base and a palette of twelve colours.
Choose one in the settings window or with `theme = "<id>"` in [settings.toml](settings.md).
`system` follows the light or dark mode of the operating system and uses `dark` or `light`.
An unknown id falls back to `dark`.

## Built-in themes

| Id | Base |
| --- | --- |
| `dark` (default) | dark |
| `light` | light |
| `nord-dark` | dark |
| `nord-light` | light |
| `solarized-dark` | dark |
| `solarized-light` | light |
| `dracula` | dark |
| `gruvbox-dark` | dark |
| `gruvbox-light` | light |
| `high-contrast` | dark |
| `vscode-dark` | dark |
| `vscode-light` | light |
| `one-dark` | dark |
| `one-light` | light |
| `github-dark` | dark |
| `github-light` | light |
| `monokai` | dark |
| `tokyo-night` | dark |
| `catppuccin-mocha` | dark |
| `catppuccin-latte` | light |
| `night-owl` | dark |
| `cobalt2` | dark |
| `synthwave-84` | dark |
| `palenight` | dark |
| `ayu-mirage` | dark |
| `rose-pine` | dark |
| `rose-pine-dawn` | light |
| `everforest-dark` | dark |
| `kanagawa` | dark |

They are embedded in the binary from `crates/ferroshot-gui/themes/`.

## Format

```toml
name = "Dark"            # shown in the settings window
base = "dark"            # "dark" or "light": the egui visuals the palette is laid over
bg = "#1B1D23"           # text fields and the darkest surface
panel = "#23262E"        # panels and dialogs
panel_hi = "#2D313B"     # buttons, hovered rows, group box borders
border = "#3A3F4B"       # window border, hovered buttons
text = "#D8DEE9"
dim = "#8A93A6"          # secondary text
accent = "#38BDF8"       # links, focus and primary buttons
error = "#F87171"
faint = "#20232A"        # striped rows
separator = "#2F333D"    # thin lines
selection_bg = "#2B4C63" # selected rows
selection_text = "#F1F5F9"
```

Colours are `#RRGGBB`.
A malformed colour makes the whole theme invalid.

Loading themes from the config folder is Planned.
To add a built-in theme today, put a file into `crates/ferroshot-gui/themes/` and list it in `BUILTIN` in `crates/ferroshot-gui/src/theme.rs`.
A test fails when a file is not listed.
