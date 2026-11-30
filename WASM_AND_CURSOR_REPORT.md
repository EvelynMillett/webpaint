# Webpaint — WASM Path & Mouse-Cursor Evaluation Report

v0.4.0 · eframe 0.34.3 / egui 0.34.3 · macOS arm64 · 2026-11-30

## 1. WebAssembly path — status: WORKING

- Architecture: `src/web.rs::start_web()` uses the standard pattern —
  `wasm_bindgen_futures::spawn_local`, canvas element `"the_canvas_id"`
  (matches `web/index.html`), `eframe::WebRunner::start`. `src/main.rs`
  dispatches via `#[cfg(target_arch = "wasm32")]` → `web::start_web()`.
- The generated JS glue (`wasm_bindgen_init` → `wasm.__wbindgen_start()`)
  launches the binary `main` even for a bin-only wasm crate (no
  `#[wasm_bindgen(start)]` needed). Verified in-browser: the app boots —
  menu bar, toolbar, canvas, and zoom HUD all render.
- Rebuilt the refactored source with `trunk build --release` (exit 0) and
  re-verified: boots cleanly from the fresh `dist/`.
- Serving note: wasm fetch requires `http://` — `file://` won't work.
  `python3 -m http.server` from `dist/` is sufficient.
- Residual console noise (deferred, §3.5): the Trunk hot-reload stub in the
  release dist dials `ws://{{__trunk_address__}}…` every 30 s (template
  placeholder left unsubstituted). Harmless; spams the console.

## 2. Mouse-cursor elements — one real bug found and fixed, one sizing bug found and fixed

### 2.1 Strokes and preview drawn at the wrong position (fixed)

Root cause: egui 0.34 removed the implicit rect offset that pre-0.34
`Painter` applied to shapes. In 0.34.3 `egui::Painter`
(`egui-0.34.3/src/painter.rs:21`) has **no rect field** — it paints in the
Ui's (window) coordinate space, clipped to `clip_rect`. Meanwhile
`Response::interact_pointer_pos()` reports the pointer **relative to the
allocated rect's top-left** (it subtracts the rect origin —
`egui-0.34.3/src/pointer.rs`). Because the canvas sits inside
`Frame::canvas().show(ui, …)` — a child Ui whose rect begins *below* the
menu bar + toolbar — every pointer-derived drawing (strokes and the pen
preview ring) landed shifted up by exactly that offset: strokes appeared
~100 px above the pointer, under the toolbar.

Compounding: the wheel-zoom handler used `ctx.pointer_hover_pos()`
(window space) against strokes recorded in rect space, so after any zoom
or pan, existing strokes drift away from where they were drawn.

Fix (`src/paint.rs::render`): rebase both `interact_pointer_pos()` uses
(stroke input and `last_mouse_pos` for the preview) by
`response.rect.min` into the painter's space, via an explicit
`pos2(p.x + min.x, p.y + min.y)` (emath 0.34 defines no `Pos2 + Vec2`
operator). This aligns strokes, preview, and the existing wheel-zoom anchor
into one consistent window-space pipeline.

### 2.2 Eraser preview showed 1/4 of the real eraser size (fixed)

The preview ring always used `base_pen_size * brush_size.multiplier() / 2`
(S/M/L/XL = 0.5/1/2/4×), but eraser strokes use
`brush_size.eraser_multiplier()` (S/M/L/XL = 0.5/2/4/16×). The ring
therefore showed 1/4 of the actual eraser footprint. The preview now uses
the eraser multiplier (and background color) while an eraser drag is
active.

### 2.3 Verification status

- `cargo check` clean; `cargo test` 5/5 passed; `trunk build --release`
  exit 0 (one pre-existing dead-code warning, §3.4).
- Fresh `dist/` boots in the browser; the canvas accepts input (synthetic
  clicks registered, no new console errors).
- Pixel-level placement confirmation from screenshots was **inconclusive**
  (egui's WebGL canvas does not expose its drawing buffer after compositing,
  and no vision model was reachable in this environment) — carried to
  §3.1 as the first next-version check.

## 3. Deferred to next version (open questions / known issues)

1. **Visual post-fix check** — confirm by eye (native window or browser)
   that a drawn dot and the preview ring land under the cursor, and that a
   right-button drag erases exactly what the ring shows.
2. **Zoom-dependent preview** — the preview ring is a constant screen size,
   but stored stroke thickness scales with zoom; once zoom ≠ 1 the ring no
   longer represents the on-screen size of *existing* strokes. Design
   decision needed: ring = size of the next stroke at current zoom, or
   constant screen size.
3. **Preview only appears after 1 px of drag** — pressing a button and
   staying still flips the ring color but the ring itself only renders once
   the pointer moves; a stationary press looks like a no-op.
4. **Dead code** — `src/ui/*.rs` (pre-refactor UI) is no longer referenced
   (`src/main.rs` declares no `mod ui`); and `FileState::load_from_file`
   (`src/web.rs:81`) is unused on wasm builds (dead-code warning). Delete or rewire.
5. **Trunk placeholder** — `{{__trunk_address__}}` left in the release
   dist; strip in release builds or disable the ws stub.
6. **`dist/` tracking** — currently untracked and *not* git-ignored. Decide:
   ignore it (build artifact) or commit it as a deployable.
7. **Single-window / unit-zoom assumption** — the rebase and the wheel-zoom
   anchor assume a window at (0,0) with `gui_zoom == 1` (the eframe
   default). If `ctx.set_zoom_factor` or multi-window support is ever
   added, `to_painter_space` and the zoom anchor math must be revisited.
