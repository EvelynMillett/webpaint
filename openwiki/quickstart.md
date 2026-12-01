---
type: howto
title: "Quickstart: build, run, test, deploy"
description: "How to build and run Webpaint natively, build the WASM web bundle with trunk, run the test suite, preview the web build, and deploy the committed dist/ directory."
tags: [build, trunk, wasm, testing, deployment]
generated:
  by: openwiki/0.9.0
  at: "2026-12-01T05:06:05-06:00"
sources:
  - repo://Cargo.toml
  - repo://index.html
  - repo://dist/index.html
---

# Quickstart

## Prerequisites

- Rust with the `wasm32-unknown-unknown` target:
  `rustup target add wasm32-unknown-unknown`
- Node.js for [trunk](https://trunkrs.dev/) (installed via `npx trunk`);
  trunk also pulls a wasm-optimizer when `data-wasm-opt` is set
- A C toolchain (cc) for the `rfd` native file-dialog dependency

## Run natively

```sh
cargo run --release
```

Opens a 1000x700 window titled **Webpaint** at 1x zoom with a magenta Medium
brush on a black canvas. Left-click draws, right-click erases, middle-drag
pans, scroll zooms (see [Zoom and pan](concepts/zoom-pan.md)).

## Build the Web (WASM) bundle

```sh
npx trunk build
```

This compiles `src/main.rs` to `wasm32-unknown-unknown` (release, `lto =
true`, `codegen-units = 1`, `strip = true` per `Cargo.toml`), processes
`index.html` (whose `<link data-trunk rel="rust" data-wasm-opt="0" />`
declares the Rust target), and emits the complete static site into
`dist/`: `index.html`, a hashed `.js` glue + `.wasm` file, the trunk
`index.js`, and the logo. See [Build & deploy](operations/build-deploy.md)
for the deployment contract.

## Preview the web build locally

```sh
python3 -m http.server 8099 --directory dist
```

Then browse to `http://127.0.0.1:8099/`. If a browser cached an older build,
append `?v=<new wasm hash>` to the URL to bypass the cache. (The committed
`dist/index.html` references the wasm by hash, so a rebuild + hard refresh is
normally enough.)

## Run the tests

```sh
cargo test
```

The suite lives in `src/tests.rs` (5 tests): a serialize/load JSON
roundtrip, brush multiplier/label tables, stroke color roundtrip, brush-size
string deserialization, and `load_from_json` fallback behavior. See
[Canvas](modules/canvas.md#tests).

## Version

The package version in `Cargo.toml` is **0.4.5**; it appears in the menu bar
(`Webpaint v0.4.5`) and is stamped into saved `.json` canvas files. The
committed `dist/` must be rebuilt and re-committed whenever source changes —
see [Build & deploy](operations/build-deploy.md).
