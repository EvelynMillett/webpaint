---
type: concept
title: "Zoom and pan: camera model"
description: "How Webpaint's camera works: the pan/zoom transform, exponential wheel zoom with per-unit normalization, the macOS wheel sign flip, pinch zoom, and the pan/zoom HUD."
tags: [zoom, pan, wheel, camera, input]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
sources:
  - repo://src/paint.rs#L136-L151
  - repo://src/paint.rs#L412-L462
  - repo://src/paint.rs#L541-L548
  - repo://src/web.rs#L472-L482
---

# Zoom and pan: camera model

## The camera

Two fields define the camera: `pan: [f32; 2]` (screen-space offset) and
`zoom: f32`. The transforms are:

```text
screen = world * zoom + pan
world  = (screen - pan) / zoom
```

`zoom` is clamped to **[0.25, 50.0]** at application time
(`Canvas::zoom_around`).

### Anchoring

`zoom_around(factor, anchor_screen)` keeps the world point *under the anchor
screen position* fixed:

```rust
let world_anchor = (anchor - pan) / zoom;
zoom = (zoom * factor).clamp(0.25, 50.0);
pan = anchor - world_anchor * zoom;
```

`zoom_at_center` is the same with the canvas center as anchor.

## Wheel → zoom (the 0.4.5 rework)

Wheel events accumulate into a pixel budget, then map through an
**exponential** curve:

1. **Unit normalization** — `MouseWheel` events carry an `EventUnit`:
   `Point` contributes `delta.y` as-is, `Line` ×30, `Page` ×100. A mouse
   notch and a trackpad gesture therefore produce the same *rate* of zoom.
   `Event::Zoom` (pinch) contributes a multiplicative `factor`.
2. **Exponential scale** — if any pixels accumulated:
   `zoom_factor = (wheel_px * wheel_sign * 0.0022).exp()` — constant
   *proportional* zoom at every magnification — clamped to **[0.5, 2.0] per
   frame** so high-DPI bursts can't jump the view.
3. **Sign** — `wheel_sign` is **-1.0 on macOS** (macOS fires inverted
   `deltaY` for regular scroll; pinch `delta` already carries the right
   sign). It is determined once at startup from
   `navigator.userAgent` by `web::wheel_sign()` and stored on the canvas
   via `Canvas::set_wheel_sign`. Non-web builds use +1.0.
4. **Anchor** — the zoom is applied around the pointer hover position when
   available, falling back to the last canvas center, then to (0,0).

Result: **scroll up = zoom in on every platform**; trackpad and mouse feel
the same; the point under the cursor stays put.

## Pan

- **Middle-button drag** on the canvas: `pan += input.pointer.drag_delta()`
  each frame.
- No keyboard/arrow panning exists; panning is mouse-only by design.

## Menu controls (View)

| Action | Effect |
|---|---|
| Zoom In | `zoom_at_center(1.5)` |
| Zoom Out | `zoom_at_center(1/1.5)` |
| Reset Zoom | `zoom = 1.0`, `pan = [0, 0]` |

## HUD

The bottom-right of the canvas shows the current magnification as
`"{zoom:.2}x"` in 10px monospace at 60% white, anchored to
`clip_rect().right_bottom()` with a 10px inset.

## Invariants

- Zoom direction: "toward" (scroll up / pinch out) always increases
  magnification, on every platform.
- Per-frame wheel zoom is bounded to [×0.5, ×2.0]; the long-run bounds are
  [0.25, 50.0].
- Anchoring must never make the view "swim" — the anchor's world point is
  invariant across a zoom event.

## Related

- [Coordinate model](coordinate-model.md) — the screen/world spaces used here
- [Stroke lifecycle](stroke-lifecycle.md) — why stroke width is stored in world space
- [File & platform I/O](../modules/file-platform.md#wheel_sign) — where the macOS sign comes from
