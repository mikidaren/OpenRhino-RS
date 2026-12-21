#!/usr/bin/env bash
# Rebuild and run the actual section witnesses, then independent STEP/DXF/SVG
# source readback and native/Node WASM byte proof. Requires pinned external
# FreeCAD 1.0 and ezdxf 1.4.5, not linked to the Rust product.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd);cd "$root"
out=$(realpath -m "$1");test ! -e "$out";mkdir -p "$out/artifacts"
export TOMO_I4_WITNESS="$out/artifacts"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo test --workspace --exclude tomo-desktop --exclude tomo-kernel-wasm --offline > "$out/rust-tests.log" 2>&1
python3 -B bench/i4_portable_input.py "$out/artifacts" "$out/input.json"
bash bench/i4_portable/run.sh "$out/portable" "$out/input.json"
python3 -B bench/i4_portable_input.py "$out/artifacts" "$out/input.json" "$out/portable/native.bin"
PYTHONPATH=/usr/lib/freecad/lib /usr/bin/python3 -B bench/i4_freecad_sections.py "$out/artifacts" > "$out/freecad.json"
python3 -B bench/i4_drawing_verify.py "$out/artifacts" > "$out/drawings.json"
