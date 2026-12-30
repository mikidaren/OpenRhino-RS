#!/usr/bin/env python3
"""Compare the real large Pack10 IFC witness on pinned before/after CLI builds.

Generate the source via the native Rust integration test:
  TOMO_PACK10_WITNESS_DIR=/tmp/pack10-source cargo test --locked -p tomo-cli \
    --test pack10_logical_lint_large -- --nocapture
Then invoke this script with both actual executable paths and the generated IFC.
It never generates, modifies or repairs any IFC geometry.
"""
from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import subprocess
import time


def sha(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def compare(binary: Path, fixture: Path, output: Path, label: str) -> dict:
    source_sha = sha(fixture)
    binary_sha = sha(binary)
    cmd = [str(binary), "lint-ifc", str(fixture), "--json"]
    timing = output / f"{label}-time.txt"
    # GNU time is optional; plain wall time is always actually measured.
    timer = Path("/usr/bin/time")
    measured_cmd = (
        [str(timer), "-f", "%e\t%M", "-o", str(timing), *cmd]
        if timer.is_file()
        else cmd
    )
    start = time.perf_counter()
    completed = subprocess.run(measured_cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    elapsed = time.perf_counter() - start
    if sha(fixture) != source_sha or sha(binary) != binary_sha:
        raise RuntimeError("Input IFC or pinned executable changed during measurement")
    (output / f"{label}-lint.json").write_bytes(completed.stdout)
    (output / f"{label}-stderr.txt").write_bytes(completed.stderr)
    report = json.loads(completed.stdout)
    rows = report["products"]
    geometry = [(row, row.get("geometry")) for row in rows]
    native_net = [
        row for row, geom in geometry
        if geom and geom.get("volume_basis") == "native_material_after_openings"
    ]
    multipart = [
        row for row, geom in geometry
        if geom and geom.get("native_part_count") == 2
    ]
    issue_counts = Counter(issue["code"] for issue in report["issues"])
    peak_rss_kib = int(timing.read_text().strip().split("\t")[1]) if timing.exists() else None
    return {
        "binary_sha256": binary_sha,
        "source_sha256": source_sha,
        "source_bytes": fixture.stat().st_size,
        "wall_seconds": elapsed,
        "peak_rss_kib": peak_rss_kib,
        "exit_code": completed.returncode,
        "status": report["status"],
        "schema": report["schema"],
        "spf_rows": report["rows"],
        "class_counts": report["class_counts"],
        "native_net_host_count": len(native_net),
        "two_part_product_count": len(multipart),
        "material_physical_body_count": sum(level["physical_body_count"] for level in report["levels"]),
        "issue_counts": dict(sorted(issue_counts.items())),
        "total_issue_count": len(report["issues"]),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", required=True, type=Path)
    parser.add_argument("--candidate", required=True, type=Path)
    parser.add_argument("--fixture", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    fixture = args.fixture.resolve(strict=True)
    baseline = args.baseline.resolve(strict=True)
    candidate = args.candidate.resolve(strict=True)
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    before = compare(baseline, fixture, out, "baseline")
    after = compare(candidate, fixture, out, "candidate")
    record = {"schema": "tomo.pack10.logical-ifc-comparison/1", "baseline": before, "candidate": after}
    (out / "comparison.json").write_text(json.dumps(record, indent=2) + "\n")
    print(json.dumps(record, indent=2))
    assert before["source_sha256"] == after["source_sha256"], "Comparison input changed"
    assert before["binary_sha256"] != after["binary_sha256"], "Executables not independent revisions"
    assert after["status"] == "verified" and after["total_issue_count"] == 0
    assert after["native_net_host_count"] == 705
    assert after["two_part_product_count"] == 30
    assert after["material_physical_body_count"] == 765


if __name__ == "__main__":
    main()
