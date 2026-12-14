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

## Opt-in application bridge

With the same prerequisites, run from **apps/desktop** (POSIX shell):

```sh
cargo build --manifest-path ../../tools/kernel-smoke/Cargo.toml --locked --features app --release
node scripts/build-kernel.mjs
node scripts/test-kernel.mjs
VITE_PRISM_WASM=1 npm run build
```

The shipping WASM comes from crates/tomo-kernel-wasm with its own lockfile.
The app feature here selects only the native command-line comparator.

Rebuild the generated pair after Rust changes. The explicit environment flag
also works for dev; missing assets reject an enabled build. Without the flag
the web bridge reports kernelUnavailable and ships no prism WASM. Tauri uses
prism_command directly. The optional test builds the bridge entry in memory,
checks disabled and blocked WASM, then compares concurrent worker calls to the
native app-feature CLI. It does not run the Tauri UI. The original probe above
uses the default features (rebuild both targets before switching probes).

### Canonical body parity (optional, independent of legacy UI)

With the same prerequisites, from apps/desktop:

    cargo build --manifest-path ../../tools/kernel-smoke/Cargo.toml --locked --release --features app
    node scripts/build-kernel.mjs
    node scripts/test-canonical.mjs

The app-feature CLI accepts one UTF-8 JSON request on stdin with
`kernel-smoke --body`. The test compares this native endpoint with the
real Worker for legacy migration, canonical edits, persistence and failures.
`VITE_CANONICAL_KERNEL=1` gates runCanonical separately from VITE_PRISM_WASM;
the opt-in build requires the generated bindings. It does not switch project
state, start a Worker at startup, or enable session handles.

### Exact transport gate (local, opt-in)

From the repository root, after installing desktop dependencies with
`npm ci --prefix apps/desktop`, use Bash and the existing Rust/Web prerequisites
(wasm32-unknown-unknown, wasm-bindgen-cli 0.2.130). Make playwright-core
resolvable via NODE_PATH and set CAD_CHROMIUM to an executable, then run:

    bash tools/kernel-smoke/gate.sh

This runs the B-Rep suite through the standalone smoke lock (no Tauri),
the desktop TS check, focused Vitest files, and the legacy, canonical and
split JSON differential browser scripts. The build replaces the ignored
desktop generated bindings with **non-handle** WASM. No dev server or App
build is needed. Use a separate checkout if actively testing handle builds.
Compare GATE stage times from a clean target and a repeated run; these
exclude tool installation. This does not test Tauri, handles or UI gestures.
