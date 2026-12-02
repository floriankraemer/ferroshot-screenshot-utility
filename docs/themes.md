# Themes

A theme is a TOML file with a base and a palette of seven colours.
Choose one with `theme = "<id>"` in [settings.toml](settings.md).
An unknown id falls back to `dark`.

## Built-in themes

| Id | Base |
| --- | --- |
| `dark` (default) | dark |
| `light` | light |

They are embedded in the binary from `crates/ferroshot-gui/themes/`.

## Format

```toml
base = "dark"        # "dark" or "light": the egui visuals the palette is laid over
bg = "#1B1D23"       # window background and text fields
panel = "#23262E"    # panels and dialogs
border = "#3A3F4B"
text = "#D8DEE9"
dim = "#8A93A6"      # secondary text
accent = "#38BDF8"   # selection and links
error = "#F87171"
```

Colours are `#RRGGBB`.
A malformed colour makes the whole theme invalid.

Loading themes from the config folder is Planned.
To add a built-in theme today, put a file into `crates/ferroshot-gui/themes/` and list it in `BUILTIN` in `crates/ferroshot-gui/src/theme.rs`.
