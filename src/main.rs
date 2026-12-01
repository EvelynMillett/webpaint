mod config;
mod paint;
mod web;

#[cfg(test)]
mod tests;

use eframe::egui::{self};

// TODO: break up abstraction between "canvas" and application, as you will eventually render more than one screen maybe...
struct WebpaintApp {
    canvas: paint::Canvas,
    file: web::FileState,
    theme_applied: bool,
}

impl Default for WebpaintApp {
    fn default() -> Self {
        let cfg = config::load_program_config();
        Self::with_config(cfg)
    }
}

impl WebpaintApp {
    pub fn with_config(cfg: config::ProgramConfig) -> Self {
        let mut canvas = paint::Canvas::from_config(&cfg);
        // Normalize the browser's macOS wheel sign so scroll-up = zoom in
        // on every platform (see web::wheel_sign for the details).
        canvas.set_wheel_sign(web::wheel_sign());
        Self {
            canvas,
            file: web::FileState::new(),
            theme_applied: false,
        }
    }
}

impl eframe::App for WebpaintApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        if !self.theme_applied {
            self.theme_applied = true;
            web::apply_frontend_css_theme(ui.ctx(), &mut self.canvas);
        }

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
