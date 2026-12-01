---
type: concept
title: "Coordinate model: egui absolute space"
description: "Why Webpaint never subtracts widget-rect origins from pointer positions — egui pointer coordinates are absolute canvas coordinates, and the 0.4.5 cursor-jump bug happened when that invariant was broken."
tags: [egui, coordinates, pointer, rendering]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
sources:
  - repo://src/paint.rs#L306-L345
  - repo://src/paint.rs#L504-L538
---

# Coordinate model: egui absolute space

## The rule

**Every pointer coordinate in egui is an absolute canvas (window)
coordinate.** No widget-local transformation is applied.

The egui 0.34 source makes this explicit:

- `PointerState::interact_pos` — *"The position relative to the top left
  corner of the canvas. `None` when no button is pressed."*
- `Ui::allocate_painter` — *"The origin of the painter will be in the top-left
  corner of the canvas."*
- `Response.rect` — *"The area of the screen that this widget occupies."*

Because both **input positions** and **painter draw positions** share that
same absolute space, Webpaint can use them interchangeably.

## Why this matters: the 0.4.5 cursor bug

In v0.4.5 the preview ring was computed as
`last_mouse_pos - response.rect.min` before being passed to the canvas
painter. On a typical layout the canvas rect origin is far from (0,0), so the
ring — and, via the same pattern, stroke points — were rendered
**down-and-right of the true cursor**. Users reported the "drawing point
jumps below the mouse."

The fix (v0.5, `src/paint.rs`):

```rust
let last_mouse_pos = input.pointer.interact_pointer_pos()
    .or(input.pointer.hover_pos().filter(|_| response.hovered()));
// ...
let pos = ((mouse_pos - self.pan) / self.zoom) * self.zoom + self.pan;
// draw circle at `pos` — no rect origin anywhere
```

`to_global()` would have been the tempting "fix," but it only applies the UI
transform when the layout transform is non-identity; a plain
`ui.allocate_painter` is identity, so it silently does nothing — it papered
over the symptom without fixing the reasoning.

## The invariant to preserve

All geometry inside `Canvas::render` stays in **one shared space**: egui
absolute pixels, with the world/zoom/pan transform applied explicitly by
`Canvas` itself (see [Zoom and pan](zoom-pan.md)).

- Never subtract `response.rect.min` (or add `response.rect.max`) from
  pointer positions before painting.
- World-space stroke points are converted to screen space with
  `point * zoom + pan` at render time — and back with
  `(screen − pan) / zoom` when reading input.
- The one exception is the HUD text, which anchors to
  `clip_rect().right_bottom()` — that is *layout* geometry, not input
  geometry, and belongs to a different category.

## Related

- [Stroke lifecycle](stroke-lifecycle.md) — how input positions become stroke points
- [Zoom and pan](zoom-pan.md) — the explicit world↔screen transform
- [Canvas](../modules/canvas.md) — the module that owns all of this
