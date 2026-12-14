#!/usr/bin/env bash
# Opt-in exact-body transport gate. Requires desktop npm ci, playwright-core,
# CAD_CHROMIUM, wasm32-unknown-unknown, wasm-bindgen-cli =0.2.130.
set -euo pipefail
cd "$(dirname "$0")/../.."
export VITE_CANONICAL_HANDLES=0 VITE_CANONICAL_KERNEL=0 VITE_PRISM_WASM=0 VITE_EXACT_STEP=0
[[ $(wasm-bindgen --version) == 'wasm-bindgen 0.2.130' ]] || { echo "Need wasm-bindgen 0.2.130" >&2; exit 1; }
: "${CAD_CHROMIUM:?Set CAD_CHROMIUM to a Chromium executable}"
[[ -x "$CAD_CHROMIUM" ]] || { echo "Chromium executable not found" >&2; exit 1; }
app=apps/desktop
(cd "$app" && node -e 'require.resolve("playwright-core")')
step() {
  local label="$1" start=$SECONDS
  shift
  echo "== $label"
  "$@"
  echo "GATE $label $((SECONDS-start))s"
}
desktop() { (cd "$app" && node "$@"); }
begin=$SECONDS
smoke=tools/kernel-smoke/Cargo.toml
# Use the smoke lock also for the B-Rep unit tests: no Tauri dependency resolution.
step brep cargo test --locked --manifest-path "$smoke" -p openrhino-nurbs --lib -- brep:: --quiet
step ts "$app/node_modules/.bin/tsc" --noEmit -p "$app/tsconfig.json"
(
  cd "$app"
  step exact ./node_modules/.bin/vitest run --maxWorkers=2 --minWorkers=1 \
    src/api/{prismKernel,canonicalStep}.test.ts src/app/rhino/{canonical*,exact*,prism*,resizeLease,useExactPreview,latestDrag}.test.ts \
    src/core/exactProjectKeys.test.ts src/viewport/{exactMeshPass,placedPrism}.test.ts
)
step cli cargo build --locked --manifest-path "$smoke" --release --features app
step wasm desktop scripts/build-kernel.mjs
step legacy desktop scripts/test-kernel.mjs
step canonical desktop scripts/test-canonical.mjs
step split desktop scripts/test-canonical-split.mjs
echo "GATE total $((SECONDS-begin))s"
