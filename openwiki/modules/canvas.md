---
type: reference
title: "Canvas module — src/paint.rs"
description: "The drawing domain: Canvas state, BrushSize, Stroke, the seven-stage render pipeline, toolbar, camera methods, JSON persistence model, and the test suite."
tags: [module, canvas, rendering, persistence, tests]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
sources:
  - repo://src/paint.rs#L50-L110
  - repo://src/paint.rs#L136-L258
  - repo://src/paint.rs#L306-L566
  - repo://src/tests.rs
---

# Canvas module — `src/paint.rs`

The pure-egui drawing domain. It has **no platform I/O** — file paths,
dialogs, and menus live in [web.rs](file-platform.md). Everything here
compiles identically on native and wasm.

## Key types

### `BrushSize`

```rust
pub enum BrushSize { Small, Medium, Large, ExtraLarge }
```

Methods: `multiplier()` (0.5 / 1.0 / 2.0 / 4.0), `eraser_multiplier()`
(×4 of the brush), `label()` ("S"/"M"/"L"/"XL"). Implements `FromStr` and
`Display` (by label) for persistence. `Medium` is the default.
`BASE_PEN_SIZE = 8.0` px.

### `Stroke`

`{ points: Vec<[f32; 2]> }` (world space), `color: [u8; 4]` (premultiplied
RGBA u8), `world_thickness: f32`. See
[Stroke lifecycle](../concepts/stroke-lifecycle.md).

### `Canvas`

Owned by `WebpaintApp`. Notable fields:

| Field | Purpose |
|---|---|
| `strokes`, `current_stroke` | committed + in-progress strokes |
| `pan: [f32;2]`, `zoom: f32`, `wheel_sign: f32` | camera + wheel direction |
| `current_color: egui::Color32`, `brush_size: BrushSize` | tool state |
| `background_color` | canvas bg (also the erase color) |
| `has_unsaved_changes: bool` | dirty flag for the close dialog |
| `last_mouse_pos: Option<Vec2>` | pointer tracking for preview (absolute coords) |
| `last_canvas_center: [f32;2]` | fallback zoom anchor |

### `CanvasState`

The JSON persistence model (versioned `version: 1`): `width`/`height`,
`background_color` (hex string), `zoom`, `pan`, `brush_size` (label string),
`strokes` (each with normalized `width`, RGBA ints, hex color).

## Methods

| Method | Role |
|---|---|
| `new()` | 1×1 canvas, magenta medium brush, black background, zoom 1.0, pan 0 |
| `clear_canvas()` | wipes strokes + camera, marks dirty |
| `zoom_around(factor, anchor)` | anchored zoom, clamped [0.25, 50.0] |
| `zoom_at_center(factor)` | convenience for the View menu |
| `serialize()` → `CanvasState` | snapshot for saving |
| `load_from_json(data)` | restore (falls back to defaults on parse failure) |
| `set_wheel_sign(f32)` | set by the app shell from `web::wheel_sign()` |
| `render_toolbar(ui)` | color row + brush buttons |
| `render(ui)` | the canvas frame |

## Render pipeline

`Canvas::render` (called from the shell) runs in this fixed order:

1. **Input capture** — `ui.allocate_painter(..., Mode::Always)` + `ui.input()`;
   pointer position via `interact_pointer_pos()` with hover fallback — never
   rect-relative ([Coordinate model](../concepts/coordinate-model.md)).
2. **Background** — full-rect `background_color`.
3. **Strokes** — each committed stroke as a rounded polyline,
   `world_thickness * zoom`, color as `Rgba::from_premultiplied`.
4. **Current stroke** — same, when building.
5. **Button handling** — primary → brush stroke start/extend; secondary →
   eraser (bg color, ×4 thickness); includes the stationary-click dot rule.
6. **Middle-button pan** — `pan += drag_delta`.
7. **Wheel/pinch zoom** — unit normalization + exponential scale +
   `wheel_sign` + anchor ([Zoom and pan](../concepts/zoom-pan.md)).
8. **Preview ring** — 30% fill + 50% white outline at the pointer, matching
   render geometry.
9. **HUD** — `{zoom:.2}x` bottom-right in 10px monospace.

### Toolbar layout

Top row: the six swatches (white, yellow, green, cyan, **magenta**
[selected], red, black) as 28×28 buttons, then a custom-RGBA picker row.
Second row: S/M/L/XL brush buttons, 44×24. A selected item gets a white
border + light fill.

## Persistence model

`CanvasState` is the wire format for `.json` canvas files:

```
version: 1 · width · height · background_color (hex) · zoom · pan
brush_size (label) · strokes[{ width, color[4] premult RGBA, color(hex), points }]
```

`serialize()` produces it; `load_from_json` restores strokes (decoding
premultiplied RGBA bytes and the normalized width) and the camera, and falls
back to the current state on any parse error. File paths and the dialog
machinery around these two methods live in `FileState` — see
[File & platform I/O](file-platform.md).

## Tests

`src/tests.rs` (5 tests, all platform-independent):

| Test | Covers |
|---|---|
| `test_serialize_deserialize` | full `CanvasState` roundtrip: version, background hex, camera, strokes |
| `test_brush_size_multipliers` | the multiplier/eraser/label table (0.5/1/2/4, ×4 eraser, S/M/L/XL) |
| `test_stroke_color_roundtrip` | `Rgba::from_premultiplied` → bytes → back, exact equality |
| `test_brush_size_deserialize` | `FromStr` for all labels + fallback to Medium on garbage |
| `test_load_from_json_fallback` | malformed JSON leaves the canvas unmodified |

Run with `cargo test`.

## Extension seams

- New brush size → add a `BrushSize` variant (multiplier, eraser = ×4,
  label) + a toolbar button; persistence picks it up via the label string.
- New HUD element → append a `ui.painter().text(...)` anchored to
  `clip_rect()` in step 9.
- Selection/transformation tools would need a second interaction state
  alongside `current_stroke` — the button-dispatch block (step 5) is the
  single place to extend.

## Related

- [App shell](app-shell.md) — who calls `render`/`render_toolbar` and in what order
- [File & platform I/O](file-platform.md) — the I/O around `serialize`/`load_from_json`
