use eframe::egui;
use crate::paint::BrushSize;

#[derive(Clone, Debug)]
pub struct ProgramConfig {
    pub default_brush: BrushSize,
    pub default_background_color: egui::Color32,
    pub eraser_scale: f32,
    pub enable_double_click_reset: bool,
}

impl Default for ProgramConfig {
    fn default() -> Self {
        Self {
            default_brush: BrushSize::default(),
            default_background_color: egui::Color32::BLACK,
            eraser_scale: 4.0,
            enable_double_click_reset: true,
        }
    }
}

pub fn parse_brush_size(raw: Option<&str>) -> BrushSize {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("small") | Some("s") => BrushSize::Small,
        Some("medium") | Some("m") => BrushSize::Medium,
        Some("large") | Some("l") => BrushSize::Large,
        Some("extra_large") | Some("extra-large") | Some("xl") => BrushSize::ExtraLarge,
        _ => BrushSize::default(),
    }
}

/// Parses hex (#RGB, #RRGGBB, #RRGGBBAA) or rgb(...) / rgba(...) CSS color strings.
/// Uses straight alpha for 8-digit hex and rgba() (Color32::from_rgba_unmultiplied).
pub fn parse_css_color(raw: Option<&str>, fallback: egui::Color32) -> egui::Color32 {
    let Some(s) = raw.map(|s| s.trim().to_ascii_lowercase()) else {
        return fallback;
    };
    if s.is_empty() {
        return fallback;
    }

    // Check for rgb(...) or rgba(...)
    if s.starts_with("rgb") {
        if let Some(start) = s.find('(') {
            if let Some(end) = s.rfind(')') {
                let inner = &s[start + 1..end];
                let parts: Vec<&str> = inner.split(|c| c == ',' || c == ' ').filter(|p| !p.is_empty()).collect();
                if parts.len() >= 3 {
                    let r = parts[0].trim().parse::<u8>().ok();
                    let g = parts[1].trim().parse::<u8>().ok();
                    let b = parts[2].trim().parse::<u8>().ok();
                    let a = if parts.len() >= 4 {
                        let alpha_str = parts[3].trim().trim_end_matches('%');
                        if parts[3].trim().ends_with('%') {
                            alpha_str.parse::<f32>().ok().map(|v| (v / 100.0 * 255.0).clamp(0.0, 255.0) as u8)
                        } else {
                            alpha_str.parse::<f32>().ok().map(|v| (v * 255.0).clamp(0.0, 255.0) as u8)
                        }
                    } else {
                        Some(255)
                    };

                    if let (Some(r), Some(g), Some(b), Some(a)) = (r, g, b, a) {
                        return egui::Color32::from_rgba_unmultiplied(r, g, b, a);
                    }
                }
            }
        }
        return fallback;
    }

    // Hex parsing
    let val = s.trim_start_matches('#');
    match val.len() {
        3 => {
            let Ok(n) = u32::from_str_radix(val, 16) else { return fallback; };
            let r = (((n >> 8) & 0xF) * 17) as u8;
            let g = (((n >> 4) & 0xF) * 17) as u8;
            let b = ((n & 0xF) * 17) as u8;
            egui::Color32::from_rgb(r, g, b)
        }
        6 => {
            let Ok(n) = u32::from_str_radix(val, 16) else { return fallback; };
            egui::Color32::from_rgb(
                ((n >> 16) & 0xFF) as u8,
                ((n >> 8) & 0xFF) as u8,
                (n & 0xFF) as u8,
            )
        }
        8 => {
            let Ok(n) = u32::from_str_radix(val, 16) else { return fallback; };
            egui::Color32::from_rgba_unmultiplied(
                ((n >> 24) & 0xFF) as u8,
                ((n >> 16) & 0xFF) as u8,
                ((n >> 8) & 0xFF) as u8,
                (n & 0xFF) as u8,
            )
        }
        _ => fallback,
    }
}

pub fn load_program_config() -> ProgramConfig {
    let defaults = ProgramConfig::default();

    let default_brush = parse_brush_size(option_env!("WEBPAINT_DEFAULT_BRUSH"));
    let default_background_color = parse_css_color(
        option_env!("WEBPAINT_DEFAULT_BG_COLOR"),
        defaults.default_background_color,
    );

    let eraser_scale = option_env!("WEBPAINT_ERASER_SCALE")
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| *v > 0.0)
        .unwrap_or(defaults.eraser_scale);

    let enable_double_click_reset = option_env!("WEBPAINT_DOUBLE_CLICK_RESET")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(defaults.enable_double_click_reset);

    ProgramConfig {
        default_brush,
        default_background_color,
        eraser_scale,
        enable_double_click_reset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_brush_size() {
        assert_eq!(parse_brush_size(Some("small")), BrushSize::Small);
        assert_eq!(parse_brush_size(Some("S")), BrushSize::Small);
        assert_eq!(parse_brush_size(Some("MEDIUM")), BrushSize::Medium);
        assert_eq!(parse_brush_size(Some("l")), BrushSize::Large);
        assert_eq!(parse_brush_size(Some("xl")), BrushSize::ExtraLarge);
        assert_eq!(parse_brush_size(Some("unknown")), BrushSize::Medium);
        assert_eq!(parse_brush_size(None), BrushSize::Medium);
    }

    #[test]
    fn test_parse_css_color() {
        let fb = egui::Color32::BLACK;
        assert_eq!(parse_css_color(Some("#fff"), fb), egui::Color32::from_rgb(255, 255, 255));
        assert_eq!(parse_css_color(Some("#ff0000"), fb), egui::Color32::from_rgb(255, 0, 0));
        assert_eq!(parse_css_color(Some("#00ff0080"), fb), egui::Color32::from_rgba_unmultiplied(0, 255, 0, 128));
        assert_eq!(parse_css_color(Some("rgb(10, 20, 30)"), fb), egui::Color32::from_rgba_unmultiplied(10, 20, 30, 255));
        assert_eq!(parse_css_color(Some("rgba(100, 150, 200, 0.5)"), fb), egui::Color32::from_rgba_unmultiplied(100, 150, 200, 127));
        assert_eq!(parse_css_color(Some("invalid"), fb), fb);
        assert_eq!(parse_css_color(None, fb), fb);
    }
}

