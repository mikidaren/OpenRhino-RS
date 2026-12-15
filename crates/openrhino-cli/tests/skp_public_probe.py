#!/usr/bin/env python3
"""Read-only pinned TestUp SKP probe. Downloads go only to a temp directory."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import urllib.error
import urllib.request

ROOT = (
    "https://raw.githubusercontent.com/SketchUp/testup-2/"
    "8d9c2acdb0d4a46f5e2cddc60a2fc4a0f67a09bd/tests/SketchUp%20Ruby%20API/"
)
# Reference bounds from independent Web flat decoder in #519 run 49480243186.
SAMPLES = (
    (
        "TC_Sketchup_Skp/2021.skp",
        "b241721f9a8ab4d13e4a1beba43d8b130193e2aa71fa59290f5d8b835ebb9dc9",
        "{21.0.394}",
        [[-0.5808781385421753, -0.7699137330055237, -0.0007421955233439803],
         [-0.08851876854896545, -0.43758100271224976, 1.6490017175674438]],
    ),
    (
        "TC_Sketchup_Model/2021_lc.skp",
        "681311bd8efd9bc958db45a151524a3ccbac195fe66d0a4d3d0e02bfb94bb4e9",
        "{21.0.0}",
        [[0.14775817096233368, 0.14082148671150208, -0.02500000037252903],
         [2.9213147163391113, 1.4901658296585083, 2.125]],
    ),
)

def invoke(binary, *args):
    result = subprocess.run([str(binary), *map(str, args)], capture_output=True, text=True)
    print("PUBLIC_CLI", args[0], Path(args[1]).name, "EXIT", result.returncode, flush=True)
    if result.returncode:
        raise RuntimeError(result.stderr)
    return json.loads(result.stdout)

def check(binary, directory, relative, sha, version, reference):
    source = directory / Path(relative).name
    try:
        with urllib.request.urlopen(ROOT + relative, timeout=40) as response:
            data = response.read()
    except (urllib.error.URLError, TimeoutError, OSError) as exc:
        print("PUBLIC_UNAVAILABLE", relative, str(exc), flush=True)
        return False
    actual = hashlib.sha256(data).hexdigest()
    assert actual == sha, (relative, actual, sha)
    source.write_bytes(data)
    print("PUBLIC_SHA256", source.name, actual, flush=True)
    inspected = invoke(binary, "inspect", source, "--json")
    output = directory / (source.stem + " output.JSON")
    converted = invoke(binary, "convert", source, output, "--json")
    doc = json.loads(output.read_text(encoding="utf-8"))
    meshes, curves = doc["meshes"], doc["curves"]
    points = [p for mesh in meshes for p in mesh["positions"]]
    points += [[p["x"], p["y"], p["z"]] for curve in curves for p in curve["points"]]
    assert points
    bounds = [[fn(p[i] for p in points) for i in range(3)] for fn in (min, max)]
    reference_delta = max(abs(a - b) for r, s in zip(bounds, reference) for a, b in zip(r, s))
    for summary in (inspected, converted):
        assert summary["mesh_count"] == len(meshes)
        assert summary["curve_count"] == len(curves)
        assert summary["triangle_count"] == sum(len(m["indices"]) // 3 for m in meshes)
        assert summary["skp"]["metadata"]["version"] == version
        assert summary["skp"]["metadata"]["isVff"] is True
        assert summary["skp"]["metadata"]["formatFamily"] == "vff"
        assert summary["skp"]["units"] == "metres"
        assert summary["skp"]["up_axis"] == "Z"
        for key, row in zip(("min", "max"), bounds):
            assert max(abs(a - b) for a, b in zip(summary["bbox"][key], row)) < 1e-5
        assert summary["skp"]["skipped_count"] == len(summary["skp"]["skipped"])
        assert summary["skp"]["skipped"] == converted["skp"]["skipped"]
    print("PUBLIC_METRICS", source.name, json.dumps({
        "meshes": len(meshes), "curves": len(curves),
        "triangles": converted["triangle_count"], "bounds_m": bounds,
        "reference_delta_m": reference_delta, "version": version,
        "skipped": converted["skp"]["skipped"], "warnings": converted["skp"]["warnings"],
        "output_bytes": output.stat().st_size,
    }), flush=True)
    # Exact geometry counts can change after intentional visibility filtering.
    # A changed bounding box needs investigation rather than forced alignment.
    assert reference_delta < 1e-5, (relative, reference_delta)
    return True

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", required=True, type=Path)
    args = parser.parse_args()
    binary = args.bin.resolve()
    with tempfile.TemporaryDirectory(prefix="tomo-skp-public-") as temp:
        results = [check(binary, Path(temp), *sample) for sample in SAMPLES]
    print("PUBLIC_AVAILABLE", sum(results), "/", len(SAMPLES), flush=True)
    return 0 if all(results) else 77

if __name__ == "__main__":
    raise SystemExit(main())
