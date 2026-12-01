---
type: reference
title: "Next branch plan — theming & .env config"
description: "Planned architecture for the next branch: WASM CSS theming bridge, .env-driven ProgramConfig across native and wasm32, and making the hardcoded default background color configurable."
tags: [roadmap, next-branch, theming, css, env, config, wasm]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T06:00:00-06:00"
sources:
  - repo://next-branch.md
  - repo://src/paint.rs
  - repo://src/web.rs
  - repo://src/main.rs
---

# Next branch plan — theming & `.env` config

> **Status:** Planned in `next-branch.md` — **not yet implemented** in `src/`.

The next branch targets three connected capabilities:

1. **CSS support & frontend theming for WASM** — aligning the embedded egui
   canvas with the host page's theme.
2. **`.env`-driven program configuration** — configurable defaults and behavior
   flags across both native and `wasm32` builds.
3. **Configurable default background color** — replacing the hardcoded black
   canvas background with a configurable default.

## Baseline audit (current v0.4.5 code)

- **Default background color (`egui::Color32::BLACK`)** is **not stubbed** — it
  is hardcoded in `Canvas::new()` (`src/paint.rs`) alongside
  `current_color: [1.0, 0.0, 1.0, 1.0]` (magenta).
- `self.background_color` is consumed in three places inside `Canvas::render()`:
  1. Canvas frame fill (`egui::Frame::canvas(ui.style()).fill(self.background_color)`).
  2. Eraser stroke color (right-click / secondary-button erasing paints with
     `self.background_color`).
  3. Eraser pen preview (`self.background_color.linear_multiply(0.3)`).
- Saved `.json` files serialize and restore `background_color` via
  `CanvasState` (`serialize_canvas()` / `load_from_json()`), so loaded files
  already override the default.
- **Other hardcoded defaults:** `BrushSize::Medium` (`1.0x` brush, `4.0x`
  eraser, `"M"`), `BASE_PEN_SIZE = 8.0`, and `WebpaintApp::default()` as the
  single construction site for both native (`eframe::run_native`) and WASM
  (`web::start_web` mounting `#the_canvas_id`).

## Planned architecture

### A) CSS support & frontend theming (WASM)

Because egui renders inside `<canvas id="the_canvas_id">`, CSS cannot style
internal egui widgets directly. The plan bridges two layers:

1. **Host page / wrapper CSS** — style `#the_canvas_id` and its container
   (background, borders, responsive sizing, dark/light host surfaces, and CSS
   custom properties).
2. **Runtime CSS token bridge (`wasm32`)** — read CSS custom properties from
   `#the_canvas_id` via `web_sys::Window::get_computed_style` at startup (or on
   theme change) and apply them to egui visuals (`ctx.set_visuals(...)`) and
   `Canvas` defaults:
   - `--webpaint-canvas-bg` → overrides `canvas.background_color`
   - `--webpaint-egui-theme` (`light` / `dark`) → switches `egui::Visuals`

### B) `.env` configuration (`ProgramConfig`)

Because `std::env::var` does not read a host `.env` file inside `wasm32`
browsers, configuration is centralized in a typed `ProgramConfig` struct loaded
via compile-time `option_env!` (with `dotenvy` optional on native):

- `default_brush: BrushSize` (`S` / `M` / `L` / `XL`)
- `default_background_color: egui::Color32` (hex `#RRGGBB` / `#RRGGBBAA`,
  fallback `Color32::BLACK`)
- `eraser_scale: f32` (default `4.0`)
- `enable_double_click_reset: bool` (default `true`)

`Canvas::from_config(&ProgramConfig)` and `WebpaintApp::with_config(...)`
wire the config into both native and WASM entrypoints while keeping
`Default` intact.

### C) Rollout sequence

1. Add `src/config.rs` (`ProgramConfig`, `parse_brush_size`, `parse_hex_color`,
   `load_program_config`, and unit tests).
2. Wire `Canvas::from_config` and `WebpaintApp::with_config` in `paint.rs`,
   `main.rs`, and `web.rs`.
3. Add the `wasm32` CSS custom-property bridge in `web.rs` and host `index.html`.
4. Add `.env.example` and update build/deploy documentation.

## Design decisions & open options

### Settled

- **Env var naming:** standardize on `WEBPAINT_*` (`WEBPAINT_DEFAULT_BRUSH`,
  `WEBPAINT_DEFAULT_BG_COLOR`, `WEBPAINT_ERASER_SCALE`,
  `WEBPAINT_DOUBLE_CLICK_RESET`).
- **Config precedence (WASM):** **CSS custom properties (`--webpaint-*`) >
  compile-time `.env` > in-code default** (`Color32::BLACK`,
  `BrushSize::Medium`).

### Open: CSS & 8-digit hex color parsing

The draft `parse_hex_color` used `Color32::from_rgba_premultiplied` for
`#RRGGBBAA`, which assumes premultiplied bytes rather than CSS's straight
alpha. Three options for the `next` branch:

1. **Hex-only with straight alpha (minimal, zero deps):** fix `#RRGGBBAA` to
   `Color32::from_rgba_unmultiplied` (plus `#RGB` / `#RRGGBB`), and document
   that `--webpaint-canvas-bg` expects hex.
2. **Hex + `rgb(...)` / `rgba(...)` (zero deps, browser-friendly):** since
   `window.get_computed_style` often normalizes CSS colors to `rgb(r, g, b)` or
   `rgba(r, g, b, a)`, parse both hex (`from_rgba_unmultiplied`) and
   `rgb()`/`rgba()`.
3. **Full CSS color parser crate (e.g. `csscolorparser` or `ecolor`):**
   supports hex, `rgb()`, `hsl()`, and CSS named colors, at the cost of a small
   dependency.

## Related

- [App shell (`src/main.rs`)](../modules/app-shell.md) — `WebpaintApp::default()` construction site
- [Canvas (`src/paint.rs`)](../modules/canvas.md) — `Canvas::new()`, `background_color`, and `BrushSize`
- [Build & deploy](build-deploy.md) — `index.html`, `dist/`, and release checklist
