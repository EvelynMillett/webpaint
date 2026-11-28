use eframe::egui::{self};

/// Base pen size in screen-space pixels. This is the "1x" brush — everything
/// else is a multiplier of this value, so zooming doesn't make the pen shrink.
const BASE_PEN_SIZE: f32 = 8.0;

/// Brush size presets. Using an enum instead of raw f32s avoids float-comparison
/// bugs in the UI (e.g. `current_size == size` failing due to precision drift)
/// and makes the toolbar selection unambiguous.
#[derive(Clone, Copy, PartialEq, Default)]
enum BrushSize {
    Small,      // fine detail work
    #[default]
    Medium,     // the default, comfortable for most drawing
    Large,      // broad strokes and fills
    ExtraLarge, // big shapes and backgrounds
}

impl BrushSize {
    /// Returns the multiplier for this size relative to BASE_PEN_SIZE.
    fn multiplier(self) -> f32 {
        match self {
            Self::Small => 0.5,
            Self::Medium => 1.0,
            Self::Large => 2.0,
            Self::ExtraLarge => 4.0,
        }
    }

    /// Returns the eraser multiplier (erasers are always bigger for QoL).
    fn eraser_multiplier(self) -> f32 {
        self.multiplier() * 4.0 // eraser is always 4x the brush size
    }

    /// Human-readable label for the UI.
    fn label(self) -> &'static str {
        match self {
            Self::Small => "S",
            Self::Medium => "M",
            Self::Large => "L",
            Self::ExtraLarge => "XL",
        }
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

/// Represents a single continuous brush stroke.
/// Serializable to JSON for persistence — each point stored as [x, y] floats,
/// color stored as [u8; 4] RGBA for serde compatibility.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Stroke {
    points: Vec<[f32; 2]>, // Stored in world coordinates as [x, y] pairs
    color: [u8; 4],        // RGBA as u8 values (Color32 doesn't implement serde)
    world_thickness: f32,  // Stored relative to the zoom level when drawn
}

impl Stroke {
    /// Convert egui's Color32 to our serialized format.
    fn from_color(color: egui::Color32) -> [u8; 4] {
        color.to_array()
    }

    /// Convert our serialized color back to egui's Color32.
    fn to_color(&self) -> egui::Color32 {
        let [r, g, b, a] = self.color;
        egui::Color32::from_rgba_premultiplied(r, g, b, a)
    }
}

// TODO: break up abstraction between "canvas" and application, as you will eventually render more than one screen maybe...
struct WebpaintApp {
    strokes: Vec<Stroke>,
    current_stroke: Option<Stroke>,

    // Color stored as [f32; 4] (RGBA in 0..1 range) — this is what egui's
    // color picker widget works with natively. We convert to Color32 only
    // when rendering strokes, avoiding repeated conversions every frame.
    current_color: [f32; 4],

    background_color: egui::Color32,

    // Camera / Canvas State
    pan: egui::Vec2,
    zoom: f32,

    // Current tool state — brush size as an enum (no float-comparison bugs!)
    brush_size: BrushSize,

    // The constant screen-space size of the pen at 1x zoom.
    base_pen_size: f32,

    // Track the last mouse position for pen preview rendering.
    last_mouse_pos: Option<egui::Pos2>,

    // --- PERSISTENCE STATE ---
    /// Path to the currently loaded file (if any). Used for "Save" vs "Save As".
    current_file_path: Option<std::path::PathBuf>,

    /// Whether the canvas has been modified since last save/load.
    /// If true and user tries to close, we prompt to save first.
    has_unsaved_changes: bool,

    /// Whether the user has confirmed they want to close (bypassing the unsaved prompt).
    /// Set to true after user clicks "Save" or "Don't Save" in the close dialog.
    awaiting_close_confirmation: bool,

    /// Whether we're currently showing the "unsaved changes" dialog.
    show_close_dialog: bool,

    /// The error message to display (if any). Cleared after one frame.
    error_message: Option<String>,

    /// Whether we're currently showing the "Load" file picker dialog.
    show_load_dialog: bool,

    /// Whether we're currently showing the "Save As" file picker dialog.
    show_save_dialog: bool,

    #[cfg(target_arch = "wasm32")]
    pending_load: std::sync::Arc<std::sync::Mutex<Option<Result<String, String>>>>,

    #[cfg(target_arch = "wasm32")]
    pending_save: std::sync::Arc<std::sync::Mutex<Option<Option<String>>>>,
}

impl WebpaintApp {
    /// Convert our internal [f32; 4] (RGBA in 0..1) to egui's Color32.
    /// Called only when rendering — avoids repeated conversions every frame.
    fn current_color_u8(&self) -> egui::Color32 {
        let [r, g, b, a] = self.current_color;
        egui::Color32::from_rgba_premultiplied(
            (r * 255.0) as u8,
            (g * 255.0) as u8,
            (b * 255.0) as u8,
            (a * 255.0) as u8,
        )
    }

    /// Check if the current color matches a given Color32 (for palette selection).
    fn is_color_selected(&self, color: egui::Color32) -> bool {
        self.current_color_u8() == color
    }

    /// Set the current color from a Color32 (palette button click).
    fn set_color_from_u8(&mut self, color: egui::Color32) {
        let [r, g, b, a] = color.to_array();
        self.current_color = [
            r as f32 / 255.0,
            g as f32 / 255.0,
            b as f32 / 255.0,
            a as f32 / 255.0,
        ];
    }

    /// Mark the canvas as modified (user drew something).
    fn mark_modified(&mut self) {
        self.has_unsaved_changes = true;
    }

    /// Mark the canvas as saved (user clicked Save or loaded a file).
    fn mark_saved(&mut self) {
        self.has_unsaved_changes = false;
    }

    /// Clear all strokes and reset camera to default.
    fn clear_canvas(&mut self) {
        self.strokes.clear();
        self.current_stroke = None;
        self.pan = egui::Vec2::ZERO;
        self.zoom = 1.0;
        self.mark_modified(); // Clearing is a change that should be saved
    }

    /// Serialize the current canvas state to a pretty-printed JSON string.
    fn serialize_canvas(&self) -> Result<String, String> {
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

    /// Save the current canvas to a JSON file. Returns an error message if it fails.
    fn save_to_file(&mut self, path: &std::path::Path) -> Option<String> {
        let json = match self.serialize_canvas() {
            Ok(j) => j,
            Err(e) => return Some(e),
        };

        match std::fs::write(path, json) {
            Ok(_) => {
                self.current_file_path = Some(path.to_path_buf());
                self.mark_saved();
                None // Success — no error message
            }
            Err(e) => Some(format!("Failed to save file: {}", e)),
        }
    }

    /// Load a canvas from a JSON string. Returns an error message if it fails.
    fn load_from_json(&mut self, contents: &str) -> Option<String> {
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

    /// Load a canvas from a JSON file. Returns an error message if it fails.
    fn load_from_file(&mut self, path: &std::path::Path) -> Option<String> {
        let contents = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => return Some(format!("Failed to read file: {}", e)),
        };

        if let Some(err) = self.load_from_json(&contents) {
            return Some(err);
        }

        self.current_file_path = Some(path.to_path_buf());
        None // Success — no error message
    }

    /// Handle the user's response to the close dialog.
    fn handle_close_response(&mut self, ui: &egui::Ui) {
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
                        if let Some(err) = self.save_to_file(path) {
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
}

impl Default for WebpaintApp {
    fn default() -> Self {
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
            current_file_path: None,
            has_unsaved_changes: false,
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
}

/// Serializable canvas state — the bridge between our app and JSON files.
#[derive(serde::Serialize, serde::Deserialize)]
struct CanvasState {
    version: String,           // Webpaint version that created this file
    background_color: Vec<u8>, // RGBA as [u8; 4] serialized to Vec
    pan: [f32; 2],             // [x, y] camera position
    zoom: f32,                 // Current zoom level
    current_color: Vec<f32>,   // RGBA as [f32; 4] serialized to Vec
    brush_size: String,        // Serialized as string for human-readability
    base_pen_size: f32,        // Base pen size constant
    strokes: Vec<Stroke>,      // All completed strokes
}

impl eframe::App for WebpaintApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        #[cfg(target_arch = "wasm32")]
        {
            let pending_load = self.pending_load.lock().unwrap().take();
            if let Some(result) = pending_load {
                match result {
                    Ok(json) => {
                        if let Some(err) = self.load_from_json(&json) {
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
                        self.has_unsaved_changes = false;
                        self.show_save_dialog = false;
                    }
                }
            }
        }

        // --- MENU BAR (top of window, native feel on all platforms) ---
        egui::MenuBar::new().ui(ui, |ui| {
            // File menu
            ui.menu_button("File", |ui| {
                if ui.button("New").clicked() {
                    self.clear_canvas();
                }
                if ui.button("Open...").clicked() {
                    self.show_load_dialog = true;
                }
                if ui.button("Save As...").clicked() {
                    self.show_save_dialog = true;
                }
                ui.separator();
                if ui.button("Close").clicked() {
                    if self.has_unsaved_changes {
                        self.show_close_dialog = true;
                    } else {
                        self.awaiting_close_confirmation = true;
                    }
                }
            });

            // Edit menu
            ui.menu_button("Edit", |ui| {
                if ui.button("Clear Canvas").clicked() {
                    self.clear_canvas();
                }
            });

            // View menu
            ui.menu_button("View", |ui| {
                if ui.button("Zoom In").clicked() {
                    self.zoom = (self.zoom * 1.5).min(50.0);
                }
                if ui.button("Zoom Out").clicked() {
                    self.zoom = (self.zoom / 1.5).max(0.25);
                }
                if ui.button("Reset Zoom").clicked() {
                    self.zoom = 1.0;
                    self.pan = egui::Vec2::ZERO;
                }
            });

            // Keyboard shortcuts hint (right-aligned)
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label("Left: Draw | Right: Erase | Middle: Pan | Scroll: Zoom");
                ui.separator();
                ui.label(format!("Webpaint v{}", env!("CARGO_PKG_VERSION")));
            });
        });

        // --- KEYBOARD SHORTCUTS (platform-aware: Cmd on Mac, Ctrl elsewhere) ---
        let cmd = ui.input(|i| i.modifiers.command);
        if cmd && ui.input(|i| i.key_pressed(egui::Key::N)) {
            self.clear_canvas();
        }
        if cmd && ui.input(|i| i.key_pressed(egui::Key::O)) {
            self.show_load_dialog = true;
        }
        if cmd && ui.input(|i| i.key_pressed(egui::Key::S)) {
            self.show_save_dialog = true;
        }
        if cmd && ui.input(|i| i.key_pressed(egui::Key::W)) {
            if self.has_unsaved_changes {
                self.show_close_dialog = true;
            } else {
                self.awaiting_close_confirmation = true;
            }
        }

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
                                if let Some(err) = self.load_from_file(&path) {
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
                        let default_name = self.current_file_path.as_ref().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()).unwrap_or_else(|| String::from("untitled.json"));
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Canvas", &["json"])
                                .set_file_name(default_name)
                                .save_file()
                            {
                                if let Some(err) = self.save_to_file(&path) {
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
                            match self.serialize_canvas() {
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
                                                Err(e) => Some(format!("Failed to write file: {}", e)),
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
                            if let Some(err) = self.save_to_file(&path) {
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

        let canvas_size = ui.available_size();

        egui::Frame::canvas(ui.style())
            // This is where the background color lives.
            .fill(self.background_color)
            .show(ui, |ui| {
                let (response, painter) =
                    ui.allocate_painter(canvas_size, egui::Sense::click_and_drag());

                // Track mouse position for the pen preview circle.
                self.last_mouse_pos = response.interact_pointer_pos();

                // --- INPUT HANDLING ---
                if let Some(mouse_pos) = response.interact_pointer_pos() {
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

                if scroll_steps != 0.0 {
                    if let Some(mouse_pos) = ui.ctx().pointer_hover_pos() {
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
                    // The preview size matches what the stroke will actually render as.
                    let preview_radius = self.base_pen_size * self.brush_size.multiplier() / 2.0;

                    // Use a semi-transparent version of the current color (or background for eraser).
                    let preview_color = if response.dragged_by(egui::PointerButton::Secondary) {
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

        // --- WINDOW CLOSE HANDLING ---
        // Check if the user wants to close (via File > Close or system close button).
        if self.awaiting_close_confirmation {
            // Signal to eframe that we want to close.
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Handle the close dialog response.
        self.handle_close_response(ui);
    }
}
