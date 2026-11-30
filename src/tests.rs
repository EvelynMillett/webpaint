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
