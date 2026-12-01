---
okf_version: "0.2"
title: "Webpaint OpenWiki"
description: "Navigation index for the Webpaint wiki: an egui/eframe paint application targeting native desktop and the Web (WASM)."
tags: [index]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
---

# Webpaint

Webpaint is a paint application built on **egui 0.34 / eframe 0.34** with two
targets: a native desktop window (`eframe::run_native`) and the Web
(`eframe::WebRunner` compiled to `wasm32-unknown-unknown`). The current version
is 0.4.5.

## Navigation

| Area | Page | What it covers |
|---|---|---|
| Getting started | [Quickstart](quickstart.md) | Building, running, testing, previewing, and deploying Webpaint |
| Architecture | [System overview](architecture/overview.md) | Module layout, per-frame data flow, the drawing/platform split |
| Concepts | [Coordinate model](concepts/coordinate-model.md) | egui's absolute space, the input/painter invariant, and the 0.4.5 cursor fix |
| Concepts | [Stroke lifecycle](concepts/stroke-lifecycle.md) | Stroke start/extend/commit, the click-dot rule, thickness invariance, preview ring |
| Concepts | [Zoom and pan](concepts/zoom-pan.md) | Camera model, exponential wheel zoom, unit normalization, macOS sign flip, anchoring |
| Modules | [Canvas (`src/paint.rs`)](modules/canvas.md) | `Canvas`, `BrushSize`, `Stroke`, render pipeline, JSON persistence, tests |
| Modules | [File & platform I/O (`src/web.rs`)](modules/file-platform.md) | `FileState`, menus, shortcuts, dialogs, browser async file bridge, `start_web`, `wheel_sign` |
| Modules | [App shell (`src/main.rs`)](modules/app-shell.md) | `WebpaintApp` composition, frame order, native/WASM entrypoints |
| Operations | [Build & deploy](operations/build-deploy.md) | cargo/trunk builds, the committed `dist/` contract, static hosting, version history |
| Operations | [Next branch plan](operations/next-branch.md) | Planned WASM CSS theming bridge, `.env` `ProgramConfig`, and configurable background color |

## Reading guide

- New to the repo: start with [Quickstart](quickstart.md), then
  [System overview](architecture/overview.md).
- Debugging pointer/cursor behavior: [Coordinate model](concepts/coordinate-model.md).
- Changing drawing feel (brush, eraser, zoom): read the three
  [concepts](concepts/) pages, then [Canvas](modules/canvas.md).
- Changing file handling or the browser layer: [File & platform I/O](modules/file-platform.md).
