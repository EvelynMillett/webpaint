---
type: concept
title: "Coordinate model: egui absolute space"
description: "Why Webpaint never adds or subtracts widget-rect origins from pointer positions — egui pointer coordinates are absolute canvas coordinates (verified in the project's egui 0.34.3), and the v0.4.3 cursor-jump bug was a 0.33-era rect-origin assumption, fixed in v0.4.5."
tags: [egui, coordinates, pointer, rendering]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
sources:
  - repo://src/paint.rs#L319-L343
  - repo://src/paint.rs#L504-L552
---

# Coordinate model: egui absolute space

## The rule

**Pointer positions and painter positions in Webpaint share one space:
absolute canvas (window) pixels** — measured from the top-left corner of the
eframe canvas element. No widget-rect conversion is applied anywhere.

The egui 0.34.3 source — the version this project builds against — backs
this up:

- `PointerState::interact_pos` — *"The position relative to the top left
  corner of the canvas. `None` when no button is pressed."*
  `interact_pointer_pos()` and `pointer_hover_pos()` both return that raw
  value. The only widget-relative conversions in egui are
  `pos_within()` / `hover_pos_within()`; Webpaint never calls them.
- `Ui::allocate_painter` — *"The origin of the painter will be in the
  top-left corner of the canvas."*
- `Response.rect` — *"The area of the screen that this widget occupies."*
  (Layout geometry — see the exception below.)

Because **input positions** and **painter draw positions** live in the same
space, a stroke point and the preview circle drawn at that same position
coincide exactly — which is what makes the live pen preview work.

A version bump does not change this. When an egui 0.34 → 0.35 upgrade was
proposed, `interact_pointer_pos()` was suspected of becoming widget-relative
and rebasing every position with `to_global()` was suggested. The 0.34.3
source returns the raw pointer value, and pixel-level browser testing
confirmed positions land exactly under the cursor. The project stays on
0.34.3, and no rebase was needed.

## Why this matters: the cursor-jump bug (0.33-era assumption, fixed v0.4.5)

The 0.33-era code assumed pointer positions were **relative to the canvas
widget** and added `response.rect.min` back before painting. Because the
canvas sits below the menu bar + toolbar, every click and every preview ring
landed **down by the menu + toolbar height** — the reported "drawing point
jumps below the mouse's true location" (observed in v0.4.3, fixed in
v0.4.5).

The fix, in current code (`src/paint.rs`):

```rust
// L331 — raw absolute position, used directly:
self.last_mouse_pos = response.interact_pointer_pos().or_else(|| { ... });

// L341-343 — screen → world is the explicit inverse of the render transform:
let world_pos = (mouse_pos.to_vec2() - self.pan) / self.zoom;
```

The code carries its own history in a comment: *"Adding the rect origin
(the 0.33-era assumption) shifted every click down by the menu+toolbar
height — fixed in 0.4.5."*

## The invariant to preserve

All geometry inside `Canvas::render` stays in **one shared space** — egui
absolute pixels, with the world/zoom/pan transform applied explicitly by
`Canvas` itself (see [Zoom and pan](zoom-pan.md)):

- **Never add (or subtract) `response.rect.min` / `response.rect.max`** to
  a pointer position or a painter position.
- **Do not "fix" coordinates with `to_global()`** — it only applies the UI
  transform when the layout transform is non-identity, and a plain
  `ui.allocate_painter` is identity, so it silently does nothing. It is a
  trap, not a tool: there is no `to_global` call anywhere in the codebase.
- Screen → world: `(screen − pan) / zoom`; world → screen:
  `p * zoom + pan` (see [Stroke lifecycle](stroke-lifecycle.md)).
- The one exception is the HUD label, which anchors to
  `painter.clip_rect().right_bottom()` — that is *layout* geometry, not
  input geometry, and belongs to a different category.

## Related

- [Stroke lifecycle](stroke-lifecycle.md) — how input positions become stroke points
- [Zoom and pan](zoom-pan.md) — the explicit world↔screen transform
- [Canvas](../modules/canvas.md) — the module that owns all of this
