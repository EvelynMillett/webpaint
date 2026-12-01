---
type: architecture
title: "System overview"
description: "How Webpaint is structured: the WebpaintApp shell, the paint::Canvas drawing domain, the web::FileState platform-I/O layer, and the dual native/WASM target split."
tags: [architecture, modules, egui, eframe, wasm]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
sources:
  - repo://src/main.rs
  - repo://src/paint.rs#L71-L110
  - repo://src/web.rs#L11-L43
  - repo://Cargo.toml
---

# System overview

Webpaint is a single-crate egui application with a deliberately narrow
split: **one drawing domain, one platform layer, one shell**.

```mermaid
flowchart TD
    subgraph Shell["App shell — src/main.rs"]
        App["WebpaintApp<br/>{ canvas, file }"]
    end
    subgraph Domain["Drawing domain — src/paint.rs"]
        Canvas["Canvas<br/>strokes, camera, tools,<br/>render, JSON (de)serialization"]
    end
    subgraph Platform["File & platform I/O — src/web.rs"]
        FileState["FileState<br/>menus, shortcuts, dialogs,<br/>async browser file ops"]
        StartWeb["start_web() — wasm only<br/>wheel_sign() — both targets"]
    end
    App --> Canvas
    App --> FileState
    Canvas -. reads .-> StartWeb
    eframe["eframe 0.34.3 (egui 0.34.3)<br/>native window or WebRunner"]
    rfd["rfd 0.15<br/>native FileDialog / wasm AsyncFileDialog"]
    Canvas --- eframe
    FileState --- rfd
    StartWeb --- eframe
```

## The three modules

| Module | Type | Responsibility |
|---|---|---|
| `src/main.rs` | shell | `WebpaintApp` (composes canvas + file state), frame orchestration, the two `main()` entrypoints |
| `src/paint.rs` | domain | `Canvas`, `BrushSize`, `Stroke`, the full render pipeline, toolbar, camera, JSON persistence model. **No platform I/O.** |
| `src/web.rs` | platform | `FileState` (file path, dialog flags, error banner, async file results), menu bar, keyboard shortcuts, dialog windows, `start_web()`, `wheel_sign()` |

The split is the load-bearing design decision: `paint.rs` compiles and
behaves identically on every target (it touches only egui), while everything
platform-specific — file pickers, the browser event surface, wheel
direction — lives in `web.rs` behind `#[cfg(target_arch = "wasm32")]`
boundaries. The one deliberate leak is `Canvas::wheel_sign`, set from the
shell in `WebpaintApp::default()` because the browser user agent decides it
(see [Zoom and pan](../concepts/zoom-pan.md)).

## Per-frame flow

Every egui frame, `WebpaintApp::ui()` runs these in fixed order:

1. `file.poll_pending(&mut canvas)` — drain async (browser) file results
2. `file.render_menu(ui, &mut canvas)` — File / Edit / View menu bar
3. `file.handle_shortcuts(ui, &mut canvas)` — Cmd/Ctrl N·O·S·W
4. `canvas.render_toolbar(ui)` — color palette, custom picker, brush sizes
5. `file.render_dialogs(ui, &mut canvas)` — load / save / close dialogs, error banner
6. `canvas.render(ui)` — the canvas frame (see [Canvas](../modules/canvas.md#render-pipeline))
7. If `file.awaiting_close_confirmation` → `egui::ViewportCommand::Close`

## Target split

- **Native**: `eframe::run_native` with a 1000x700 viewport and
  `multisampling: 4` (comment in `main.rs`: 8 is not supported on all macOS
  GPUs for the BGRA format). File I/O uses `std::fs` + the blocking
  `rfd::FileDialog`.
- **WASM**: `main()` calls `web::start_web()`, which spawns the
  `eframe::WebRunner` on the page's `#the_canvas_id` canvas and polls raw
  input each frame. File I/O uses `rfd::AsyncFileDialog` (File System Access
  API) bridged back to egui through `Arc<Mutex>` pending slots.

```mermaid
sequenceDiagram
    participant Main as main() [wasm]
    participant SW as web::start_web
    participant ER as eframe::WebRunner
    participant App as WebpaintApp::default
    participant WS as web::wheel_sign
    Main->>SW: call
    SW->>ER: spawn_local (find #the_canvas_id, start)
    ER->>App: AppCreator closure
    App->>WS: set canvas wheel sign from user agent
    App-->>ER: Ok(Box<WebpaintApp>)
    Note over ER: per-frame: poll input -> App::ui -> repaint
```

## Repository layout

```
webpaint/
├── src/main.rs        shell (83 lines)
├── src/paint.rs       drawing domain (≈566 lines)
├── src/web.rs         platform I/O (≈483 lines)
├── src/tests.rs       5 unit tests (#[cfg(test)] module)
├── index.html         web shell: trunk link + centered #the_canvas_id
├── Cargo.toml         eframe, serde, serde_json, rfd; wasm: wasm-bindgen(-futures), web-sys
├── dist/              committed, prebuilt WASM site (deployment artifact)
└── response/          client review record (gemini4-neon) + source snapshots
```

There is no `trunk.json` (trunk defaults apply) and no hand-written
`index.js` — trunk generates the JS glue and the application `index.js` from
the build. See [Build & deploy](../operations/build-deploy.md).
