#!/usr/bin/env bash
# Reproducible current-source Wave I optimized benchmark. All setup and
# independent FreeCAD/IfcOpenShell/ezdxf checks are OUTSIDE timed child windows.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd);cd "$root"
out=$(realpath -m "$1");test ! -e "$out";mkdir -p "$out/sources"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$out/target}"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
cargo build -p tomo-cli --offline > "$out/debug-build.log" 2>&1
bash bench/i1_portable/run.sh "$out/i1-source-carrier"
python3 -B bench/i1_cli_witness.py --tomo3d "$CARGO_TARGET_DIR/debug/tomo3d" --raw "$out/i1-source-carrier/native.bin" --out "$out/sources/i1"
bash bench/i2_portable/run.sh "$out/i2-source-carrier"
python3 -B bench/i2_cli_witness.py --tomo3d "$CARGO_TARGET_DIR/debug/tomo3d" --raw "$out/i2-source-carrier/native.bin" --out "$out/sources/i2"
mkdir "$out/sources/i3" "$out/sources/i4"
TOMO_H1_ADVANCED_WITNESS="$out/sources/i3" cargo test -p tomo-cad ifc4::advanced::tests --offline > "$out/i3-source.log" 2>&1
cp bench/fixtures/i3/mixed-mapping.json "$out/sources/i3/i3-mixed-mapping.json"
TOMO_I4_WITNESS="$out/sources/i4" cargo test -p tomo-cli --test i4_exact_section_cli --offline > "$out/i4-source.log" 2>&1
cargo build -p tomo-cli --release --offline > "$out/release-build.log" 2>&1
python3 -B bench/i5_cold_workloads.py --tomo3d "$CARGO_TARGET_DIR/release/tomo3d" --sources "$out/sources" --build-log "$out/release-build.log" --out "$out/runs"
python3 -B bench/g3_cold_start.py --tomo3d "$CARGO_TARGET_DIR/release/tomo3d" --build-log "$out/release-build.log" --mcp-fixture bench/fixtures/cylinder.mcp.ndjson --profile release --repeats 30 --out "$out/startup.json"
bash bench/i5_independent.sh "$out/sources" "$out/runs" "$out/independent" "$CARGO_TARGET_DIR/release/tomo3d"
