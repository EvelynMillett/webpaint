use eframe::egui::{self};

/// Base pen size in screen-space pixels. This is the "1x" brush — everything
/// else is a multiplier of this value, so zooming doesn't make the pen shrink.
pub const BASE_PEN_SIZE: f32 = 8.0;

/// Brush size presets. Using an enum instead of raw f32s avoids float-comparison
/// bugs in the UI (e.g. `current_size == size` failing due to precision drift)
/// and makes the toolbar selection unambiguous.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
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

    // Cached center of the canvas rect in painter/window space, used as the
    // anchor for View > Zoom In / Zoom Out.
    pub(crate) last_canvas_center: Option<egui::Pos2>,

    // Current tool state — brush size as an enum (no float-comparison bugs!)
    pub(crate) brush_size: BrushSize,

    // The constant screen-space size of the pen at 1x zoom.
    pub(crate) base_pen_size: f32,

    // Track the last mouse position for pen preview rendering.
    pub(crate) last_mouse_pos: Option<egui::Pos2>,

    // Wheel-direction sign for scroll zoom: -1 on macOS (browsers report the
    // mouse-wheel sign flipped there), +1 elsewhere. See web::wheel_sign.
    pub(crate) wheel_sign: f32,

    // --- PERSISTENCE STATE ---
    /// Whether the canvas has been modified since last save/load.
    /// If true and user tries to close, we prompt to save first.
    pub(crate) has_unsaved_changes: bool,

    pub(crate) config: crate::config::ProgramConfig,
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
            last_canvas_center: None,
            brush_size: BrushSize::default(), // Medium — the sensible default

            base_pen_size: BASE_PEN_SIZE,
            last_mouse_pos: None, // No mouse position until the user moves it
            wheel_sign: 1.0,      // Overridden from the platform in web::wheel_sign

            // --- PERSISTENCE STATE ---
            has_unsaved_changes: false,

            config: crate::config::ProgramConfig::default(),
        }
    }

    /// Create a canvas configured by `ProgramConfig` (.env / environment overrides).
    pub fn from_config(cfg: &crate::config::ProgramConfig) -> Self {
        let mut canvas = Self::new();
        canvas.brush_size = cfg.default_brush;
        canvas.background_color = cfg.default_background_color;
        canvas.config = cfg.clone();
        if let Some(ref presets) = cfg.preset_colors
            && let Some((_, first_color)) = presets.first()
        {
            canvas.set_color_from_u8(*first_color);
        }
        canvas
    }

    /// Scale zoom by `factor` while keeping the world point under `anchor`
    /// (in painter/window space) stationary on screen.
    pub fn zoom_around(&mut self, factor: f32, anchor: egui::Pos2) {
        let world_anchor = (anchor.to_vec2() - self.pan) / self.zoom;
        self.zoom = (self.zoom * factor).clamp(0.25, 50.0);
        self.pan = anchor.to_vec2() - world_anchor * self.zoom;
    }

    /// Scale zoom by `factor` anchored at the center of the canvas viewport.
    pub fn zoom_at_center(&mut self, factor: f32) {
        if let Some(center) = self.last_canvas_center {
            self.zoom_around(factor, center);
        } else {
            self.zoom = (self.zoom * factor).clamp(0.25, 50.0);
        }
    }

    /// Set the wheel-direction sign for scroll zoom (see `web::wheel_sign`).
    pub fn set_wheel_sign(&mut self, sign: f32) {
        self.wheel_sign = sign;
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

    /// Reset the camera to the identity view (and flag the document changed,
    /// since the camera is part of the serialized state).
    pub fn reset_view(&mut self) {
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
        self.mark_modified();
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
            if let Some(ref presets) = self.config.preset_colors {
                ui.label("Colors:");
                for (name, color) in presets.clone() {
                    let is_selected = self.is_color_selected(color);
                    if ui.selectable_label(is_selected, name).clicked() {
                        self.set_color_from_u8(color);
                    }
                }
            } else {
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
            }

            // Custom color picker — inline swatch that opens a full picker on click (omitted if hide_color_picker).
            if !self.config.hide_color_picker {
                ui.color_edit_button_rgba_unmultiplied(&mut self.current_color);
            }

            if !self.config.hide_size_selection {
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

                self.last_canvas_center = Some(response.rect.center());

                // --- POINTER COORDINATES ---
                // Response pointer positions and the painter share the
                // response layer's coordinate space. Use them directly; adding
                // the rect origin (the 0.33-era assumption) shifted every click
                // down by the menu+toolbar height — fixed in 0.4.5.

                // Use the latest context hover position filtered by the canvas rect
                // (avoiding layout-pass `hovered()` lag at high polling rates like 250Hz+)
                // or fall back to interaction pointer position when dragging out.
                let pointer_pos = ui
                    .ctx()
                    .pointer_hover_pos()
                    .filter(|pos| response.rect.contains(*pos))
                    .or_else(|| response.interact_pointer_pos());
                self.last_mouse_pos = pointer_pos;

                if pointer_pos.is_some() || response.is_pointer_button_down_on() {
                    ui.ctx().request_repaint();
                }

                // --- INPUT HANDLING ---
                if let Some(mouse_pos) = pointer_pos {
                    // Convert screen coordinates → world coordinates.
                    // This is the inverse of the render transform, so drawing
                    // happens in a coordinate system independent of zoom/pan.
                    let world_pos = (mouse_pos.to_vec2() - self.pan) / self.zoom;
                    let pos = egui::pos2(world_pos.x, world_pos.y);

                    // Determine what tool we're using and at what size.
                    // `dragged_by` requires a non-zero drag delta, which a
                    // stationary click never produces — also accept a plain
                    // button press on the canvas so a single click paints a dot.
                    let buttons =
                        ui.input(|i| (i.pointer.primary_down(), i.pointer.secondary_down()));
                    let (size_mult, is_eraser) = if response
                        .dragged_by(egui::PointerButton::Secondary)
                        || (response.hovered() && buttons.1)
                    {
                        // Right-click = eraser, scaled up for convenience.
                        (self.brush_size.eraser_multiplier(), true)
                    } else if response.dragged_by(egui::PointerButton::Primary)
                        || (response.hovered() && buttons.0)
                    {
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

                // Double-click on the canvas resets the view.
                if response.double_clicked() {
                    self.reset_view();
                }

                // --- SCROLL WHEEL / PINCH = ZOOM AROUND THE CURSOR ---
                //
                // The wheel delta is normalized per unit (a mouse reports
                // Line/Page, a trackpad reports Pixel) so every device zooms
                // at the same rate, and the scale is exponential: a given
                // amount of scrolling multiplies the view the same way at 1x
                // as at 20x. `wheel_sign` flips the delta on macOS, where
                // browsers report the mouse-wheel sign inverted, so
                // "scroll up = zoom in" holds on every platform.
                let (wheel_px, pinch) = ui.input(|i| {
                    let mut wheel_px = 0.0_f32;
                    let mut pinch = 1.0_f32;
                    for event in &i.raw.events {
                        match event {
                            egui::Event::MouseWheel { unit, delta, .. } => {
                                let px = match unit {
                                    egui::MouseWheelUnit::Point => delta.y,
                                    egui::MouseWheelUnit::Line => delta.y * 30.0,
                                    egui::MouseWheelUnit::Page => delta.y * 100.0,
                                };
                                wheel_px += px;
                            }
                            // Ctrl+wheel / trackpad pinch arrives pre-scaled
                            // by the platform layer (eframe tunes the speed),
                            // so it is folded in as-is.
                            egui::Event::Zoom(factor) => pinch *= factor,
                            _ => {}
                        }
                    }
                    (wheel_px, pinch)
                });

                let zoom_factor = if wheel_px != 0.0 {
                    (-wheel_px * self.wheel_sign * 0.0022).exp().clamp(0.5, 2.0)
                } else {
                    1.0
                };

                if zoom_factor != 1.0 || pinch != 1.0 {
                    // Anchor at the cursor; if the pointer is outside the window
                    // (no hover position), fall back to the canvas center.
                    let anchor = ui.ctx().pointer_hover_pos().or(self.last_canvas_center);
                    if let Some(anchor) = anchor {
                        self.zoom_around(zoom_factor * pinch, anchor);
                    }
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
                        // Multi-point stroke: draw a connected line with round end-caps
                        // matching the circular brush (egui::Shape::line uses flat caps).
                        let color = stroke.to_color();
                        let cap_radius = screen_thickness / 2.0;
                        painter.add(egui::Shape::line(
                            screen_points.clone(),
                            egui::Stroke::new(screen_thickness, color),
                        ));
                        painter.circle_filled(screen_points[0], cap_radius, color);
                        painter.circle_filled(
                            *screen_points
                                .last()
                                .expect("multi-point stroke has endpoints"),
                            cap_radius,
                            color,
                        );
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
                    // render as: eraser drags (or stationary right-button presses)
                    // use the 4x eraser multiplier.
                    let is_eraser = response.dragged_by(egui::PointerButton::Secondary)
                        || (response.is_pointer_button_down_on()
                            && ui.input(|i| i.pointer.secondary_down()));
                    let size_mult = if is_eraser {
                        self.brush_size.eraser_multiplier()
                    } else {
                        self.brush_size.multiplier()
                    };
                    let preview_radius = self.base_pen_size * size_mult / 2.0;
                    let preview_color = if is_eraser {
                        self.background_color.linear_multiply(0.3)
                    } else {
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
