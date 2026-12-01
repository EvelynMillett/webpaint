---
type: reference
title: "Build & deploy"
description: "The build matrix (native cargo / trunk WASM), the committed dist/ deployment contract, static hosting, the test suite, version history, and the client review record."
tags: [build, deployment, trunk, wasm, dist, release]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
sources:
  - repo://Cargo.toml
  - repo://dist/index.html
  - repo://index.html
  - repo://response/chat.md
---

# Build & deploy

## Build matrix

| Target | Command | Output |
|---|---|---|
| Native desktop | `cargo run --release` | windowed app (1000×700, 4× MSAA) |
| Native binary | `cargo build --release` | `target/release/webpaint` |
| Web (WASM) | `npx trunk build` | complete static site in `dist/` |
| Tests | `cargo test` | the 5-test suite in `src/tests.rs` |

WASM profile (from `Cargo.toml`): `wasm32-unknown-unknown`, release,
`opt-level = "s"`, `lto = true`, `codegen-units = 1`, `strip = true`.

There is **no `trunk.json`** — trunk runs on defaults, driven by
`index.html`:

```html
<link data-trunk rel="rust" data-wasm-opt="0" />
<link data-trunk rel="index" />
<script type="module" src="/index.js"></script>
```

Trunk generates the JS glue (wasm-bindgen) and the `index.js` application
loader; the page centers a `<canvas id="the_canvas_id">` that
`start_web()` attaches to. `data-wasm-opt="0"` disables extra wasm-opt
passes.

## The committed `dist/` contract

`dist/` is a **committed deployment artifact** — the prebuilt static site
that the client deploys as-is:

```
dist/
├── index.html          → references webpaint-<hash>_bg.wasm
├── index.js            (trunk app loader: fetches + inits the wasm)
├── webpaint-<hash>.js  (wasm-bindgen glue)
├── webpaint-<hash>_bg.wasm
└── <logo assets>
```

Rules that keep it deployable anywhere:

1. **Relative wasm URL only** — no absolute paths; the site runs from any
   static host at any subpath.
2. **Hash-named wasm file** — the filename embeds a content hash, so each
   rebuild is cache-safe; browsers that cached the old build are bypassed
   with a hard refresh or `?v=<hash>` on the URL.
3. **Rebuild after source changes** — `dist/` is rebuilt with `npx trunk
   build` and committed together with (or immediately after) the source
   change. A `dist/` that lags `src/` means the deployed site silently
   lacks the fix — this happened in this project's history and is the
   #1 "the fix didn't work" cause.
4. The generated `index.js`/glue contain an un-substituted
   `{{__trunk_address__}}` web-socket placeholder that logs a harmless
   console error (hot-reload channel); it does not affect the app.

## Version history

| Version | Highlights |
|---|---|
| 0.4.5 | Cursor fix — pointer positions kept in egui absolute space (no rect-origin subtraction); eraser preview matches render geometry; stationary click paints a dot |
| 0.5 (current) | Scroll-zoom rework — exponential scale with per-frame clamp, wheel-unit normalization, `wheel_sign` macOS inversion; client gemini4-neon review applied (see `response/chat.md`); rfd file dialogs, JSON persistence |

The version string appears in `Cargo.toml`, in the `Webpaint v{version}`
menu title, and in every saved `.json` canvas file.

## The client review record

`response/` holds the client's gemini4-neon review: `chat.md` (the full
exchange — their report plus the triage/fix decisions) and source
snapshots (`main.rs`, `paint.rs`, `web.rs`) as they stood when the review
was run. It is the authoritative record of which review findings were
fixed, deferred, or rejected.

## Release checklist

1. `cargo build --target wasm32-unknown-unknown --release` — must be clean
   (wasm compiles a different dependency surface than native)
2. `cargo test` — all 5 green
3. `npx trunk build` — note the new wasm hash
4. Commit source + `dist/` together
5. Verify in a browser: hard-refresh / `?v=<hash>`, confirm the menu shows
   the right version and the fixed behavior reproduces
