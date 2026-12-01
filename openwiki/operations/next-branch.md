---
type: reference
title: "Theming & .env configuration (v0.5.0)"
description: "Implemented v0.5.0 configuration and theming reference: compile-time .env flags (WEBPAINT_*), ProgramConfig, and the WASM CSS custom-property bridge (--webpaint-* and Catppuccin fallbacks)."
tags: [config, env, theming, css, wasm, flags]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T17:15:00-06:00"
sources:
  - repo://src/config.rs
  - repo://src/paint.rs
  - repo://src/web.rs
  - repo://src/main.rs
  - repo://test.css
  - repo://index.html
---

# Theming & `.env` configuration (v0.5.0)

> **Status:** Implemented in **v0.5.0** across `src/config.rs`, `src/paint.rs`,
> `src/web.rs`, `src/main.rs`, `index.html`, and `test.css`.

**Precedence (WASM):** **CSS custom properties (`--webpaint-*` / Catppuccin
tokens) > compile-time `.env` (`WEBPAINT_*`) > in-code defaults**.

## Compile-time `.env` flags (`src/config.rs`)

Read at compile time via `option_env!` in `load_program_config()` so both
native and `wasm32` targets pick them up consistently. Boolean flags accept
`1`, `true`, `yes`, or `on` (case-insensitive).

| Variable | Type / Values | Default | Effect |
|---|---|---|---|
| `WEBPAINT_DEFAULT_BRUSH` | `small`/`s`, `medium`/`m`, `large`/`l`, `extra_large`/`extra-large`/`xl` | `Medium` | Initial `Canvas::brush_size` |
| `WEBPAINT_DEFAULT_BG_COLOR` | `#RGB`, `#RRGGBB`, `#RRGGBBAA`, `rgb(...)`, `rgba(...)` | `#000000` (Black) | Initial `Canvas::background_color` (overridden by CSS on WASM and by loaded `.json` files) |
| `WEBPAINT_ERASER_SCALE` | Positive `f32` | `4.0` | Configured eraser multiplier in `ProgramConfig` |
| `WEBPAINT_DOUBLE_CLICK_RESET` | Boolean (`1`/`true`/`yes`/`on`) | `true` | Enables/disables double-click view reset in `ProgramConfig` |
| `WEBPAINT_HIDE_FILE_MENU` | Boolean (`1`/`true`/`yes`/`on`) | `false` | Hides the `File` menu (`New`, `Open...`, `Save As...`, `Close`) from the top menu bar |
| `WEBPAINT_HIDE_COLOR_PICKER` | Boolean (`1`/`true`/`yes`/`on`) | `false` | Hides the inline `color_edit_button_rgba_unmultiplied` swatch |
| `WEBPAINT_PRESET_COLORS` | Comma-separated list of color names (`red`, `yellow`, `blue`, `green`, `magenta`, `cyan`, `orange`, `white`, `black`) or CSS hex/`rgb()`/`rgba()` values | Default 9-color palette | Replaces the toolbar color palette and sets the initial pen color to the first preset |
| `WEBPAINT_HIDE_SIZE_SELECTION` | Boolean (`1`/`true`/`yes`/`on`) | `false` | Hides the `Sizes:` brush-size buttons from the toolbar |

### Example: minimal 3-color embedded build

```sh
WEBPAINT_HIDE_FILE_MENU=true \
WEBPAINT_HIDE_COLOR_PICKER=true \
WEBPAINT_PRESET_COLORS="red,yellow,blue" \
WEBPAINT_HIDE_SIZE_SELECTION=true \
trunk build
```

## Runtime CSS theming bridge (WASM, `src/web.rs`)

On the first frame, `WebpaintApp::ui()` calls
`web::apply_frontend_css_theme(ui.ctx(), &mut self.canvas)`, which reads
computed CSS custom properties from `#the_canvas_id` via
`window.get_computed_style()` (inheriting `:root` tokens from `test.css` or any
host stylesheet).

Colors are parsed with `config::parse_css_color()` (supports `#RGB`, `#RRGGBB`,
straight-alpha `#RRGGBBAA` via `Color32::from_rgba_unmultiplied`, and
`rgb(...)` / `rgba(...)`).

| Primary CSS variable | Fallback chain | Target in egui / `Canvas` |
|---|---|---|
| `--webpaint-canvas-bg` | `--mantle` → `--crust` → non-transparent `background-color` | `canvas.background_color` (frame fill, eraser stroke, eraser preview) |
| `--webpaint-egui-theme` | `dark` / `light` | Base `egui::Visuals` (`Visuals::dark()` or `Visuals::light()`) |
| `--webpaint-menu-bg` | `--crust` | `visuals.panel_fill`, `window_fill`, `extreme_bg_color` |
| `--webpaint-text-color` | `--text` | `override_text_color` + `fg_stroke.color` for all widget states |
| `--webpaint-button-bg` | `--surface0` | `widgets.inactive.weak_bg_fill`, `widgets.inactive.bg_fill`, `widgets.noninteractive.bg_fill` |
| `--webpaint-button-hover-bg` | `--surface1` | `widgets.hovered.weak_bg_fill`, `widgets.hovered.bg_fill` |
| `--webpaint-button-active-bg` | `--surface2` | `widgets.active.weak_bg_fill`, `widgets.active.bg_fill` |
| `--webpaint-accent` | `--blue` → `--mauve` | `visuals.selection.bg_fill` (35% alpha) and `visuals.selection.stroke.color` |

## Related

- [App shell (`src/main.rs`)](../modules/app-shell.md) — `WebpaintApp::with_config` and first-frame theme application
- [Canvas (`src/paint.rs`)](../modules/canvas.md) — `Canvas::from_config` and toolbar rendering
- [Build & deploy](build-deploy.md) — `index.html`, `test.css`, `dist/`, and release checklist
