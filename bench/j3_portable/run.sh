#!/usr/bin/env bash
# Compile the same actual precise solid edit proof for native and Node Wasm.
# Usage: bash bench/j3_portable/run.sh /path/to/new/results /path/to/input.json
set -euo pipefail
src=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$src/../.." && pwd)
out=$(realpath -m "$1")
test ! -e "$out"
mkdir -p "$out/carrier/src"
snapshot() {
 (cd "$root"; find crates/tomo-nurbs crates/tomo-geom crates/tomo-dxf-arc -type f \( -name '*.rs' -o -name 'Cargo.toml' \) -print0 | sort -z | xargs -0 sha256sum; sha256sum Cargo.toml Cargo.lock)
}
snapshot > "$out/source-before.sha256"
sed "s|@BASE@|$root|g" "$src/Cargo.toml.template" > "$out/carrier/Cargo.toml"
cp "$root/Cargo.lock" "$out/carrier/Cargo.lock"
cp "$src/src/"*.rs "$out/carrier/src/"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
cargo build --manifest-path "$out/carrier/Cargo.toml" --offline > "$out/native-build.log" 2>&1
"$CARGO_TARGET_DIR/debug/j3-model-portable" < "$2" > "$out/native.bin"
cargo build --manifest-path "$out/carrier/Cargo.toml" --lib --target wasm32-unknown-unknown --offline > "$out/wasm-build.log" 2>&1
wasm-bindgen --target nodejs --out-dir "$out/carrier/wasm" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/debug/j3_model_portable.wasm" >> "$out/wasm-build.log" 2>&1
node "$src/run-node.cjs" "$out/carrier/wasm/j3_model_portable.js" "$2" > "$out/wasm.bin"
# Separate processes must repeat exact full receipt, including emitted history.
"$CARGO_TARGET_DIR/debug/j3-model-portable" < "$2" > "$out/native-repeat.bin"
node "$src/run-node.cjs" "$out/carrier/wasm/j3_model_portable.js" "$2" > "$out/wasm-repeat.bin"
cmp "$out/native.bin" "$out/native-repeat.bin"
cmp "$out/wasm.bin" "$out/wasm-repeat.bin"
cmp "$out/native.bin" "$out/wasm.bin"
snapshot > "$out/source-after.sha256"
cmp "$out/source-before.sha256" "$out/source-after.sha256"
sha256sum "$out/native.bin" "$out/wasm.bin"
