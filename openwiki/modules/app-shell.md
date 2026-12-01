---
type: reference
title: "App shell module — src/main.rs"
description: "The thin WebpaintApp shell that composes Canvas and FileState, the fixed per-frame order, and the native/WASM main entrypoints."
tags: [module, shell, entrypoint, egui, wasm]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
sources:
  - repo://src/main.rs
---

# App shell module — `src/main.rs`

The smallest module: ~83 lines. It does **no** drawing and **no** file I/O
itself — it composes the two other modules and defines the frame order.
Module declarations at the top: `mod paint; mod tests; mod web;`.

## `WebpaintApp`

```rust
pub struct WebpaintApp {
    canvas: paint::Canvas,
    file: web::FileState,
}
```

`Default` creates `Canvas::new()` and `FileState::new()`, then runs
`canvas.set_wheel_sign(web::wheel_sign())` — the one deliberate bridge from
the platform layer into the drawing domain (macOS wheel direction; see
[Zoom and pan](../concepts/zoom-pan.md)).

## Frame order

`WebpaintApp::ui(&mut self, ctx, _frame)` — `ctx.input()` is captured once
and shared:

```rust
self.file.poll_pending(&mut self.canvas);        // 1. drain async file results
self.file.render_menu(ui, &mut self.canvas);     // 2. menu bar
self.file.handle_shortcuts(ui, &mut self.canvas);// 3. Cmd/Ctrl N/O/S/W
self.canvas.render_toolbar(ui);                  // 4. color + brush
self.file.render_dialogs(ui, &mut self.canvas);  // 5. dialogs + error banner
self.canvas.render(ui);                          // 6. the canvas
// 7. if file.awaiting_close_confirmation → ViewportCommand::Close
```

The order is load-bearing: dialogs render *before* the canvas so they
overlay it, `poll_pending` runs first so an async load result applies before
anything else reads the canvas, and the viewport Close is issued last (the
window must not close before the confirmation frame has painted).

## Entrypoints

### Native

```rust
#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        multisampling: Some(4),   // 8 not supported on some macOS GPUs (BGRA)
        viewport: egui::ViewportBuilder::default().with_inner_size([1000.0, 700.0]).with_title("Webpaint"),
        ..Default::default()
    };
    eframe::run_native("Webpaint", native_options,
        Box::new(|_cc| Ok(Box::new(WebpaintApp::default()))))
}
```

### WASM

```rust
#[cfg(target_arch = "wasm32")]
fn main() {
    web::start_web();
}
```

The page provides `#the_canvas_id` (see `index.html`); `start_web` finds it
and hands the `AppCreator` to `eframe::WebRunner`. There is no error path
here — a failed start prints to the console and the tab stays blank, which
is the main observable symptom of a bad wasm build.

## Design notes

- The shell never reads `ctx.input()` for drawing decisions — input is
  consumed inside `Canvas::render`, which allocates its own painter.
- `WebpaintApp::default()` is the **single construction site** (used by both
  entrypoints via `AppCreator`/`run_native` closures), which is why the
  wheel-sign seeding lives there rather than in `main()`.
- Adding a new top-level widget = one line in `ui()`, plus a field in
  `WebpaintApp`; platform-specific behavior stays in `web.rs`.

## Related

- [System overview](../architecture/overview.md) — the module diagram
- [Canvas](canvas.md) / [File & platform I/O](file-platform.md) — the composed modules
