---
type: concept
title: "Stroke lifecycle: start, extend, commit"
description: "How a stroke moves from button press to committed vector data — including the stationary-click dot rule, point deduplication, zoom-invariant thickness, and the live preview ring."
tags: [strokes, drawing, interaction, state]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
sources:
  - repo://src/paint.rs#L50-L60
  - repo://src/paint.rs#L352-L410
  - repo://src/paint.rs#L468-L502
  - repo://src/paint.rs#L504-L538
---

# Stroke lifecycle: start, extend, commit

A `Stroke` is `{ points: Vec<[f32; 2]> (world space), color: [u8; 4]
(premultiplied RGBA), world_thickness: f32 }`. Strokes live in
`Canvas::strokes`; the in-progress one in `Canvas::current_stroke`.

## State machine

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Building: primary pointer press or drag on canvas
    Idle --> Erasing: secondary press or drag on canvas
    Building --> Building: pointer moves — append world point (deduped)
    Erasing --> Erasing: pointer moves — append world point (deduped)
    Building --> Idle: button released — commit stroke to `strokes`
    Erasing --> Idle: button released — commit (bg-colored) stroke
```

### Stationary-click dot rule

A stroke is started when the pointer is **hovering the canvas with the
primary button held** — *or* when egui reports `dragged_by(Primary)`. The
hover condition is load-bearing: egui only reports `dragged_by` after the
pointer has moved past its drag threshold, so a perfectly still click would
otherwise paint nothing. The same condition applies to the secondary button
(eraser).

## Extend semantics

While the matching button is held, each frame:

1. The current pointer position converts to world space:
   `(pos − pan) / zoom`.
2. It is appended **only if different from the last point** (deduplication —
   stationary pointers must not stack coincident points).
3. `has_unsaved_changes` is set.

On release, `current_stroke` is pushed into `strokes` and cleared.

## Zoom-invariant thickness

This is the key rendering invariant. When a stroke *starts*, Webpaint stores:

```rust
world_thickness = base_pen_size * multiplier / self.zoom
```

At *render* time it draws with:

```rust
thickness = world_thickness * self.zoom   // == multiplier * base at every zoom
```

So a stroke keeps its **screen-space** width no matter how much the user
zooms after drawing it — zooming in makes it higher-resolution, not thicker.

## Brush sizes

| `BrushSize` | multiplier | eraser multiplier | label |
|---|---|---|---|
| Small | 0.5 | 2.0 | S |
| **Medium** (default) | 1.0 | 4.0 | M |
| Large | 2.0 | 8.0 | L |
| ExtraLarge | 4.0 | 16.0 | XL |

`BASE_PEN_SIZE` is 8.0 px. The eraser multiplier is `multiplier * 4.0` and
the eraser paints with the **background color** (opaque fill), which is how
"erase" works without alpha compositing.

## Live preview ring

While the pointer is over the canvas, a ring of radius
`base_pen_size * size_mult / 2` is drawn at the (transformed) pointer
position: 30%-alpha fill in the active color (background for eraser) plus a
50%-white outline. It matches the render geometry exactly — including the
4× eraser — so the ring is a true size preview. See
[Coordinate model](coordinate-model.md) for why the position must be
untransformed-absolute.

## Persistence

Committed strokes serialize into the `CanvasState` JSON model (see
[Canvas](../modules/canvas.md#persistence-model)) as premultiplied RGBA byte
quads, preserving the original (possibly zoomed) stroke width.
