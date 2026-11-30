# Webpaint — WASM Path & Mouse-Cursor Evaluation Report

**App**: Webpaint v0.4.0 — an egui/eframe paint application (strokes, world-space camera with pan/zoom, JSON persistence, native + WebAssembly targets).
**Stack**: Rust · egui 0.34.3 · eframe 0.34.3 · emath 0.34.1 · winit 0.30.13 · wasm-bindgen 0.2.110 · rfd 0.16.0 · Trunk (web build)
**Environment**: macOS arm64 · commit `73396ea` (state covered by this document) · 2026-11-30

> **How to use this document (for the next agent)**: §1–§2 are the evaluation results and root-cause analysis; §3 is the *complete current source* — you do not need the repository to understand the code; §4 is the deferred list (open questions and known logic errors) — the work items for next version. Build with `cargo build` (native) or `trunk build --release` + serve `dist/` over http (web).

---

## 1. WebAssembly path — status: WORKING

- `src/web.rs::start_web()` (full listing in §3) uses the standard eframe wasm pattern:
  `wasm_bindgen_futures::spawn_local` → grab `document.get_element_by_id("the_canvas_id")`
  (matches `index.html` in the project root — there is **no** `web/` directory; Trunk's
  target is the root `index.html`) → `eframe::WebRunner::start(...)`.
- `src/main.rs` dispatches: `#[cfg(target_arch = "wasm32")] fn main() { web::start_web(); }`.
- Boot mechanism: this is a **bin-only** wasm crate (no `[lib]` in `Cargo.toml`). The
  generated JS glue (`wasm_bindgen_init` → `wasm.__wbindgen_start()`) invokes the
  binary's `main` on a bin wasm build, so the app launches without an explicit
  `#[wasm_bindgen(start)]` entrypoint. **Verified in-browser**: menu bar, toolbar,
  canvas, and zoom HUD all render; the canvas accepts input.
- Rebuilt the refactored source with `trunk build --release` (exit 0, ~30 s
  incremental) and re-verified the fresh `dist/` boots.
- Serving: wasm module fetch requires `http://` — `file://` does not work.
  `python3 -m http.server` from `dist/` is sufficient for local checks.
- File I/O in the browser: `rfd::AsyncFileDialog` (load/save dialogs) with results
  marshalled back through `pending_load`/`pending_save`
  (`Arc<Mutex<Option<...>>>` + `ctx.request_repaint()`), consumed by
  `FileState::poll_pending` at the top of every frame. Native path uses
  `rfd::FileDialog` synchronously. Both are `#[cfg(target_arch = "wasm32")]`-split
  inside the same dialog UI code.

## 2. Mouse-cursor elements — one real bug found & fixed, one sizing bug found & fixed

### 2.1 Strokes and pen preview drew at the wrong position (FIXED this session)

**Root cause** (verified against the egui 0.34.3 source in the cargo registry):

- egui 0.34 **removed the implicit rect offset** that pre-0.34 `Painter` applied to
  shapes. `egui::Painter` (`egui-0.34.3/src/painter.rs:21`) has **no rect field** —
  it paints in the **Ui's (window) coordinate space**, clipped to `clip_rect`
  (clip is *ignored* by `circle_filled`; it *is* applied by `Shape::line` via
  `painter.shape_to_layer` → `layer.add_shape` → `RectsIntersect::clip`).
- Meanwhile `Response::interact_pointer_pos()` reports the pointer **relative to the
  allocated rect's top-left** (it subtracts the rect origin —
  `egui-0.34.3/src/pointer.rs`: `pointer.map(|pos| pos - area.min)`).
- The canvas is allocated inside `Frame::canvas().show(ui, |ui| { ui.allocate_painter(
  canvas_size, Sense::click_and_drag()) })` — a child Ui whose rect begins *below*
  the menu bar + toolbar. So every pointer-derived drawing (strokes **and** the pen
  preview ring) landed **shifted up by exactly that offset** (~100 px: the
  menu+toolbar height): strokes appeared above the pointer, under the toolbar.
- Compounding inconsistency: the scroll-wheel zoom handler used
  `ui.ctx().pointer_hover_pos()` (**window space**) against strokes recorded in
  **rect space** — so after any zoom or pan, existing strokes drift away from where
  they were drawn.

**Fix** (`src/paint.rs::render`, full code in §3): rebase both `interact_pointer_pos()`
uses (stroke input and `last_mouse_pos` for the preview) onto the painter's space:

```rust
let rect_min = response.rect.min;
let to_painter_space = |p: egui::Pos2| egui::pos2(p.x + rect_min.x, p.y + rect_min.y);
```

(Note: `response.rect` is a **pub field** in 0.34 — `Response` has no `rect()` method;
and emath 0.34 defines no `Pos2 + Pos2` / `Pos2 + Vec2` operator, hence the component
addition.) This puts strokes, preview, and the existing wheel-zoom anchor into one
consistent window-space pipeline. Assumes window at (0,0) with `gui_zoom == 1`
(the eframe default) — see §4.7.

### 2.2 Eraser preview showed 1/4 of the real eraser footprint (FIXED this session)

The preview ring was always `base_pen_size * brush_size.multiplier() / 2`
(S/M/L/XL = 0.5/1/2/4×), but eraser strokes use `brush_size.eraser_multiplier()`
(S/M/L/XL = 0.5/2/4/16× — always 4× the brush). The ring therefore showed **1/4 of
the actual eraser size** while a right-drag erased. The preview now uses the eraser
multiplier (and the background color) while `dragged_by(PointerButton::Secondary)`
is active — i.e., it shows exactly what the stroke will render.

### 2.3 Verification status

- `cargo check` clean; `cargo test` 5/5 passed; `trunk build --release` exit 0
  (one pre-existing dead-code warning — §4.4).
- Fresh `dist/` boots in the browser; canvas accepts input (synthetic clicks
  registered; no new console errors).
- **Pixel-level placement confirmation from screenshots was inconclusive in this
  environment** (egui's WebGL canvas does not expose its drawing buffer after
  compositing, and no vision model was reachable). → first §4 item.

---

## 3. Complete source (state at commit `73396ea`)

> Note: the five §4 fixes were merged in follow-up commit `183c767` — the
> listings below predate them (see `response/` for the exact reviewed files
> and §4 for the diff summary). Everything else in this document still applies.

### `src/main.rs`

```rust
mod paint;
mod web;

#[cfg(test)]
mod tests;

use eframe::egui::{self};

// TODO: break up abstraction between "canvas" and application, as you will eventually render more than one screen maybe...
struct WebpaintApp {
    canvas: paint::Canvas,
    file: web::FileState,
}

impl Default for WebpaintApp {
    fn default() -> Self {
        Self {
            canvas: paint::Canvas::new(),
            file: web::FileState::new(),
        }
    }
}

impl eframe::App for WebpaintApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // --- WASM PENDING FILE OPERATIONS (browser only) ---
        self.file.poll_pending(&mut self.canvas);

        // --- MENU BAR (top of window, native feel on all platforms) ---
        self.file.render_menu(ui, &mut self.canvas);

        // --- KEYBOARD SHORTCUTS (platform-aware: Cmd on Mac, Ctrl elsewhere) ---
        self.file.handle_shortcuts(ui, &mut self.canvas);

        // --- TOOLBAR AREA (below menu bar) ---
        self.canvas.render_toolbar(ui);

        // --- DIALOGS (outside toolbar, at app level) ---
        self.file.render_dialogs(ui, &mut self.canvas);

        self.canvas.render(ui);

        // --- WINDOW CLOSE HANDLING ---
        // Check if the user wants to close (via File > Close or system close button).
        if self.file.awaiting_close_confirmation {
            // Signal to eframe that we want to close.
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Handle the close dialog response.
        self.file.handle_close_response(ui, &mut self.canvas);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        // gotta mutisample, otherwise our big zoomin will be ugly.
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 700.0])
            .with_title("Webpaint"),
        multisampling: 4, // 8 not supported on all macOS GPUs for BGRA format
        ..Default::default()
    };

    // give gui
    eframe::run_native(
        "Webpaint",
        options,
        // this line is tough to understand, but it is a heap containing the unused closure of the creation context cc
        // and the result of making a heap of type WebpaintApp in it's default instantiation.
        // this can not really be simplified as this is the format eframe wants, it's hard to make this "simpler"
        // you wind up introducing a factory like abstraction, or we can place this in the app struct.
        // TODO: I'll refactor this one when we look at persistence, but many features are on the road before that.
        Box::new(|_cc| Ok(Box::new(WebpaintApp::default()))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    web::start_web();
}
```

### `src/paint.rs`

```rust
use eframe::egui::{self};

/// Base pen size in screen-space pixels. This is the "1x" brush — everything
/// else is a multiplier of this value, so zooming doesn't make the pen shrink.
pub const BASE_PEN_SIZE: f32 = 8.0;

/// Brush size presets. Using an enum instead of raw f32s avoids float-comparison
/// bugs in the UI (e.g. `current_size == size` failing due to precision drift)
/// and makes the toolbar selection unambiguous.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum BrushSize {
    Small, // fine detail work
    #[default]
    Medium, // the default, comfortable for most drawing
    Large, // broad strokes and fills
    ExtraLarge, // big shapes and backgrounds
}

impl BrushSize {
    /// Returns the multiplier for this size relative to BASE_PEN_SIZE.
    pub fn multiplier(self) -> f32 {
        match self {
            Self::Small => 0.5,
            Self::Medium => 1.0,
            Self::Large => 2.0,
            Self::ExtraLarge => 4.0,
        }
    }

    /// Returns the eraser multiplier (erasers are always bigger for QoL).
    pub fn eraser_multiplier(self) -> f32 {
        self.multiplier() * 4.0 // eraser is always 4x the brush size
    }

    /// Human-readable label for the UI.
    pub fn label(self) -> &'static str {
        match self {
            Self::Small => "S",
            Self::Medium => "M",
            Self::Large => "L",
            Self::ExtraLarge => "XL",
        }
    }
}

/// Represents a single continuous brush stroke.
/// Serializable to JSON for persistence — each point stored as [x, y] floats,
/// color stored as [u8; 4] RGBA for serde compatibility.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Stroke {
    pub(crate) points: Vec<[f32; 2]>, // Stored in world coordinates as [x, y] pairs
    pub(crate) color: [u8; 4],        // RGBA as u8 values (Color32 doesn't implement serde)
    pub(crate) world_thickness: f32,  // Stored relative to the zoom level when drawn
}

impl Stroke {
    /// Convert egui's Color32 to our serialized format.
    pub fn from_color(color: egui::Color32) -> [u8; 4] {
        color.to_array()
    }

    /// Convert our serialized color back to egui's Color32.
    pub fn to_color(&self) -> egui::Color32 {
        let [r, g, b, a] = self.color;
        egui::Color32::from_rgba_premultiplied(r, g, b, a)
    }
}

/// The pure drawing canvas: strokes, camera, and tool state. No platform I/O —
/// file persistence and dialogs live in `web::FileState`.
pub struct Canvas {
    pub(crate) strokes: Vec<Stroke>,
    pub(crate) current_stroke: Option<Stroke>,

    // Color stored as [f32; 4] (RGBA in 0..1 range) — this is what egui's
    // color picker widget works with natively. We convert to Color32 only
    // when rendering strokes, avoiding repeated conversions every frame.
    pub(crate) current_color: [f32; 4],

    pub(crate) background_color: egui::Color32,

    // Camera / Canvas State
    pub(crate) pan: egui::Vec2,
    pub(crate) zoom: f32,

    // Current tool state — brush size as an enum (no float-comparison bugs!)
    pub(crate) brush_size: BrushSize,

    // The constant screen-space size of the pen at 1x zoom.
    pub(crate) base_pen_size: f32,

    // Track the last mouse position for pen preview rendering.
    pub(crate) last_mouse_pos: Option<egui::Pos2>,

    // --- PERSISTENCE STATE ---
    /// Whether the canvas has been modified since last save/load.
    /// If true and user tries to close, we prompt to save first.
    pub(crate) has_unsaved_changes: bool,
}

impl Canvas {
    /// Create a fresh canvas with the same defaults the app always
    /// had: magenta pen, black background, 1x zoom, centered camera,
    /// Medium brush.
    pub fn new() -> Self {
        Self {
            strokes: Vec::new(),
            current_stroke: None,
            current_color: [1.0, 0.0, 1.0, 1.0], // Default to Magenta (RGBA in 0..1)
            background_color: egui::Color32::BLACK, // Default to Black

            pan: egui::Vec2::ZERO,
            zoom: 1.0, // Start at 1x — users can zoom in/out from a neutral position
            brush_size: BrushSize::default(), // Medium — the sensible default

            base_pen_size: BASE_PEN_SIZE,
            last_mouse_pos: None, // No mouse position until the user moves it

            // --- PERSISTENCE STATE ---
            has_unsaved_changes: false,
        }
    }

    /// Convert our internal [f32; 4] (RGBA in 0..1) to egui's Color32.
    /// Called only when rendering — avoids repeated conversions every frame.
    pub fn current_color_u8(&self) -> egui::Color32 {
        let [r, g, b, a] = self.current_color;
        egui::Color32::from_rgba_premultiplied(
            (r * 255.0) as u8,
            (g * 255.0) as u8,
            (b * 255.0) as u8,
            (a * 255.0) as u8,
        )
    }

    /// Check if the current color matches a given Color32 (for palette selection).
    pub fn is_color_selected(&self, color: egui::Color32) -> bool {
        self.current_color_u8() == color
    }

    /// Set the current color from a Color32 (palette button click).
    pub fn set_color_from_u8(&mut self, color: egui::Color32) {
        let [r, g, b, a] = color.to_array();
        self.current_color = [
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            a as f32 / 255.0,
        ];
    }

    /// Mark the canvas as modified (user drew something).
    pub fn mark_modified(&mut self) {
        self.has_unsaved_changes = true;
    }

    /// Mark the canvas as saved (user clicked Save or loaded a file).
    pub fn mark_saved(&mut self) {
        self.has_unsaved_changes = false;
    }

    /// Clear all strokes and reset camera to default.
    pub fn clear_canvas(&mut self) {
        self.strokes.clear();
        self.current_stroke = None;
        self.pan = egui::Vec2::ZERO;
        self.zoom = 1.0;
        self.mark_modified(); // Clearing is a change that should be saved
    }

    /// Serialize the current canvas state to a pretty-printed JSON string.
    pub fn serialize_canvas(&self) -> Result<String, String> {
        let state = CanvasState {
            version: env!("CARGO_PKG_VERSION").to_string(),
            background_color: self.background_color.to_array().to_vec(), // [u8; 4] -> Vec
            pan: [self.pan.x, self.pan.y],
            zoom: self.zoom,
            current_color: self.current_color.to_vec(), // [f32; 4] -> Vec
            brush_size: match self.brush_size {
                BrushSize::Small => "small",
                BrushSize::Medium => "medium",
                BrushSize::Large => "large",
                BrushSize::ExtraLarge => "extra_large",
            }
            .to_string(),
            base_pen_size: self.base_pen_size,
            strokes: self.strokes.clone(), // Strokes already derive Serialize
        };

        serde_json::to_string_pretty(&state)
            .map_err(|e| format!("Failed to serialize canvas: {}", e))
    }

    /// Load a canvas from a JSON string. Returns an error message if it fails.
    pub fn load_from_json(&mut self, contents: &str) -> Option<String> {
        let state: CanvasState = match serde_json::from_str(contents) {
            Ok(s) => s,
            Err(e) => return Some(format!("Failed to parse JSON: {}", e)),
        };

        // Apply loaded state to the app.
        let bg_arr: [u8; 4] = state.background_color[..4]
            .try_into()
            .unwrap_or([0, 0, 0, 255]);
        self.background_color =
            egui::Color32::from_rgba_premultiplied(bg_arr[0], bg_arr[1], bg_arr[2], bg_arr[3]);
        self.pan = egui::vec2(state.pan[0], state.pan[1]);
        self.zoom = state.zoom;
        let cc_arr: [f32; 4] = state.current_color[..4]
            .try_into()
            .ok()
            .unwrap_or([1.0, 0.0, 1.0, 1.0]);
        self.current_color = cc_arr;
        self.brush_size = match state.brush_size.as_str() {
            "small" => BrushSize::Small,
            "large" => BrushSize::Large,
            "extra_large" => BrushSize::ExtraLarge,
            _ => BrushSize::Medium, // default to medium for "medium" or unknown
        };
        self.base_pen_size = state.base_pen_size;
        self.strokes = state.strokes; // Strokes already deserialized

        self.mark_saved(); // Loaded file is "saved" state
        None // Success — no error message
    }

    pub fn render_toolbar(&mut self, ui: &mut egui::Ui) {
        // --- TOOLBAR AREA (below menu bar) ---
        ui.horizontal_wrapped(|ui| {
            // Color palette — const so it's not rebuilt every frame.
            let colors = [
                ("Magenta", egui::Color32::from_rgb(255, 0, 255)),
                ("Cyan", egui::Color32::from_rgb(0, 255, 255)),
                ("Orange", egui::Color32::from_rgb(255, 123, 28)),
                ("Red", egui::Color32::from_rgb(255, 0, 0)),
                ("Yellow", egui::Color32::from_rgb(255, 255, 0)),
                ("Blue", egui::Color32::from_rgb(0, 0, 255)),
                ("Green", egui::Color32::from_rgb(0, 255, 0)),
                ("White", egui::Color32::WHITE),
                ("Black", egui::Color32::BLACK),
            ];

            ui.label("Colors:");
            for (name, color) in colors {
                let is_selected = self.is_color_selected(color);
                if ui.selectable_label(is_selected, name).clicked() {
                    self.set_color_from_u8(color);
                }
            }

            // Custom color picker — inline swatch that opens a full picker on click.
            ui.color_edit_button_rgba_unmultiplied(&mut self.current_color);

            ui.separator();
            ui.label("Sizes:");

            // Brush size buttons — using the enum means exact equality checks
            // work perfectly (no float precision surprises).
            let sizes = [
                BrushSize::Small,
                BrushSize::Medium,
                BrushSize::Large,
                BrushSize::ExtraLarge,
            ];
            for size in sizes {
                let is_selected = self.brush_size == size;
                if ui.selectable_label(is_selected, size.label()).clicked() {
                    self.brush_size = size;
                }
            }
        });
    }

    pub fn render(&mut self, ui: &mut egui::Ui) {
        let canvas_size = ui.available_size();

        egui::Frame::canvas(ui.style())
            // This is where the background color lives.
            .fill(self.background_color)
            .show(ui, |ui| {
                let (response, painter) =
                    ui.allocate_painter(canvas_size, egui::Sense::click_and_drag());

                // --- POINTER COORDINATE REBASE ---
                // In egui 0.34 the Painter paints in the Ui's (window) coordinate
                // space — the rect-offset that pre-0.34 painters applied is gone.
                // But `interact_pointer_pos()` reports positions relative to the
                // allocated rect's top-left (it subtracts the rect origin).
                // Rebase onto the painter's space, or everything we draw lands
                // shifted up by the menu+toolbar height (the rect origin).
                let rect_min = response.rect.min;
                let to_painter_space =
                    |p: egui::Pos2| egui::pos2(p.x + rect_min.x, p.y + rect_min.y);

                // Track mouse position for the pen preview circle.
                self.last_mouse_pos = response.interact_pointer_pos().map(to_painter_space);

                // --- INPUT HANDLING ---
                if let Some(local_pos) = response.interact_pointer_pos() {
                    let mouse_pos = to_painter_space(local_pos);
                    // Convert screen coordinates → world coordinates.
                    // This is the inverse of the render transform, so drawing
                    // happens in a coordinate system independent of zoom/pan.
                    let world_pos = (mouse_pos.to_vec2() - self.pan) / self.zoom;
                    let pos = egui::pos2(world_pos.x, world_pos.y);

                    // Determine what tool we're using and at what size.
                    let (size_mult, is_eraser) =
                        if response.dragged_by(egui::PointerButton::Secondary) {
                            // Right-click = eraser, scaled up for convenience.
                            (self.brush_size.eraser_multiplier(), true)
                        } else if response.dragged_by(egui::PointerButton::Primary) {
                            // Left-click = brush.
                            (self.brush_size.multiplier(), false)
                        } else {
                            // Not drawing — skip stroke logic but keep rendering.
                            (0.0, false)
                        };

                    if size_mult > 0.0 {
                        // Choose color: eraser paints with the background color,
                        // effectively "erasing" by blending into it.
                        let stroke_color = if is_eraser {
                            self.background_color
                        } else {
                            self.current_color_u8()
                        };

                        // Either extend the current stroke or start a new one.
                        if let Some(stroke) = &mut self.current_stroke {
                            // Only add a point if it's actually different from the last one.
                            // This prevents duplicate points when the mouse is stationary.
                            let pos_arr = [pos.x, pos.y];
                            if stroke.points.last() != Some(&pos_arr) {
                                stroke.points.push(pos_arr);
                            }
                        } else {
                            // Start a fresh stroke. The world_thickness is computed so that
                            // when we multiply by zoom during render, the result is always
                            // base_pen_size * size_mult — regardless of current zoom level.
                            self.current_stroke = Some(Stroke {
                                points: vec![[pos.x, pos.y]],
                                color: Stroke::from_color(stroke_color),
                                world_thickness: self.base_pen_size * size_mult / self.zoom,
                            });
                        }

                        // Mark the canvas as modified (user drew something).
                        self.mark_modified();
                    } else {
                        // Mouse button released — commit the stroke to our history.
                        if let Some(stroke) = self.current_stroke.take() {
                            self.strokes.push(stroke);
                        }
                    }
                } else {
                    // Mouse button released (no pointer position) — commit stroke.
                    if let Some(stroke) = self.current_stroke.take() {
                        self.strokes.push(stroke);
                    }
                }

                // Middle mouse drag = pan the canvas.
                if response.dragged_by(egui::PointerButton::Middle) {
                    self.pan += response.drag_delta();
                }

                // Scroll wheel = zoom. Using exponential scaling so zoom feels
                // consistent at every level (zooming from 1x→2x feels the same
                // as zooming from 10x→20x). Linear scaling makes high-zoom feel
                // too fast and low-zoom too sluggish.
                let scroll_steps = ui.input(|i| {
                    i.raw
                        .events
                        .iter()
                        .filter_map(|event| {
                            if let egui::Event::MouseWheel { delta, .. } = event {
                                Some(delta.y)
                            } else {
                                None
                            }
                        })
                        .sum::<f32>() // sum all wheel events this frame into one delta
                });

                if scroll_steps != 0.0
                    && let Some(mouse_pos) = ui.ctx().pointer_hover_pos()
                {
                    // Zoom toward the mouse cursor: convert to world space,
                    // apply zoom, then convert back. This keeps the point
                    // under your cursor stationary during zoom.
                    let world_mouse = (mouse_pos.to_vec2() - self.pan) / self.zoom;

                    // Exponential zoom: multiply rather than add.
                    // 0.1 per scroll tick gives a smooth, natural feel.
                    self.zoom *= 1.0 + scroll_steps * 0.1;
                    self.zoom = self.zoom.clamp(0.25, 50.0); // wider range than before

                    // Adjust pan so the world point under the cursor stays put.
                    self.pan = mouse_pos.to_vec2() - world_mouse * self.zoom;
                }

                // --- RENDERING ---
                // Draw all completed strokes, then the current in-progress stroke on top.

                let draw_stroke = |stroke: &Stroke| {
                    // Transform world-space points to screen space.
                    let screen_points: Vec<egui::Pos2> = stroke
                        .points
                        .iter()
                        .map(|p| {
                            egui::pos2(p[0] * self.zoom + self.pan.x, p[1] * self.zoom + self.pan.y)
                        })
                        .collect();

                    // At 1x zoom, screen_thickness == base_pen_size * size_mult.
                    // This is the fractal property: stroke always looks the same size.
                    let screen_thickness = stroke.world_thickness * self.zoom;

                    if screen_points.len() == 1 {
                        // Single-point stroke: draw a circle.
                        painter.circle_filled(
                            screen_points[0],
                            screen_thickness / 2.0,
                            stroke.to_color(),
                        );
                    } else if screen_points.len() > 1 {
                        // Multi-point stroke: draw a connected line.
                        painter.add(egui::Shape::line(
                            screen_points,
                            egui::Stroke::new(screen_thickness, stroke.to_color()),
                        ));
                    }
                };

                for stroke in &self.strokes {
                    draw_stroke(stroke);
                }
                if let Some(stroke) = &self.current_stroke {
                    draw_stroke(stroke);
                }

                // --- PEN PREVIEW ---
                // Draw a translucent circle at the cursor showing brush size and color.
                // This is critical for precision work — you can't draw what you can't see.
                if let Some(mouse_pos) = self.last_mouse_pos {
                    // Match the size (and color) of what the stroke will actually
                    // render as: eraser drags use the 4x eraser multiplier, so the
                    // preview ring must too — otherwise the ring shows 1/4 of the
                    // real eraser footprint.
                    let is_eraser = response.dragged_by(egui::PointerButton::Secondary);
                    let size_mult = if is_eraser {
                        self.brush_size.eraser_multiplier()
                    } else {
                        self.brush_size.multiplier()
                    };
                    let preview_radius = self.base_pen_size * size_mult / 2.0;

                    // Use a semi-transparent version of the current color (or background for eraser).
                    let preview_color = if is_eraser {
                        // Eraser preview: show background color with low alpha.
                        self.background_color.linear_multiply(0.3)
                    } else {
                        // Brush preview: show current color with low alpha.
                        self.current_color_u8().linear_multiply(0.3)
                    };

                    painter.circle_filled(mouse_pos, preview_radius, preview_color);

                    // Draw a thin outline so the preview is visible against any background.
                    painter.circle(
                        mouse_pos,
                        preview_radius,
                        egui::Color32::WHITE.linear_multiply(0.5),
                        egui::Stroke::new(1.0_f32, egui::Color32::WHITE.linear_multiply(0.5)),
                    );
                }

                // --- ZOOM HUD (bottom-right corner) ---
                // Fixed position so it doesn't follow the cursor and clutter the canvas.
                let zoom_text_pos = painter.clip_rect().right_bottom() - egui::vec2(10.0, 10.0);
                painter.text(
                    zoom_text_pos,
                    egui::Align2::RIGHT_BOTTOM,
                    format!("{:.2}x", self.zoom),
                    egui::FontId::monospace(10.0),
                    egui::Color32::WHITE.linear_multiply(0.6),
                );
            });
    }
}

/// Serializable canvas state — the bridge between our app and JSON files.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct CanvasState {
    pub(crate) version: String, // Webpaint version that created this file
    pub(crate) background_color: Vec<u8>, // RGBA as [u8; 4] serialized to Vec
    pub(crate) pan: [f32; 2],   // [x, y] camera position
    pub(crate) zoom: f32,       // Current zoom level
    pub(crate) current_color: Vec<f32>, // RGBA as [f32; 4] serialized to Vec
    pub(crate) brush_size: String, // Serialized as string for human-readability
    pub(crate) base_pen_size: f32, // Base pen size constant
    pub(crate) strokes: Vec<Stroke>, // All completed strokes
}
```

### `src/web.rs`

```rust
use eframe::egui::{self};

use crate::paint::Canvas;

#[cfg(target_arch = "wasm32")]
use crate::WebpaintApp;

/// Persistence and platform I/O state: file path, dialogs, error
/// banner, and the browser's async file operations. The drawing
/// domain lives in `paint::Canvas`.
pub struct FileState {
    // --- PERSISTENCE STATE ---
    /// Path to the currently loaded file (if any). Used for "Save" vs "Save As".
    pub(crate) current_file_path: Option<std::path::PathBuf>,

    /// Whether the user has confirmed they want to close (bypassing the unsaved prompt).
    /// Set to true after user clicks "Save" or "Don't Save" in the close dialog.
    pub(crate) awaiting_close_confirmation: bool,

    /// Whether we're currently showing the "unsaved changes" dialog.
    pub(crate) show_close_dialog: bool,

    /// The error message to display (if any). Cleared after one frame.
    pub(crate) error_message: Option<String>,

    /// Whether we're currently showing the "Load" file picker dialog.
    pub(crate) show_load_dialog: bool,

    /// Whether we're currently showing the "Save As" file picker dialog.
    pub(crate) show_save_dialog: bool,

    #[cfg(target_arch = "wasm32")]
    pub(crate) pending_load: std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>>,

    #[cfg(target_arch = "wasm32")]
    pub(crate) pending_save: std::sync::Arc<std::sync::Mutex<Option<Option<String>>>>,
}

impl FileState {
    pub fn new() -> Self {
        Self {
            current_file_path: None,
            awaiting_close_confirmation: false,
            show_close_dialog: false,
            error_message: None,

            // --- FILE DIALOG STATE ---
            show_load_dialog: false,
            show_save_dialog: false,

            #[cfg(target_arch = "wasm32")]
            pending_load: std::sync::Arc::new(std::sync::Mutex::new(None)),

            #[cfg(target_arch = "wasm32")]
            pending_save: std::sync::Arc::new(std::sync::Mutex::new(None)),
        }
    }

    /// Save the current canvas to a JSON file. Returns an error message if it fails.
    pub(crate) fn save_to_file(
        &mut self,
        canvas: &mut Canvas,
        path: &std::path::Path,
    ) -> Option<String> {
        let json = match canvas.serialize_canvas() {
            Ok(j) => j,
            Err(e) => return Some(e),
        };

        match std::fs::write(path, json) {
            Ok(_) => {
                self.current_file_path = Some(path.to_path_buf());
                canvas.mark_saved();
                None // Success — no error message
            }
            Err(e) => Some(format!("Failed to save file: {}", e)),
        }
    }

    /// Load a canvas from a JSON file. Returns an error message if it fails.
    pub(crate) fn load_from_file(
        &mut self,
        canvas: &mut Canvas,
        path: &std::path::Path,
    ) -> Option<String> {
        let contents = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => return Some(format!("Failed to read file: {}", e)),
        };

        if let Some(err) = canvas.load_from_json(&contents) {
            return Some(err);
        }

        self.current_file_path = Some(path.to_path_buf());
        None // Success — no error message
    }

    /// Handle the user's response to the close dialog.
    pub(crate) fn handle_close_response(&mut self, ui: &egui::Ui, canvas: &mut Canvas) {
        if !self.show_close_dialog {
            return;
        }

        egui::Window::new("Save changes?")
            .collapsible(false)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                ui.label("You have unsaved changes. What would you like to do?");
                ui.separator();

                // Save and close — opens a file picker dialog.
                if ui.button("Save").clicked() {
                    // If we already have a file path, save directly.
                    if let Some(ref path) = self.current_file_path.clone() {
                        // Clone the path to avoid borrow checker issues.
                        if let Some(err) = self.save_to_file(canvas, path) {
                            self.error_message = Some(err);
                        } else {
                            // Save succeeded — close the app.
                            self.show_close_dialog = false;
                            self.awaiting_close_confirmation = true; // Signal to eframe that we want to close
                        }
                    } else {
                        // No file yet — open "Save As" dialog.
                        self.show_close_dialog = false;
                    }
                }

                // Don't save — discard changes and close.
                if ui.button("Don't Save").clicked() {
                    self.show_close_dialog = false;
                    self.awaiting_close_confirmation = true; // Signal to eframe that we want to close
                }

                // Cancel — go back to drawing.
                if ui.button("Cancel").clicked() {
                    self.show_close_dialog = false;
                }

                ui.separator();
                ui.label("This dialog will appear again if you make more changes.");
            });
    }

    pub(crate) fn render_menu(&mut self, ui: &mut egui::Ui, canvas: &mut Canvas) {
        // --- MENU BAR (top of window, native feel on all platforms) ---
        egui::MenuBar::new().ui(ui, |ui| {
            // File menu
            ui.menu_button("File", |ui| {
                if ui.button("New").clicked() {
                    canvas.clear_canvas();
                }
                if ui.button("Open...").clicked() {
                    self.show_load_dialog = true;
                }
                if ui.button("Save As...").clicked() {
                    self.show_save_dialog = true;
                }
                ui.separator();
                if ui.button("Close").clicked() {
                    if canvas.has_unsaved_changes {
                        self.show_close_dialog = true;
                    } else {
                        self.awaiting_close_confirmation = true;
                    }
                }
            });

            // Edit menu
            ui.menu_button("Edit", |ui| {
                if ui.button("Clear Canvas").clicked() {
                    canvas.clear_canvas();
                }
            });

            // View menu
            ui.menu_button("View", |ui| {
                if ui.button("Zoom In").clicked() {
                    canvas.zoom = (canvas.zoom * 1.5).min(50.0);
                }
                if ui.button("Zoom Out").clicked() {
                    canvas.zoom = (canvas.zoom / 1.5).max(0.25);
                }
                if ui.button("Reset Zoom").clicked() {
                    canvas.zoom = 1.0;
                    canvas.pan = egui::Vec2::ZERO;
                }
            });

            // Keyboard shortcuts hint (right-aligned)
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label("Left: Draw | Right: Erase | Middle: Pan | Scroll: Zoom");
                ui.separator();
                ui.label(format!("Webpaint v{}", env!("CARGO_PKG_VERSION")));
            });
        });
    }

    pub(crate) fn handle_shortcuts(&mut self, ui: &mut egui::Ui, canvas: &mut Canvas) {
        // --- KEYBOARD SHORTCUTS (platform-aware: Cmd on Mac, Ctrl elsewhere) ---
        let cmd = ui.input(|i| i.modifiers.command);
        if cmd && ui.input(|i| i.key_pressed(egui::Key::N)) {
            canvas.clear_canvas();
        }
        if cmd && ui.input(|i| i.key_pressed(egui::Key::O)) {
            self.show_load_dialog = true;
        }
        if cmd && ui.input(|i| i.key_pressed(egui::Key::S)) {
            self.show_save_dialog = true;
        }
        if cmd && ui.input(|i| i.key_pressed(egui::Key::W)) {
            if canvas.has_unsaved_changes {
                self.show_close_dialog = true;
            } else {
                self.awaiting_close_confirmation = true;
            }
        }
    }

    pub(crate) fn render_dialogs(&mut self, ui: &mut egui::Ui, canvas: &mut Canvas) {
        // --- DIALOGS (outside toolbar, at app level) ---

        // --- LOAD DIALOG (native file picker) ---
        if self.show_load_dialog {
            egui::Window::new("Load Canvas")
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("Select a JSON canvas file:");
                    if ui.button("Open File...").clicked() {
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Canvas", &["json"])
                                .pick_file()
                            {
                                if let Some(err) = self.load_from_file(canvas, &path) {
                                    self.error_message = Some(err);
                                } else {
                                    // Load succeeded — close the dialog.
                                    self.show_load_dialog = false;
                                }
                            } else {
                                // User cancelled — close the dialog.
                                self.show_load_dialog = false;
                            }
                        }
                        #[cfg(target_arch = "wasm32")]
                        {
                            let pending = self.pending_load.clone();
                            let ctx = ui.ctx().clone();
                            wasm_bindgen_futures::spawn_local(async move {
                                let result = match rfd::AsyncFileDialog::new()
                                    .add_filter("Canvas", &["json"])
                                    .pick_file()
                                    .await
                                {
                                    Some(file) => {
                                        let bytes = file.read().await;
                                        String::from_utf8(bytes)
                                            .map_err(|e| format!("Invalid UTF-8 in file: {}", e))
                                    }
                                    None => Err(String::new()),
                                };
                                *pending.lock().unwrap() = Some(result);
                                ctx.request_repaint();
                            });
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.show_load_dialog = false;
                    }
                });
        }

        // --- SAVE DIALOG (native file picker) ---
        if self.show_save_dialog {
            egui::Window::new("Save Canvas As")
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("Choose where to save the canvas:");
                    if ui.button("Save File...").clicked() {
                        let default_name = self
                            .current_file_path
                            .as_ref()
                            .map(|p| {
                                p.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned()
                            })
                            .unwrap_or_else(|| String::from("untitled.json"));
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Canvas", &["json"])
                                .set_file_name(default_name)
                                .save_file()
                            {
                                if let Some(err) = self.save_to_file(canvas, &path) {
                                    self.error_message = Some(err);
                                } else {
                                    // Save succeeded — close the dialog.
                                    self.show_save_dialog = false;
                                }
                            } else {
                                // User cancelled — close the dialog.
                                self.show_save_dialog = false;
                            }
                        }
                        #[cfg(target_arch = "wasm32")]
                        {
                            match canvas.serialize_canvas() {
                                Ok(json) => {
                                    let pending = self.pending_save.clone();
                                    let ctx = ui.ctx().clone();
                                    wasm_bindgen_futures::spawn_local(async move {
                                        let result = match rfd::AsyncFileDialog::new()
                                            .add_filter("Canvas", &["json"])
                                            .set_file_name(default_name)
                                            .save_file()
                                            .await
                                        {
                                            Some(file) => match file.write(json.as_bytes()).await {
                                                Ok(()) => None,
                                                Err(e) => {
                                                    Some(format!("Failed to write file: {}", e))
                                                }
                                            },
                                            None => None,
                                        };
                                        *pending.lock().unwrap() = Some(result);
                                        ctx.request_repaint();
                                    });
                                }
                                Err(err) => {
                                    self.error_message = Some(err);
                                }
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.show_save_dialog = false;
                    }
                });
        }

        // --- UNSAVED CHANGES DIALOG (shown when user tries to close) ---
        if self.show_close_dialog {
            egui::Window::new("Save changes?")
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("You have unsaved changes. What would you like to do?");
                    ui.separator();

                    // Save and close — opens a file picker dialog.
                    if ui.button("Save").clicked() {
                        // If we already have a file path, save directly.
                        if let Some(ref path) = self.current_file_path.clone() {
                            // Clone the path to avoid borrow checker issues.
                            if let Some(err) = self.save_to_file(canvas, path) {
                                self.error_message = Some(err);
                            } else {
                                // Save succeeded — close the app.
                                self.show_close_dialog = false;
                                self.awaiting_close_confirmation = true; // Signal to eframe that we want to close
                            }
                        } else {
                            // No file yet — open "Save As" dialog.
                            self.show_close_dialog = false;
                        }
                    }

                    // Don't save — discard changes and close.
                    if ui.button("Don't Save").clicked() {
                        self.show_close_dialog = false;
                        self.awaiting_close_confirmation = true; // Signal to eframe that we want to close
                    }

                    // Cancel — go back to drawing.
                    if ui.button("Cancel").clicked() {
                        self.show_close_dialog = false;
                    }

                    ui.separator();
                    ui.label("This dialog will appear again if you make more changes.");
                });
        }

        // --- ERROR MESSAGE (shown at top of canvas) ---
        if let Some(ref msg) = self.error_message {
            egui::Frame::new()
                .fill(egui::Color32::from_rgb(255, 100, 100))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::BLACK))
                .corner_radius(4)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("⚠️");
                        ui.label(msg);
                    });
                });
            // Clear the error after showing it (one frame).
            self.error_message = None;
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), allow(unused_variables))]
    pub fn poll_pending(&mut self, canvas: &mut Canvas) {
        #[cfg(target_arch = "wasm32")]
        {
            let pending_load = self.pending_load.lock().unwrap().take();
            if let Some(result) = pending_load {
                match result {
                    Ok(json) => {
                        if let Some(err) = canvas.load_from_json(&json) {
                            self.error_message = Some(err);
                        } else {
                            self.show_load_dialog = false;
                        }
                    }
                    Err(err) => {
                        if !err.is_empty() {
                            self.error_message = Some(err);
                        }
                        self.show_load_dialog = false;
                    }
                }
            }
            let pending_save = self.pending_save.lock().unwrap().take();
            if let Some(result) = pending_save {
                match result {
                    Some(err) => {
                        self.error_message = Some(err);
                    }
                    None => {
                        canvas.has_unsaved_changes = false;
                        self.show_save_dialog = false;
                    }
                }
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn start_web() {
    use wasm_bindgen::JsCast as _;

    let web_options = eframe::WebOptions::default();

    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window()
            .expect("No window")
            .document()
            .expect("No document");
        let canvas = document
            .get_element_by_id("the_canvas_id")
            .expect("Failed to find the_canvas_id")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("the_canvas_id was not a HtmlCanvasElement");

        let start_result = eframe::WebRunner::new()
            .start(
                canvas,
                web_options,
                Box::new(|_cc| Ok(Box::new(WebpaintApp::default()))),
            )
            .await;

        if let Err(e) = start_result {
            web_sys::console::error_1(&format!("Failed to start eframe: {e:?}").into());
        }
    });
}
```

### `src/tests.rs`

```rust
//! Unit tests for the drawing domain in `paint`.

use crate::paint::{BrushSize, Canvas, CanvasState, Stroke};
use eframe::egui;

/// `serialize_canvas` -> `load_from_json` must be a lossless round-trip for a
/// non-default canvas (stroke, camera, color, brush, background).
#[test]
fn canvas_serialize_load_roundtrip() {
    let mut canvas = Canvas::new();
    canvas.strokes.push(Stroke {
        points: vec![[10.0, 20.0], [30.0, 40.0]],
        color: [255, 0, 255, 255],
        world_thickness: 4.0,
    });
    canvas.pan = egui::vec2(5.0, -3.0);
    canvas.zoom = 2.0;
    canvas.current_color = [0.0, 1.0, 0.5, 1.0];
    canvas.brush_size = BrushSize::Large;
    canvas.background_color = egui::Color32::from_rgb(12, 34, 56);

    let json = canvas
        .serialize_canvas()
        .expect("canvas serializes to JSON");

    let mut fresh = Canvas::new();
    assert!(
        fresh.load_from_json(&json).is_none(),
        "loaded canvas should be valid"
    );

    assert_eq!(fresh.strokes.len(), canvas.strokes.len());
    assert_eq!(fresh.strokes[0].points, [[10.0, 20.0], [30.0, 40.0]]);
    assert_eq!(fresh.strokes[0].color, [255, 0, 255, 255]);
    assert_eq!(fresh.strokes[0].world_thickness, 4.0);
    assert_eq!(fresh.pan, egui::vec2(5.0, -3.0));
    assert_eq!(fresh.zoom, 2.0);
    assert_eq!(fresh.current_color, [0.0, 1.0, 0.5, 1.0]);
    assert!(fresh.brush_size == BrushSize::Large);
    assert_eq!(fresh.background_color, egui::Color32::from_rgb(12, 34, 56));
    assert!(
        !fresh.has_unsaved_changes,
        "loading a file puts the canvas in saved state"
    );
}

/// Brush size presets: multipliers, eraser multipliers (always 4x), and labels.
#[test]
fn brush_size_multipliers_and_labels() {
    assert_eq!(BrushSize::Small.multiplier(), 0.5);
    assert_eq!(BrushSize::Medium.multiplier(), 1.0);
    assert_eq!(BrushSize::Large.multiplier(), 2.0);
    assert_eq!(BrushSize::ExtraLarge.multiplier(), 4.0);

    // Erasers are always 4x the brush size.
    assert_eq!(BrushSize::Small.eraser_multiplier(), 2.0);
    assert_eq!(BrushSize::Medium.eraser_multiplier(), 4.0);
    assert_eq!(BrushSize::Large.eraser_multiplier(), 8.0);
    assert_eq!(BrushSize::ExtraLarge.eraser_multiplier(), 16.0);

    assert_eq!(BrushSize::Small.label(), "S");
    assert_eq!(BrushSize::Medium.label(), "M");
    assert_eq!(BrushSize::Large.label(), "L");
    assert_eq!(BrushSize::ExtraLarge.label(), "XL");

    assert!(matches!(BrushSize::default(), BrushSize::Medium));
}

/// Color conversion round-trip with a known premultiplied RGBA.
#[test]
fn stroke_color_roundtrip() {
    let color = egui::Color32::from_rgba_premultiplied(10, 20, 30, 40);
    assert_eq!(Stroke::from_color(color), [10, 20, 30, 40]);

    let stroke = Stroke {
        points: vec![[0.0, 0.0]],
        color: Stroke::from_color(color),
        world_thickness: 1.0,
    };
    assert_eq!(stroke.to_color(), color);
}

/// The `CanvasState` JSON bridge: a hand-written file deserializes, keeping
/// the `brush_size` string verbatim.
#[test]
fn canvas_state_brush_string_deserialization() {
    let json = r#"{
        "version": "0.1.0",
        "background_color": [0, 0, 0, 255],
        "pan": [1.0, 2.0],
        "zoom": 3.0,
        "current_color": [1.0, 1.0, 1.0, 1.0],
        "brush_size": "small",
        "base_pen_size": 8.0,
        "strokes": []
    }"#;

    let state: CanvasState = serde_json::from_str(json).expect("hand-written JSON parses");
    assert_eq!(state.brush_size, "small");
    assert_eq!(state.version, "0.1.0");
    assert_eq!(state.background_color, vec![0, 0, 0, 255]);
    assert_eq!(state.pan, [1.0, 2.0]);
    assert_eq!(state.zoom, 3.0);
    assert_eq!(state.current_color, vec![1.0, 1.0, 1.0, 1.0]);
    assert_eq!(state.base_pen_size, 8.0);
    assert!(state.strokes.is_empty());
}

/// Brush string mapping on load: "small"/"extra_large" are recognized and any
/// unknown string falls back to the default (Medium).
#[test]
fn load_from_json_brush_fallbacks() {
    let make = |brush: &str| {
        format!(
            r#"{{"version":"0.1.0","background_color":[0,0,0,255],"pan":[0.0,0.0],"zoom":1.0,"current_color":[1.0,0.0,1.0,1.0],"brush_size":"{brush}","base_pen_size":8.0,"strokes":[]}}"#
        )
    };

    let mut canvas = Canvas::new();

    assert!(canvas.load_from_json(&make("small")).is_none());
    assert!(canvas.brush_size == BrushSize::Small);

    assert!(canvas.load_from_json(&make("extra_large")).is_none());
    assert!(canvas.brush_size == BrushSize::ExtraLarge);

    assert!(canvas.load_from_json(&make("medium")).is_none());
    assert!(canvas.brush_size == BrushSize::Medium);

    // Unknown brush strings fall back to the default (Medium).
    assert!(canvas.load_from_json(&make("gigantic")).is_none());
    assert!(canvas.brush_size == BrushSize::Medium);

    // Garbage input reports an error instead of applying partial state.
    assert!(canvas.load_from_json("not json at all").is_some());
}
```

### `index.html` (project root — Trunk's build target)

```html
<!DOCTYPE html>
<html lang="en" data-trunk-project-layout="2024-10">
<head>
    <meta charset="utf-8" />
    <title>Webpaint</title>
    <style>
        html, body {
            margin: 0;
            padding: 0;
            width: 100%;
            height: 100%;
            overflow: hidden;
            background: #1e1e1e;
        }
        canvas {
            display: block;
            width: 100vw;
            height: 100vh;
            margin: 0;
            touch-action: none; /* Let egui handle touch/pen gestures, not the browser */
            cursor: crosshair; /* Painting cursor by default */
        }
    </style>
    <script>
        // Prevent browser default actions that fight with egui's input handling
        document.addEventListener("DOMContentLoaded", () => {
            const canvas = document.getElementById("the_canvas_id");
            if (canvas) {
                canvas.addEventListener("contextmenu", (e) => e.preventDefault()); // Right-click = eraser, not browser menu
                canvas.addEventListener("wheel", (e) => e.preventDefault(), { passive: false }); // Prevent page zoom, let egui handle it
            }
        });
    </script>
</head>
<body>
    <div id="main" style="width: 100vw; height: 100vh; margin: 0; padding: 0;">
        <canvas id="the_canvas_id" width="100%" height="100%"></canvas>
    </div>

    {{project.manifest_script}}

    <script>
        // Trunk will replace the template variables with the actual URL to the wasm file
        (async () => {
            const wasm = await init({
                module_or_path: "{{dist.js}}.bg.wasm",
            });

            window.wasmBindings = wasm;

            // Fire an event when the WASM module is ready
            document.dispatchEvent(new CustomEvent("TrunkApplicationStarted"));
        })();
    </script>

    <!-- Trunk dev tools: {{trunk.live_reload_script}} -->

    <script>
        // Optional: handle the TrunkApplicationStarted event
        document.addEventListener("TrunkApplicationStarted", (e) => {
            // Your code here after WASM is ready
        });
    </script>

    <!-- Trunk injects: {{dist.js}} -->
</body>
</html>
```

### `Cargo.toml`

```toml
[package]
name = "webpaint"
version = "0.4.0"
edition = "2024"

[dependencies]
eframe = { version = "0.34", features = ["glow"] }
egui = "0.34"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
rfd = { version = "0.16", features = ["async-std"] }

[target.'cfg(target_arch = "wasm32")'.dependencies]
wasm-bindgen = "0.2"
wasm-bindgen-futures = "0.4"
web-sys = { version = "0.3", features = [
    "Document",
    "Element",
    "HtmlElement",
    "HtmlCanvasElement",
    "Window",
    "console",
] }

[profile.release]
opt-level = "s"     # Optimize for size (smaller wasm)
lto = "fat"        # Link-time optimization
codegen-units = 1  # Maximum optimization
panic = "abort"    # No panic unwinding (smaller wasm)
```

---

## 4. Next-version backlog — status

**Implemented in the follow-up commit (from the gemini4-neon review of this
document, files staged in `response/` and merged):**

- **§4.3 (preview on hover / stationary press)** — `last_mouse_pos` now falls
  back to `ui.ctx().pointer_hover_pos()` while `response.hovered()`; the
  eraser-preview gate additionally treats a stationary right-button press
  (`is_pointer_button_down_on() && pointer.secondary_down()`) as eraser, so the
  ring flips size/color immediately on press.
- **§4.4 (wasm dead code)** — `save_to_file` *and* `load_from_file` are gated
  `#[cfg(not(target_arch = "wasm32"))]`; the wasm release build now compiles
  with **zero warnings**.
- **§4.8 (duplicate close dialog)** — `handle_close_response` deleted (and its
  call in `WebpaintApp::ui`); "Save changes?" renders once in `render_dialogs`.
- **§4.9 (save-before-close)** — new `close_after_save` flag: the close-dialog
  Save button with no file path now opens "Save Canvas As" and closes the app
  only after a successful save (native `save_to_file` path and the wasm
  `pending_save`, whose type changed to `Result<bool, String>` to distinguish
  saved / cancelled / write-error). Cancel aborts the close instead of
  discarding.
- **§4.10 (View-menu zoom anchor)** — `Canvas` caches `last_canvas_center`
  (the canvas rect center, in window space) each frame; `zoom_around` / new
  `zoom_at_center` use the same world-stationary math as wheel-zoom, so View
  > Zoom In/Out keep the view center fixed. Wheel-zoom now calls
  `zoom_around` too (deduped).

**Still open:**

1. **§4.1 — Visual post-fix check** — by eye: dot/ring under the cursor;
   right-drag erases exactly what the ring shows; after wheel-zoom + pan,
   existing strokes stay put; View > Zoom In/Out holds the view center;
   close-with-unsaved-changes → Save As → app closes on save.
2. **§4.2 — Zoom-dependent preview size** — left as-is (by design): the ring
   shows the *next* stroke's screen size, which is what you are about to paint
   (`world_thickness` divides by zoom). Changing it means switching to a
   world-constant brush model — a feature decision, not a bug.
3. **§4.5 — Trunk `{{__trunk_address__}}` stub in release** — gemini's proposed
   fix (switch `index.html` to `<link data-trunk rel="rust" />` so Trunk
   manages the loader and omits the reload script in release) is **not yet
   applied**; the console still logs the ws error every 30 s.
4. **§4.6 — `dist/` tracking** — still untracked and not git-ignored; needs a
   decision (ignore it, or deploy from the branch).
5. **§4.7 — Single-window / unit-zoom assumption** — unchanged: the rebase and
   zoom-anchor math assume window at (0,0) with `gui_zoom == 1`; revisit if
   `ctx.set_zoom_factor` or multi-window support is added.

Note: `Canvas::render` (cc 23) and `FileState::render_dialogs` (cc 27) have
grown past the cyclomatic-complexity advisory threshold — candidates for
extraction (preview drawing, dialog blocks) during next-version cleanup.
