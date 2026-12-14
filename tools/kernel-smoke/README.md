# Rust kernel parity probe (opt-in, not part of the app build)

The same typed Rust request calls Prism::create_box → resize_face → topology and
tessellate. The native binary and a Chromium page load the same compiled Rust
source via argv or wasm-bindgen UTF-8 JSON. The page uses intercepted loopback
URLs only; no server, model files, application bundle or TS fallback. Invalid
requests produce error codes, not a second implementation. Compares parsed
outputs (including shell, face, loop, edge IDs, corners and render triangles)
and checks known outcomes for synthetic, exactly representable metre values.
This tests a newly created box per request, not arbitrary B-Rep or app edits.

From tools/kernel-smoke, with stable Rust, Node and playwright-core + Chromium
available (as for tools/cad-smoke; NODE_PATH and CAD_CHROMIUM supported):

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
cargo build --locked --release
cargo build --locked --release --lib --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir target/release target/wasm32-unknown-unknown/release/kernel_smoke.wasm
node run.cjs
```

The standalone workspace avoids Tauri resolution. On wasm only, uuid/js enables
Web Crypto for the existing TriMesh constructor; the final mesh ID comes from
the shell. Keep wasm-bindgen CLI and crate versions identical. Use a clean
default Cargo target directory and stop on any failed command; missing browser,
glue, wasm or mismatched outputs must fail the smoke.
