---
type: reference
title: "File & platform I/O module — src/web.rs"
description: "FileState (menus, keyboard shortcuts, dialogs, async browser file ops), start_web, and wheel_sign — the only module that touches the platform: native file dialogs, the File System Access API, the egui viewport, and the browser user agent."
tags: [module, file-io, platform, wasm, dialogs, menus]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
sources:
  - repo://src/web.rs#L11-L100
  - repo://src/web.rs#L184-L310
  - repo://src/web.rs#L388-L483
---

# File & platform I/O module — `src/web.rs`

Despite the name, this module serves **both** targets; only the file-dialog
mechanism is `#[cfg]`-split. It owns every operation that leaves egui: file
pickers, OS file access, browser events, and the WASM bootstrap.

## `FileState`

```rust
pub struct FileState {
    current_file_path: Option<PathBuf>,
    await_open_response: bool,
    await_save_response: bool,
    show_close_dialog: bool,
    show_discard_dialog: bool,
    error_message: Option<String>,
    #[cfg(target_arch = "wasm32")]
    pending_load_result: Arc<Mutex<Option<LoadResult>>>,
    #[cfg(target_arch = "wasm32")]
    pending_save_result: Arc<Mutex<Option<SaveResult>>>,
}
```

`LoadResult` / `SaveResult` are the small payloads bridged back from
asynchronous browser file operations.

### Methods

| Method | Role |
|---|---|
| `new()` | empty state, no dialogs |
| `save_to_file(canvas, path)` | native: `serialize()` → `std::fs::write`; on error sets `error_message` |
| `load_from_file(canvas, path)` | native: read file → `canvas.load_from_json` |
| `render_menu(ui, canvas)` | the menu bar |
| `handle_shortcuts(ui, canvas)` | Cmd/Ctrl key bindings |
| `render_dialogs(ui, canvas)` | open/save/close/discard dialogs + error banner |
| `poll_pending(canvas)` | wasm only — drains the `pending_*` slots each frame |
| `set_file_name(s)` | updates `current_file_path` from a browser file name |

## The menu bar

`render_menu` builds a native-style `menu_bar` with File / Edit / View:

- **File**: `New` · `Open` · `Save` · `Save As...` (always enabled, no
  current file) · `Close` (enabled only with a current file; with no file
  and a dirty canvas it triggers the close confirmation instead)
- **Edit**: `Clear` (enabled when there are strokes or unsaved changes)
- **View**: `Zoom In` (1.5×), `Zoom Out` (÷1.5), `Reset Zoom` (1.0 +
  origin) — all enabled

Menu item titles include shortcut hints (`"Open (Cmd+O)"` style).

## Keyboard shortcuts

`handle_shortcuts` maps, with the Command-or-Control modifier: **N** →
`clear_canvas` + clear file path, **O** → open flow, **S** → save flow, **W**
→ close (with dirty-check confirmation). The flow is "set the flag, let
`render_dialogs` do the work" — shortcuts never touch dialogs directly.

## Dialogs

`render_dialogs` runs in a fixed order: **open dialog → save dialog → close
confirmation → discard confirmation → error banner**, each guarded by its
flag. The close flow asks "Save changes?" and offers Save / Don't Save
(discards via `clear_canvas`) / Cancel. The error banner shows
`FileState.error_message` above the canvas and clears on the next frame.

### The browser async bridge (wasm only)

Native builds block in `rfd::FileDialog`. WASM builds cannot block, so the
flow is fire-and-poll:

```mermaid
sequenceDiagram
    participant D as render_dialogs (open)
    participant RFD as rfd AsyncFileDialog
    participant C as rfd closure (browser)
    participant Slot as Arc<Mutex<Option<LoadResult>>>
    participant P as FileState::poll_pending (each frame)
    D->>RFD: show_file_dialog_async(move closure, file)
    RFD->>C: File System Access API picker
    C->>Slot: store LoadResult::Selected(path) | Cancelled
    Note over P: every frame
    P->>Slot: lock, take()
    P->>D: set_file_name / await_open_response = false
```

The same pattern (with `SaveResult`) drives Save / Save As. `poll_pending`
is the only reader of the slots and runs first in the frame — see
[App shell](app-shell.md#frame-order).

## `start_web()` (wasm only)

```rust
#[cfg(target_arch = "wasm32")]
pub fn start_web() {
    let start_options = Default::default();
    let canvas = web_sys::window().and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("the_canvas_id"))
        .and_then(|c| c.dyn_into::<web_sys::HtmlCanvasElement>().ok());
    if let Some(canvas) = canvas {
        eframe::WebRunner::new()
            .start(canvas, start_options, AppCreator)
            .expect("Failed to start eframe on Web");
    }
}
```

The `the_canvas_id` element comes from `index.html`. It must run on the
wasm main thread (spawn_local), which `main()` satisfies.

## `wheel_sign()` (both targets)

```rust
pub fn wheel_sign() -> f32
```

On wasm, reads `window.navigator.userAgent` once (lowercased) and returns
**-1.0 if it contains "mac"**, else 1.0 — because macOS inverts `deltaY` for
regular wheel scroll. Non-wasm builds return 1.0. Consumed exactly once, in
`WebpaintApp::default()`, via `canvas.set_wheel_sign(...)`. See
[Zoom and pan](../concepts/zoom-pan.md).

## Extension seams

- New File action → add a menu item in `render_menu`, a shortcut in
  `handle_shortcuts`, and a flag + dialog branch in `render_dialogs`; on
  wasm route I/O through a new `pending_*` slot.
- New dialog → new `show_*` flag + guarded `egui::Window` branch; keep the
  fixed render order (dialogs are mutually exclusive by their own flags).

## Related

- [Canvas](canvas.md) — the `serialize`/`load_from_json`/`clear_canvas` methods this module calls
- [System overview](../architecture/overview.md) — how the three modules compose
