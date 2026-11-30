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
