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

    /// Whether a pending "Save As" dialog was triggered from the close prompt
    /// and should close the app once the save succeeds.
    pub(crate) close_after_save: bool,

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

    /// Ok(true) = saved, Ok(false) = user cancelled, Err(msg) = write error.
    #[cfg(target_arch = "wasm32")]
    pub(crate) pending_save: std::sync::Arc<std::sync::Mutex<Option<Result<bool, String>>>>,
}

impl FileState {
    pub fn new() -> Self {
        Self {
            current_file_path: None,
            awaiting_close_confirmation: false,
            close_after_save: false,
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
    #[cfg(not(target_arch = "wasm32"))]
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
    #[cfg(not(target_arch = "wasm32"))]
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

    pub(crate) fn render_menu(&mut self, ui: &mut egui::Ui, canvas: &mut Canvas) {
        // --- MENU BAR (top of window, native feel on all platforms) ---
        egui::MenuBar::new().ui(ui, |ui| {
            // File menu (omitted if hide_file_menu is true)
            if !canvas.config.hide_file_menu {
                ui.menu_button("File", |ui| {
                    if ui.button("New").clicked() {
                        canvas.clear_canvas();
                    }
                    if ui.button("Open...").clicked() {
                        self.show_load_dialog = true;
                    }
                    if ui.button("Save As...").clicked() {
                        self.close_after_save = false;
                        self.show_save_dialog = true;
                    }
                    ui.separator();
                    if ui.button("Close").clicked() {
                        self.request_close(canvas);
                    }
                });
            }

            // Edit menu
            ui.menu_button("Edit", |ui| {
                if ui.button("Clear Canvas").clicked() {
                    canvas.clear_canvas();
                }
            });

            // View menu
            ui.menu_button("View", |ui| {
                if ui.button("Zoom In").clicked() {
                    canvas.zoom_at_center(1.5);
                }
                if ui.button("Zoom Out").clicked() {
                    canvas.zoom_at_center(1.0 / 1.5);
                }
                if ui.button("Reset Zoom").clicked() {
                    canvas.reset_view();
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

    /// Shared close logic (File → Close and Ctrl/Cmd+W): prompt to save when
    /// there are unsaved changes, otherwise signal eframe to close.
    fn request_close(&mut self, canvas: &Canvas) {
        if canvas.has_unsaved_changes {
            self.show_close_dialog = true;
        } else {
            self.awaiting_close_confirmation = true;
        }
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
            self.close_after_save = false;
            self.show_save_dialog = true;
        }
        if cmd && ui.input(|i| i.key_pressed(egui::Key::W)) {
            self.request_close(canvas);
        }
        if !cmd && ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            canvas.clear_canvas();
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
                                    // Save succeeded — close the dialog (and app if closing).
                                    self.show_save_dialog = false;
                                    if self.close_after_save {
                                        self.close_after_save = false;
                                        self.awaiting_close_confirmation = true;
                                    }
                                }
                            } else {
                                // User cancelled — close the dialog and abort close.
                                self.show_save_dialog = false;
                                self.close_after_save = false;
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
                                                Ok(()) => Ok(true),
                                                Err(e) => {
                                                    Err(format!("Failed to write file: {}", e))
                                                }
                                            },
                                            None => Ok(false),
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
                        self.close_after_save = false;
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

                    // Save and close — saves directly if a path exists, otherwise
                    // opens "Save As" and closes once the save succeeds.
                    if ui.button("Save").clicked() {
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            if let Some(ref path) = self.current_file_path.clone() {
                                if let Some(err) = self.save_to_file(canvas, path) {
                                    self.error_message = Some(err);
                                } else {
                                    self.show_close_dialog = false;
                                    self.awaiting_close_confirmation = true;
                                }
                            } else {
                                self.show_close_dialog = false;
                                self.show_save_dialog = true;
                                self.close_after_save = true;
                            }
                        }
                        #[cfg(target_arch = "wasm32")]
                        {
                            self.show_close_dialog = false;
                            self.show_save_dialog = true;
                            self.close_after_save = true;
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

        // --- ERROR MESSAGE (top of canvas; stays until dismissed or next success) ---
        if self.error_message.is_some() {
            let msg = self.error_message.clone().unwrap();
            let mut dismissed = false;
            egui::Frame::new()
                .fill(egui::Color32::from_rgb(255, 100, 100))
                .stroke(egui::Stroke::new(1.0_f32, egui::Color32::BLACK))
                .corner_radius(4)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("⚠️");
                        ui.label(&msg);
                        if ui.small_button("dismiss").clicked() {
                            dismissed = true;
                        }
                    });
                });
            if dismissed {
                self.error_message = None;
            }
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
                    Ok(true) => {
                        canvas.mark_saved();
                        self.show_save_dialog = false;
                        if self.close_after_save {
                            self.close_after_save = false;
                            self.awaiting_close_confirmation = true;
                        }
                    }
                    Ok(false) => {
                        // User cancelled the browser save dialog.
                        self.show_save_dialog = false;
                        self.close_after_save = false;
                    }
                    Err(err) => {
                        self.error_message = Some(err);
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

/// Wheel-direction sign for scroll zoom: +1 on most platforms, -1 on macOS.
///
/// Browsers report the mouse-wheel sign flipped on macOS, so the same
/// physical "scroll up" gesture arrives positive on Windows and negative on
/// Mac. The canvas flips it so that **scroll up = zoom in** on every platform
/// (the Figma/Photoshop convention). Native builds don't need the flip: the
/// winit macOS backend already normalizes wheel direction.
pub fn wheel_sign() -> f32 {
    #[cfg(target_arch = "wasm32")]
    {
        let ua = web_sys::window()
            .and_then(|w| w.navigator().user_agent().ok())
            .unwrap_or_default()
            .to_lowercase();
        if ua.contains("mac") { -1.0 } else { 1.0 }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        1.0
    }
}

#[cfg(target_arch = "wasm32")]
pub fn css_var_for_canvas(var_name: &str) -> Option<String> {
    use wasm_bindgen::JsCast as _;
    let window = web_sys::window()?;
    let document = window.document()?;
    let canvas = document.get_element_by_id("the_canvas_id")?;
    let html_el = canvas.dyn_into::<web_sys::HtmlElement>().ok()?;
    let style = window.get_computed_style(&html_el).ok()??;
    let val = style.get_property_value(var_name).ok()?;
    let trimmed = val.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(target_arch = "wasm32")]
pub fn apply_frontend_css_theme(ctx: &egui::Context, canvas: &mut crate::paint::Canvas) {
    let bg_raw = css_var_for_canvas("--webpaint-canvas-bg")
        .or_else(|| css_var_for_canvas("--mantle"))
        .or_else(|| css_var_for_canvas("--crust"));

    if let Some(bg_css) = bg_raw {
        canvas.background_color =
            crate::config::parse_css_color(Some(&bg_css), canvas.background_color);
    } else if let Some(bg_prop) = css_var_for_canvas("background-color") {
        let parsed = crate::config::parse_css_color(Some(&bg_prop), egui::Color32::TRANSPARENT);
        if parsed.a() > 0 {
            canvas.background_color = parsed;
        }
    }

    let mut visuals = match css_var_for_canvas("--webpaint-egui-theme")
        .as_deref()
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("light") => egui::Visuals::light(),
        Some("dark") => egui::Visuals::dark(),
        _ => ctx.style().visuals.clone(),
    };

    let parse_opt = |var: &str| {
        css_var_for_canvas(var).and_then(|raw| {
            let c = crate::config::parse_css_color(Some(&raw), egui::Color32::TRANSPARENT);
            if c.a() > 0 { Some(c) } else { None }
        })
    };

    // Menu / panel / window surfaces
    if let Some(menu_bg) = parse_opt("--webpaint-menu-bg").or_else(|| parse_opt("--crust")) {
        visuals.panel_fill = menu_bg;
        visuals.window_fill = menu_bg;
        visuals.extreme_bg_color = menu_bg;
    }

    // Text color
    if let Some(text_color) = parse_opt("--webpaint-text-color").or_else(|| parse_opt("--text")) {
        visuals.override_text_color = Some(text_color);
        visuals.widgets.noninteractive.fg_stroke.color = text_color;
        visuals.widgets.inactive.fg_stroke.color = text_color;
        visuals.widgets.hovered.fg_stroke.color = text_color;
        visuals.widgets.active.fg_stroke.color = text_color;
    }

    // Button & widget surfaces (inactive / hovered / active)
    if let Some(btn_bg) = parse_opt("--webpaint-button-bg").or_else(|| parse_opt("--surface0")) {
        visuals.widgets.inactive.weak_bg_fill = btn_bg;
        visuals.widgets.inactive.bg_fill = btn_bg;
        visuals.widgets.noninteractive.bg_fill = btn_bg;
    }
    if let Some(btn_hover) =
        parse_opt("--webpaint-button-hover-bg").or_else(|| parse_opt("--surface1"))
    {
        visuals.widgets.hovered.weak_bg_fill = btn_hover;
        visuals.widgets.hovered.bg_fill = btn_hover;
    }
    if let Some(btn_active) =
        parse_opt("--webpaint-button-active-bg").or_else(|| parse_opt("--surface2"))
    {
        visuals.widgets.active.weak_bg_fill = btn_active;
        visuals.widgets.active.bg_fill = btn_active;
    }

    // Selection / accent color for active buttons & menus
    if let Some(accent) = parse_opt("--webpaint-accent")
        .or_else(|| parse_opt("--blue"))
        .or_else(|| parse_opt("--mauve"))
    {
        visuals.selection.bg_fill = accent.linear_multiply(0.35);
        visuals.selection.stroke.color = accent;
    }

    ctx.set_visuals(visuals);
}

#[cfg(not(target_arch = "wasm32"))]
pub fn apply_frontend_css_theme(_ctx: &egui::Context, _canvas: &mut crate::paint::Canvas) {}
