#!/usr/bin/env python3
"""Witness actual native four-profession commits and readonly merge previews.

Use a fresh test binary and CLI from the same checkout, built with Python
3.11+ available. The native host fixture creates a real managed baseline and
nine independently edited immutable packages in TOMO_PACK8_WITNESS_OUT.
The CLI recreates each package from its exact native edited section, then
independently previews every scenario. Verify native compartment and package
SHA-256 before and after, not just a freshly printed manifest.
"""

import argparse
import hashlib
import json
import math
import os
import subprocess
from pathlib import Path
from time import perf_counter

# Every branch starts from the *same* base; there are no staged main writes.
SCENARIOS = {
    "valid": ["p-safe", "a-safe", "l-safe", "c-safe"],
    "missing": ["c-safe"],
    "concurrent": ["a-safe", "a-conflict"],
    "ambiguous": ["a-split"],
    "collision": ["c-clash"],
    "native_collision": ["c-native-clash"],
    "triangle_boundary": ["c-triangle-boundary"],
}
NAMES = sorted({name for names in SCENARIOS.values() for name in names})


def require(ok, diagnostic):
    if not ok:
        raise RuntimeError(diagnostic)


def load(path):
    return json.loads(path.read_bytes())


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def files(root):
    return {str(p.relative_to(root)): (p.stat().st_size, digest(p))
            for p in sorted(root.rglob("*")) if p.is_file()}


def output_json(path, value):
    with path.open("x", encoding="utf-8") as f:
        json.dump(value, f, indent=2, allow_nan=False)
        f.write("\n")


def run(args):
    args.out.mkdir(mode=0o700)
    raw = args.out / "raw"
    raw.mkdir()
    artifacts = args.out / "host"
    artifacts.mkdir(mode=0o700)
    regenerated = args.out / "recreated"
    regenerated.mkdir()
    observations = {}

    def invoke(label, argv, *, env=None, limit=120):
        start = perf_counter()
        try:
            result = subprocess.run(argv, env=env, capture_output=True, timeout=limit, check=False)
        except subprocess.TimeoutExpired as error:
            (raw / f"{label}.stdout").write_bytes(error.stdout or b"")
            (raw / f"{label}.stderr").write_bytes(error.stderr or b"")
            raise
        (raw / f"{label}.stdout").write_bytes(result.stdout)
        (raw / f"{label}.stderr").write_bytes(result.stderr)
        observations[label] = {"wallSeconds": perf_counter()-start, "returnCode": result.returncode}
        require(result.returncode == 0, f"{label} returned {result.returncode}")
        return result.stdout

    def cli(label, *argv):
        value = json.loads(invoke(label, [args.cli, *argv]))
        require(value.get("ok") is True, f"{label} did not return a structured successful preview")
        return value

    invoke("native-host-witness", [args.host_test, args.test_filter, "--nocapture"],
           env={**os.environ, "TOMO_PACK8_WITNESS_OUT": str(artifacts)}, limit=300)
    baseline = artifacts / "base.tomo"
    immutable_host = files(artifacts)
    host_reports = load(artifacts / "host-previews.json")
    host_preview_shas = load(artifacts / "host-preview-shas.json")
    before = cli("baseline-before", "profession-project", "verify", baseline)
    require(len(before["loadedSections"]) == 4, "expected four strictly reopened compartments")
    require(all(row["source"] == row["target"] == "verified" for row in before["anchorEndpoints"]),
            "baseline authored anchors were already invalid")

    commits = {}
    commit_shas = {}
    for name in NAMES:
        package = artifacts / "commits" / name
        spec = load(package / "commit.json")
        profession = spec["profession"]
        source = package / "section.tomo"
        require(spec["baseManifestSha256"] == before["manifestSha256"],
                f"{name} did not branch from common base manifest")
        require(spec["resultSectionSha256"] == digest(source), f"{name} source SHA mismatch")
        base = next(s for s in before["manifest"]["sections"] if s["profession"] == profession)
        require(spec["baseSectionSha256"] == base["sha256"] and spec["projectId"] == base["projectId"],
                f"{name} did not branch from actual original compartment")
        require(bool(spec["changes"]), f"{name} contains no real native delta")
        dep = regenerated / f"{name}.deps.json"
        ref = regenerated / f"{name}.refs.json"
        output_json(dep, spec["dependencies"])
        output_json(ref, spec["references"])
        dest = regenerated / name
        issued = cli(f"commit-{name}", "discipline-merge", "commit", baseline,
                     "--profession", profession, "--source", source,
                     "--dependencies", dep, "--references", ref, "--out", dest)
        require(issued["commit"] == spec, f"{name} host/CLI commit differs")
        require(load(dest / "commit.json") == spec, f"{name} new commit JSON differs")
        require(digest(dest / "section.tomo") == digest(source), f"{name} recreated section differs")
        require(issued["commitSha256"] == digest(dest / "commit.json") == digest(package / "commit.json"),
                f"{name} canonical commit identity SHA mismatch")
        require(load(dest / "index.json") == load(package / "index.json"), f"{name} package index differs")
        commits[name] = dest
        commit_shas[name] = issued["commitSha256"]

    require(load(commits["c-safe"] / "commit.json")["dependencies"] == [commit_shas["a-safe"]],
            "construction prerequisite should name exact Architecture commit")
    immutable_commits = files(regenerated)
    previews = {}
    for scenario, names in SCENARIOS.items():
        flags = [item for name in names for item in ("--commit", commits[name])]
        verified = cli(f"preview-{scenario}", "discipline-merge", "preview-merge", baseline, *flags)
        reverse = [item for name in reversed(names) for item in ("--commit", commits[name])]
        repeat = cli(f"preview-{scenario}-permuted", "discipline-merge", "preview-merge",
                     baseline, *reverse)
        require(verified == repeat, f"{scenario} depends on incidental CLI input order")
        require(verified["preview"] == host_reports[scenario]
                and verified["previewSha256"] == host_preview_shas[scenario],
                f"{scenario} native host and cold CLI report or preview SHA differ")
        previews[scenario] = verified["preview"]
        identities = [issue["id"] for issue in previews[scenario]["conflicts"]]
        require(all(identities) and len(identities) == len(set(identities)),
                "meeting-ready conflict IDs missing or duplicated")

    valid = previews["valid"]
    require(valid["ready"] is True and not valid["conflicts"], "legal four-way edit not clean")
    require(valid["spatial"] and all(
        not scenario["report"]["inventoryIssues"] and
        not any(pair["proof"]["kind"] in ("hardClash", "unverified")
                for pair in scenario["report"]["pairs"])
        for scenario in valid["spatial"]),
        "positive four-profession result did not have complete native spatial evidence")
    require(set(valid["mergeOrder"]) == {commit_shas[name] for name in SCENARIOS["valid"]},
            "merge order does not contain exactly the four valid packages")
    require(valid["mergeOrder"].index(commit_shas["a-safe"])
            < valid["mergeOrder"].index(commit_shas["c-safe"]),
            "dependency DAG does not precede its consumer")
    missing = previews["missing"]
    require(missing["ready"] is False and any(
        node["sha256"] == commit_shas["c-safe"] and commit_shas["a-safe"] in node["missing"]
        for node in missing["dependencyDag"]),
        "missing exact dependency not attributed to consumer")
    for scenario, kind in (("missing", "missingDependency"), ("concurrent", "sameEntity"),
                           ("ambiguous", "reference"), ("ambiguous", "ambiguousReference")):
        report = previews[scenario]
        require(report["ready"] is False, f"{scenario} incorrectly merge-ready")
        require(any(issue["kind"] == kind for issue in report["conflicts"]),
                f"{scenario} did not contain expected {kind} conflict")

    a_changes = load(commits["a-safe"] / "commit.json")["changes"]
    b_changes = load(commits["a-conflict"] / "commit.json")["changes"]
    a_ids = {c["nativeId"] for c in a_changes if c["namespace"] == "entity"}
    b_ids = {c["nativeId"] for c in b_changes if c["namespace"] == "entity"}
    require(any(issue["kind"] == "sameEntity" and issue["profession"] == "architecture" and
                issue["namespace"] == "entity" and issue["nativeId"] in (a_ids & b_ids) and
                set(issue["commits"]) == {commit_shas["a-safe"], commit_shas["a-conflict"]}
                for issue in previews["concurrent"]["conflicts"]),
            "same-entity conflict not tied to the actual concurrent native deltas")
    require(any(review["status"] == "ambiguous" and review["profession"] == "architecture"
                for review in previews["ambiguous"]["referenceReviews"]),
            "actual authored architecture split anchor was not marked unresolved")
    verify_spatial_clash(previews["collision"], 4.0, "construction")
    verify_spatial_clash(previews["native_collision"], 4.0, "contained-native",
                         require_boolean=True)
    verify_triangle_boundary(previews["triangle_boundary"])

    after = cli("baseline-after", "profession-project", "verify", baseline)
    require(after == before, "baseline full native history/geometry receipt changed")
    require(files(artifacts) == immutable_host, "native source bundle or package bytes changed")
    require(files(regenerated) == immutable_commits, "preview wrote to independent CLI packages")
    output_json(args.out / "review.json", {
        "schema": "tomo.pack8.discipline-merge-witness/1",
        "binaries": {"tomo3d": digest(args.cli), "nativeHostTest": digest(args.host_test)},
        "observations": observations, "commitShas": commit_shas, "baseReceipt": before,
        "unalteredHostBytes": immutable_host, "unalteredCommitBytes": immutable_commits,
        "previews": previews, "previewShas": host_preview_shas,
    })


def verify_spatial_clash(preview, expected_volume, construction_id, *, require_boolean=False):
    # The expected fixture is a 2 × 2 × 2 m Construction box entering a
    # 5 × 6 × 4 m Architecture office through its x=5 boundary. A single
    # positive overlap volume is 1 × 2 × 2 = 4 m³; contact is not sufficient.
    # A separate contained analytic rectangular prism has native volume
    # 4 m³ and must exercise the native B-Rep Boolean, not the rectangular
    # support proof.
    require(preview["ready"] is False, "native hard clash incorrectly merge-ready")
    hard = [issue for issue in preview["conflicts"]
            if issue["kind"] in ("spatial", "spatialCollision") and not issue["unverified"]]
    require(len(hard) == 1, "expected one explicitly certified hard-clash conflict")
    conflict = hard[0]
    spatial = preview["spatial"][conflict["scenario"]]["report"]
    require(not spatial["inventoryIssues"], "clash fixture had unresolved native inventory")
    pair = spatial["pairs"][conflict["pair"]]
    require(pair["proof"]["kind"] == "hardClash", "conflict does not identify positive material")
    require({pair["first"]["profession"], pair["second"]["profession"]}
            == {"architecture", "construction"}, "reported wrong collision pair")
    require({pair["first"]["entityId"], pair["second"]["entityId"]} == {"office", construction_id},
            "collision pair lost actual stable native entity IDs")
    witnesses = ("native_brep_intersection_solid",) if require_boolean else (
        "certified_rectangular_support_intervals", "native_brep_intersection_solid")
    require(pair["proof"]["witness"] in witnesses,
            "a mere bounding-box overlap is not a positive material-intersection certificate")
    require(math.isclose(pair["proof"]["intersectionVolumeM3"], expected_volume, abs_tol=1e-10),
            "exact material overlap volume differs from independently known fixture dimensions")


def verify_triangle_boundary(preview):
    # Non-cardinal authored triangular prism: the old strict-only oracle
    # returned Unverified. The current certified native placement/general
    # planar intersection must return the genuine 2 m³ positive overlap.
    verify_spatial_clash(preview, 2.0, "triangle-native", require_boolean=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for flag in ("cli", "host-test", "out"):
        parser.add_argument(f"--{flag}", type=lambda p: Path(p).resolve(), required=True)
    parser.add_argument("--test-filter", default="pack8_")
    run(parser.parse_args())


if __name__ == "__main__":
    main()
