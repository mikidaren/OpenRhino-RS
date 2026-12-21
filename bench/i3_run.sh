#!/usr/bin/env bash
# Requires existing locked Rust toolchain, wasm-bindgen, Node, pinned
# IfcOpenShell 0.8.3 on PYTHONPATH and FreeCAD 1.0 at /usr/lib/freecad/lib.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
out=$(realpath -m "$1")
test ! -e "$out"
mkdir -p "$out/artifacts"
export TOMO_H1_ADVANCED_WITNESS="$out/artifacts"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo test --workspace --exclude tomo-desktop --exclude tomo-kernel-wasm --offline > "$out/rust-tests.log" 2>&1
cargo build -p tomo-cli --offline > "$out/cli-build.log" 2>&1
python3 -B bench/i3_cli_witness.py "$CARGO_TARGET_DIR/debug/tomo3d" "$out/artifacts"
bash bench/i3_portable/run.sh "$out/portable" "$out/artifacts/i3-portable-input.json"
python3 -B bench/i3_ifc_verify.py "$out/artifacts/i3-mixed-cli.ifc" "$out/artifacts/i3-mixed-reexport.ifc" "$out/artifacts/advanced-roof-intersection.ifc" "$out/artifacts/advanced-roof-difference.ifc" "$out/artifacts/advanced-roof-union.ifc" > "$out/independent.json"
python3 -B - "$out" <<'PY'
from pathlib import Path
import struct,sys
q=Path(sys.argv[1]);raw=(q/'portable/native.bin').read_bytes();i=0;records={}
while i<len(raw):
 n,=struct.unpack_from('<Q',raw,i);i+=8;k=raw[i:i+n].decode();i+=n
 n,=struct.unpack_from('<Q',raw,i);i+=8;records[k]=raw[i:i+n];i+=n
assert records['first:ifc']==(q/'artifacts/i3-mixed-cli.ifc').read_bytes()
assert records['second:ifc']==(q/'artifacts/i3-mixed-reexport.ifc').read_bytes()
PY
