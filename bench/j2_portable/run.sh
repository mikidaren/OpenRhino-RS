#!/usr/bin/env bash
# bash bench/j2_portable/run.sh NEW_OUTPUT AUTHORED_SOURCE_DIR UPSTREAM_OPENSKP_FIXTURE_DIR
set -euo pipefail
src=$(cd "$(dirname "$0")" && pwd);root=$(cd "$src/../.." && pwd)
out=$(realpath -m "$1");test ! -e "$out";mkdir -p "$out/carrier/src"
snapshot() {
 (cd "$root"; find crates/tomo-nurbs crates/tomo-geom crates/tomo-dxf-arc crates/tomo-cad crates/tomo-skp -type f \( -name '*.rs' -o -name 'Cargo.toml' \) -print0 | sort -z | xargs -0 sha256sum; sha256sum Cargo.toml Cargo.lock)
}
snapshot > "$out/source-before.sha256"
sed "s|@BASE@|$root|g" "$src/Cargo.toml.template" > "$out/carrier/Cargo.toml"
cp "$root/Cargo.lock" "$out/carrier/Cargo.lock"
cp "$src/src/"*.rs "$out/carrier/src/"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0
cargo build --manifest-path "$out/carrier/Cargo.toml" --offline > "$out/native-build.log" 2>&1
"$CARGO_TARGET_DIR/debug/j2-io-portable" --author-skp "$out/skp-source"
python3 -B "$src/input.py" "$2" "$out/skp-source" "$3" "$out/input.json" > "$out/input-sha.json"
"$CARGO_TARGET_DIR/debug/j2-io-portable" < "$out/input.json" > "$out/native.bin"
"$CARGO_TARGET_DIR/debug/j2-io-portable" < "$out/input.json" > "$out/native-repeat.bin"
cmp "$out/native.bin" "$out/native-repeat.bin"
# The product SKP writer generates real archive UUID/time by design, so test
# native cold output separately, not as claimed raw cross-platform writer parity.
"$CARGO_TARGET_DIR/debug/j2-io-portable" --export-skp "$out/skp-source" "$out/skp-export" > "$out/skp-export-receipts.json"
cargo build --manifest-path "$out/carrier/Cargo.toml" --lib --target wasm32-unknown-unknown --offline > "$out/wasm-build.log" 2>&1
wasm-bindgen --target nodejs --out-dir "$out/carrier/wasm" "$CARGO_TARGET_DIR/wasm32-unknown-unknown/debug/j2_io_portable.wasm" >> "$out/wasm-build.log" 2>&1
node "$src/run-node.cjs" "$out/carrier/wasm/j2_io_portable.js" "$out/input.json" > "$out/wasm.bin"
node "$src/run-node.cjs" "$out/carrier/wasm/j2_io_portable.js" "$out/input.json" > "$out/wasm-repeat.bin"
cmp "$out/wasm.bin" "$out/wasm-repeat.bin"
cmp "$out/native.bin" "$out/wasm.bin"
snapshot > "$out/source-after.sha256"
cmp "$out/source-before.sha256" "$out/source-after.sha256"
sha256sum "$out/native.bin" "$out/wasm.bin"
