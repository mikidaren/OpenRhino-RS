#!/usr/bin/env bash
# Run independent readers against the FIRST ACTUAL measured outputs, not old
# outputs or benchmark input fixtures. The source STEP for a section comes
# from the same source-checkpoint factory. No timings include these checks.
set -euo pipefail
src=$(realpath "$1");runs=$(realpath "$2");out=$(realpath -m "$3");binary=$(realpath "$4")
root=$(cd "$(dirname "$0")/.." && pwd);cd "$root"
test ! -e "$out";mkdir -p "$out/i4"
args=()
for n in star fillet chamfer nonbox nonbox-round; do
 for fmt in ap214 ap242; do args+=("$n=$runs/witness/I1-$n/$fmt.step");done
done
PYTHONPATH=/usr/lib/freecad/lib /usr/bin/python3 -B bench/i1_freecad_verify.py "${args[@]}" > "$out/i1.json"
PYTHONPATH=/usr/lib/freecad/lib /usr/bin/python3 -B bench/i2_freecad_verify.py "$src/i2/cage.json" "$runs/witness/I2-periodic/ap214.step" "$runs/witness/I2-periodic/ap242.step" > "$out/i2.json"
python3 -B bench/i3_ifc_verify.py "$runs/witness/I3-mixed/model.ifc" "$runs/witness/I3-mixed/reexport.ifc" > "$out/i3.json"
for n in ellipse sphere cone round-void direction tilted-roof weighted-roof background; do
 body=$n; if test "$n" = background;then body=cut;fi
 "$binary" kernel step "$src/i4/$n-source.json" --body-id "$body" --schema ap242 --out "$out/i4/$n-source.step" > "$out/i4/$n-step-receipt.json"
 cmp "$src/i4/$n-source.step" "$out/i4/$n-source.step"
 cp "$src/i4/$n-plane.json" "$out/i4/"
 for ext in json dxf svg; do
  if test -f "$runs/witness/I4-$n/$n.$ext";then cp "$runs/witness/I4-$n/$n.$ext" "$out/i4/";fi
 done
done
PYTHONPATH=/usr/lib/freecad/lib /usr/bin/python3 -B bench/i4_freecad_sections.py "$out/i4" > "$out/i4-freecad.json"
python3 -B bench/i4_drawing_verify.py "$out/i4" > "$out/i4-drawings.json"
