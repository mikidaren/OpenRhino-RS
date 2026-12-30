#!/usr/bin/env python3
"""Cross-check Pack 7 with fresh native Tauri and production tomo3d processes.

Use Python 3.11+, a Tauri library test binary and tomo3d from the same checkout.
The host test exports a synthetic pre-decision project and a separately saved
post-decision project into TOMO_PACK7_WITNESS_OUT. CLI review runs on new copies
and cannot write to those source inputs. No graphical Windows result is implied.
"""

import argparse
import hashlib
import json
import math
import os
import subprocess
from pathlib import Path
from time import perf_counter


def require(test, reason):
    if not test:
        raise RuntimeError(reason)


def load(path):
    return json.loads(path.read_bytes())


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def write_json(path, value):
    with path.open("x", encoding="utf-8") as out:
        json.dump(value, out, indent=2, allow_nan=False)
        out.write("\n")


def run(args):
    args.out.mkdir(mode=0o700)
    raw = args.out / "raw"
    raw.mkdir()
    artifacts = args.out / "host"
    artifacts.mkdir(mode=0o700)
    observations = {}

    def invoke(label, argv, *, env=None, limit=90):
        start = perf_counter()
        try:
            result = subprocess.run(argv, capture_output=True, env=env, timeout=limit, check=False)
        except subprocess.TimeoutExpired as error:
            (raw / f"{label}.stdout").write_bytes(error.stdout or b"")
            (raw / f"{label}.stderr").write_bytes(error.stderr or b"")
            raise
        observations[label] = {"wallSeconds": perf_counter() - start, "returnCode": result.returncode}
        (raw / f"{label}.stdout").write_bytes(result.stdout)
        (raw / f"{label}.stderr").write_bytes(result.stderr)
        require(result.returncode == 0, f"{label} failed; see {raw}")
        return result.stdout

    result = invoke("native-tauri-witness", [
        args.host_test, args.test_filter, "--nocapture"
    ], env={**os.environ, "TOMO_PACK7_WITNESS_OUT": str(artifacts)}, limit=300)
    require(b"3 passed; 0 failed" in result, "native split, union/re-extrusion and profession tests did not all execute")

    pending_path = artifacts / args.pending
    resolved_path = artifacts / args.resolved
    hashes = {p: digest(p) for p in [pending_path, resolved_path]}
    require(hashes[pending_path] != hashes[resolved_path], "host decision archives are identical")

    def cli(label, *arguments):
        reply = json.loads(invoke(label, [args.cli, *arguments]))
        require(reply.get("ok") is True, f"{label} did not report success")
        return reply

    pending = cli("pending-first-cold", "reference-lineage", "inspect", pending_path)
    require(pending == cli("pending-second-cold", "reference-lineage", "inspect", pending_path),
            "pending typed report drifted between cold processes")
    require(pending["sourceSha256"] == hashes[pending_path], "pending SHA-256 differs")
    split = next((row for row in pending["lineage"]["ambiguities"] if row["kind"] == "split"), None)
    require(split is not None and len(split["candidates"]) >= 2,
            "missing genuine split with at least two candidate geometries")
    require(any(ref["kind"] == "program" for ref in split["affectedReferences"]),
            "split ambiguity did not identify an affected brief requirement")
    shares = [candidate["volumeFraction"] for candidate in split["candidates"]]
    require(all(isinstance(share, (float, int)) and 0 < share < 1 for share in shares)
            and math.isclose(sum(shares), 1, abs_tol=1e-10), "native split volume shares invalid")
    require(len({row["geometry"]["entityId"] for row in split["candidates"]}) == len(shares),
            "ambiguous candidates repeated a native geometry ID")
    # Independent dimensions of the host's fixed 5 × 6 × 4 m office split
    # at x = 2 m. Cut faces contribute to both outputs' surface areas.
    expected = {"office": (48.0, 88.0, 0.4), "office-inside": (72.0, 108.0, 0.6)}
    require({row["geometry"]["entityId"] for row in split["candidates"]} == set(expected),
            "native office fragment IDs changed")
    for row in split["candidates"]:
        part = row["geometry"]
        for actual, target in zip((part["volumeM3"], part["areaM2"], row["volumeFraction"]),
                                  expected[part["entityId"]]):
            require(math.isclose(actual, target, abs_tol=1e-10),
                    f"native fragment {part['entityId']} measurement differs: {actual} vs {target}")

    after_host = cli("host-resolved-first-cold", "reference-lineage", "inspect", resolved_path)
    require(after_host == cli("host-resolved-second-cold", "reference-lineage", "inspect", resolved_path),
            "host-resolved typed report drifted between cold processes")
    require(after_host["sourceSha256"] == hashes[resolved_path], "resolved SHA-256 differs")
    def same_edge(row):
        return row["revision"] == split["revision"] and row["component"] == split["component"]

    require(not any(map(same_edge, after_host["lineage"]["ambiguities"]))
            and any(map(same_edge, after_host["lineage"]["decisions"])),
            "host decision did not persist the same split adjudication")
    require(after_host["programReport"] ==
            cli("host-resolved-program-brief", "program-brief", resolved_path)["report"],
            "lineage inspection and program-brief report disagree after cold reopen")

    native = load(artifacts / "native-split-receipt.json")
    host_pending = load(artifacts / "host-pending.report.json")
    host_resolved = load(artifacts / "host-resolved.report.json")
    raw_reply = native["result"]["reply"]
    raw_change = raw_reply["output"]["change"]
    candidate_ids = {row["geometry"]["bodyId"] for row in split["candidates"]}
    witnessed = [row for row in raw_change["topology"]["split"]
                 if row["from"]["entity"]["kind"] == "body"
                 and {part["body"] for part in row["into"]} == candidate_ids]
    require(raw_reply["revision"] == split["revision"] == pending["revision"]
            and len(witnessed) == 1 and candidate_ids <= set(raw_change["upserted"]),
            "lineage candidates do not match the actual committed body split receipt")
    for host, cold in ((host_pending, pending), (host_resolved, after_host)):
        require(host["revision"] == cold["revision"]
                and host["report"] == cold["lineage"]
                and host["program"] == cold["programReport"],
                "typed live Tauri and cold CLI receipts disagree")

    decision_path = args.out / "cli-decision.json"
    output = args.out / "cli-resolved.tomo"
    write_json(decision_path, {
        "revision": split["revision"], "component": split["component"],
        "actor": "Pack 7 independent witness",
        "reason": "Retain both certified parts in the split volume ledger.",
        "resolution": {"kind": "splitProportionally", "basis": "volume"},
    })
    cli_resolved = cli("cli-resolve", "reference-lineage", "resolve", pending_path,
                       "--decision", decision_path, "--expect-source-sha256",
                       hashes[pending_path], "--out", output)
    cold_cli = cli("cli-resolved-cold", "reference-lineage", "inspect", output)
    require(digest(output) == cli_resolved["outputSha256"] == cold_cli["sourceSha256"],
            "CLI publication does not match the independent cold digest")
    for key in ("checkpointSha256", "projectId", "revision", "undoDepth", "redoDepth"):
        require(cold_cli[key] == pending[key], f"CLI-only adjudication altered {key}")
    original, adjudicated = load(pending_path), load(output)
    for archive in (original, adjudicated):
        archive["projectMetadata"]["options"].pop("referenceLineage")
    require(original == adjudicated,
            "CLI-only adjudication changed managed fields outside reserved lineage metadata")
    require(cold_cli["lineage"] == cli_resolved["lineage"]
            and cold_cli["programReport"] == cli_resolved["programReport"],
            "CLI decision response differs from its independently read output")
    require(not any(map(same_edge, cold_cli["lineage"]["ambiguities"])),
            "proportional CLI adjudication left the chosen split pending")
    require(cold_cli["programReport"] ==
            cli("cli-resolved-program-brief", "program-brief", output)["report"],
            "program-brief report did not use CLI decision projection")
    # Independently cold open all four native compartments from both actual
    # host-produced outer bundles, then extract the edited one through CLI.
    bundles = {}
    for phase in ("pending", "resolved"):
        bundle = artifacts / f"{phase}-profession.tomo"
        hashes[bundle] = digest(bundle)
        checked = cli(f"{phase}-profession-full", "profession-project", "verify", bundle)
        section = args.out / f"{phase}-architecture.tomo"
        cli(f"{phase}-profession-extract", "profession-project", "extract", bundle,
            "--profession", "architecture", "--out", section)
        architecture = cli(f"{phase}-architecture-reference", "reference-lineage", "inspect",
                           section, "--bundle", bundle)
        bundles[phase] = (checked, architecture, section)
    pre, pre_arch, pre_file = bundles["pending"]
    post, post_arch, post_file = bundles["resolved"]
    anchor = "planning-architecture-office"
    def endpoint(report):
        return next(row for row in report["anchorEndpoints"] if row["id"] == anchor)

    require(endpoint(pre)["target"] == "ambiguous" and endpoint(post)["target"] == "verified",
            "CLI did not see the host's ambiguous-to-verified cross-profession endpoint")
    untouched = {"planning", "landscape", "construction"}
    def other_compartments(report, field):
        rows = report["manifest"]["sections"] if field == "sections" else report[field]
        return {row["profession"]: row for row in rows if row["profession"] in untouched}

    for field in ("sections", "loadedSections"):
        left, right = (other_compartments(report, field) for report in (pre, post))
        require(left.keys() == untouched and left == right,
                f"untouched compartment {field} were not byte/topology identical")
    require(pre["manifest"]["anchors"] == post["manifest"]["anchors"],
            "explicit decision rewrote immutable cross-profession anchor origins")
    references = [ref for row in pre_arch["lineage"]["ambiguities"]
                  for ref in row["affectedReferences"]]
    for kind in ("program", "anchor", "ifcAssignment"):
        require(any(ref["kind"] == kind for ref in references),
                f"actual cross-profession ambiguity omitted affected {kind} evidence")
    cold_host = load(artifacts / "host-profession.report.json")
    require(cold_host["report"] == post_arch["lineage"]
            and cold_host["program"] == post_arch["programReport"],
            "resolved profession Tauri and CLI cold references differ")
    pre_ifc, post_ifc = (load(p)["ifcSources"] for p in (pre_file, post_file))
    require(pre_ifc and pre_ifc == post_ifc, "original IFC source attachments did not survive")
    require(all(digest(path) == sha for path, sha in hashes.items()), "host source bytes changed")
    write_json(args.out / "review.json", {
        "schema": "tomo.pack7.reference-lineage-witness/1",
        "binaries": {"tomo3d": digest(args.cli), "nativeTauriTest": digest(args.host_test)},
        "observations": observations, "split": split,
        "hostSources": {path.name: sha for path, sha in hashes.items()},
        "cliOutputSha256": digest(output), "unchangedCheckpointSha256": pending["checkpointSha256"],
        "pending": pending, "resolvedByHost": after_host, "resolvedByCli": cold_cli,
        "professionPending": pre, "professionResolved": post,
        "professionArchitecturePending": pre_arch, "professionArchitectureResolved": post_arch,
    })


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for flag in ("cli", "host-test", "out"):
        parser.add_argument(f"--{flag}", type=lambda p: Path(p).resolve(), required=True)
    parser.add_argument("--test-filter", default="pack7_")
    parser.add_argument("--pending", default="pending.tomo")
    parser.add_argument("--resolved", default="resolved.tomo")
    args = parser.parse_args()
    run(args)


if __name__ == "__main__":
    main()
