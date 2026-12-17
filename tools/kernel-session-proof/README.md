# P0 native host / production Worker proof

Optional headless, synthetic-only test. It does not install dependencies in the product, change application build flags, or require a hosted server. The fixture sends the same 20 serialized JSON requests to the Tauri command's **real Rust host leaf** and the **actual Worker emitted by a normal production build**. It requires byte-for-byte identical replies. The Tauri IPC registration and a real Windows WebView are not exercised by this harness.

## Run from the checkout root

Use the P0 review tree based on commit `01a477268cf7a907f16d7923e7f5eb9eec784eef`. The runtime tested initially is tree `4d0f93dfbd0b807fe15f7c5ff2379f26a5c52c07` before adding this proof. On a later revision, the emitted files are selected by their actual hashed names rather than by old filenames or checksums.

Prerequisites: Node.js 22+, Cargo with the `wasm32-unknown-unknown` target, wasm-bindgen CLI 0.2.130, and an existing Playwright-compatible Chromium. Run without `VITE_*` overrides.

```sh
(cd apps/desktop && npm ci && npm run build)
cargo build --locked --manifest-path tools/kernel-session-proof/native/Cargo.toml
TOMO_PROOF_PLAYWRIGHT=/absolute/path/to/playwright-core \
TOMO_PROOF_CHROMIUM=/absolute/path/to/chromium \
node tools/kernel-session-proof/run.mjs
```

The Playwright module is test-only: point to an existing installation, or use an isolated prefix (`npm install --prefix /your/test-tools playwright-core`) and its `node_modules/playwright-core` directory. The browser override can be omitted if Playwright's matching browser is available. Optionally set `TOMO_PROOF_OUTPUT` to save both raw request/receipt sequences. To reuse a prebuilt native executable or a relocated Cargo target directory, pass its path as the sole script argument. Existing build artifacts can be reused as long as they match; an independently relocated dist or generated WASM file can be supplied via `TOMO_PROOF_DIST` / `TOMO_PROOF_WASM`.

## What the fixture proves

One box, 6×4×3 m, then move the top face inward 1 m (72→48 m³). The bodies have the same topology identities across the edit; the proof checks oriented coedges/twins, triangle-to-face ownership, edge-segment-to-B-Rep correspondence, display buffers and volume. It checks revision and Undo/Redo, rejected stale revisions and a broken archive coedge with the unchanged state/history afterward, a same-host reopen that refuses an old generation, and a fresh process/Worker checkpoint reopen with persisted Undo/Redo. It also opens the real untouched App from that same production dist. The fresh generated WASM must be the blob requested at startup; blocking it must yield a visible kernel error and no published session revision.

This covers startup and the host/Worker contract, not default modeling commands, rendered edit interactions, general geometry parity, or the Windows Tauri IPC/WebView boundary.
