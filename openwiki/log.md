---
okf_version: "0.2"
title: "Webpaint OpenWiki log"
description: "Change log of the Webpaint OpenWiki."
tags: [log]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
---

# Log

- **2026-12-01** — Updated [Theming & `.env` configuration](operations/next-branch.md)
  to document all implemented v0.5.0 `WEBPAINT_*` compile-time flags and
  `--webpaint-*` / Catppuccin CSS custom properties.
- **2026-12-01** — Incorporated `next-branch.md` into
  [Next branch plan](operations/next-branch.md) (WASM CSS theming bridge,
  `.env` `ProgramConfig`, configurable `background_color` audit, and open
  design questions); updated `src/paint.rs` stroke rendering with round
  end-caps and unified `hover_pos().or_else(|| interact_pointer_pos())`.
- **2026-12-01** — Conformance pass (wiki↔code, code↔spec): rewrote
  coordinate-model.md around the verified 0.34.3 semantics (0.33-era
  rect-origin bug, absolute-space invariant, no `to_global` anywhere);
  corrected version references throughout — the release is 0.4.5 on
  egui/eframe 0.34.3, there is no 0.5/0.35 release; documented the new
  double-click view reset, Delete shortcut, persistent error banner, and
  `Canvas::reset_view`.
- **2026-12-01** — Initial wiki (v0.1): 9 pages covering the system overview,
  coordinate model, stroke lifecycle, zoom/pan, the three source modules,
  quickstart, and build/deploy. Written from the v0.4.5 source tree
  (egui 0.34.3 / eframe 0.34.3, dual native + WASM targets).
