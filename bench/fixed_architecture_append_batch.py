#!/usr/bin/env python3
"""Compare 10 fresh native appends against one native multi-batch process.

Use a Pack 4 release tomo3d and fixed_architecture_bench from the same build.
FIXTURES must include the original 10,000-body fixture from its manifest and its
one-body sentinel target. Each 1,000-body batch is sliced from that fixed native
graph, preserving geometry, stable IDs, shared layers and complete floor groups.
No OS caches are flushed; each measured child process is fresh. Input generation,
external digest verification and independent cold Undo/Redo proof are reported
separately from the measured CLI command wall time. Only successful,
byte-identical results are eligible for a speedup.
"""
import argparse
import json
import platform
import re
import subprocess
from pathlib import Path
from time import perf_counter

from fixed_architecture_cli import check, file_identity, legacy, load, sha

BATCHES = 10
BODIES_PER_BATCH = 1000


def persist(path, value):
    tmp = path.with_suffix(".tmp")
    tmp.write_text(json.dumps(value, indent=2, allow_nan=False)+"\n", encoding="utf-8")
    tmp.replace(path)


def invoke(raw, label, binary, args):
    result, receipt = legacy.run(raw, label, binary, args)
    timing = (raw / f"{label}.time.txt").read_text(encoding="utf-8", errors="replace")
    rss = re.search(r"Maximum resident set size \(kbytes\):\s*(\d+)", timing)
    result["peak_rss_kib"] = int(rss.group(1)) if rss else None
    result["raw"] = {key: f"raw/{label}.{name}" for key, name in
                     (("stdout", "stdout.json"), ("stderr", "stderr.txt"), ("timing", "time.txt"))}
    if result["return_code"] != 0:
        result["failure"] = (raw / f"{label}.stderr.txt").read_text(
            encoding="utf-8", errors="replace")[-3000:]
    return result, receipt


def verify_receipt(result, receipt, checkpoint, revision, objects, undo_depth, target_sha):
    check(result["return_code"] == 0, f"{result['label']} exited {result['return_code']}")
    check(receipt["ok"] is True and receipt["revision"] == revision,
          "unexpected append status/revision")
    check(receipt["undo_depth"] == undo_depth and receipt["redo_depth"] == 0,
          "undo/redo depth differs from independent appends")
    check(receipt["document"]["objects"] == objects and receipt["document"]["instances"] == 0 and
          receipt["document"]["groups"] == (objects - 1) // 100,
          "append did not retain sentinel/native body and group inventory")
    check(receipt["target_sha256"] == target_sha, "target pin drift")
    artifact = file_identity(checkpoint)
    check(artifact["sha256"] == receipt["checkpoint_sha256"], "actual archive digest mismatch")
    check(result["peak_rss_kib"] is not None, "process monitor returned no peak RSS")
    result["artifact"] = artifact
    result["verified"] = True
    return artifact


def run(args, report, report_path):
    fixtures = args.fixtures
    raw = args.out / "raw"
    raw.mkdir()
    manifest_file = fixtures / "manifest.json"
    manifest = load(manifest_file)
    model = next(row for row in manifest["fixtures"] if row["count"] == BATCHES * BODIES_PER_BATCH)
    target_row = manifest["target"]
    source = fixtures / model["file"]
    target = fixtures / target_row["file"]
    inputs = [file_identity(p) for p in (manifest_file, source, target)]
    for item, row in ((inputs[1], model), (inputs[2], target_row)):
        check((item["bytes"], item["sha256"]) ==
              (row["checkpointBytes"], row["checkpointSha256"]), "native fixture pin mismatch")
    check(target_row["count"] == 1 and target_row["revision"] == 1,
          "expected original one-body append sentinel")
    generated = args.out / "sources"
    setup, _ = invoke(raw, "fixture-split", args.helper, ["append-sources", source, generated])
    report["fixture_split"] = setup
    check(setup["return_code"] == 0, "fixture split failed; see raw receipts")
    append_manifest = generated / "manifest.json"
    staged = load(append_manifest)
    check(staged["schema"] == "tomo.cli.document-append-batch/1" and
          len(staged["sources"]) == BATCHES, "unexpected batch manifest")
    inputs.append(file_identity(append_manifest))
    for stage in staged["sources"]:
        item = file_identity(generated / stage["path"])
        check(item["sha256"] == stage["sha256"], "source batch pin mismatch")
        check(stage["reuse_definitions"] == [], "flat benchmark source has unexpected reuse")
        inputs.append(item)
    report["immutable_inputs"] = inputs
    base_revision = target_row["revision"]
    base_hash = target_row["checkpointSha256"]

    for implementation in args.order:
        rows = []
        report[implementation] = {"commands": rows}
        measurement = report[implementation]
        start = perf_counter()
        if implementation == "cold_chain":
            prior = target
            prior_hash = base_hash
            for index, stage in enumerate(staged["sources"], 1):
                checkpoint = args.out / f"chain-{index:02}.json"
                logged, receipt = invoke(raw, f"cold-{index:02}", args.binary,
                    ["kernel", "append-document", prior, "--source", generated/stage["path"],
                     "--expect-revision", base_revision+index-1, "--expect-target-sha256", prior_hash,
                     "--expect-source-sha256", stage["sha256"], "--checkpoint-out", checkpoint,
                     "--checkpoint-schema", "compact"])
                rows.append(logged)
                artifact = verify_receipt(logged, receipt, checkpoint, base_revision+index,
                    index*BODIES_PER_BATCH+1, index+1, prior_hash)
                check(receipt["source_sha256"] == stage["sha256"], "source pin drift")
                if prior != target and not args.keep_intermediate:
                    prior.unlink()
                prior = checkpoint
                prior_hash = artifact["sha256"]
                persist(report_path, report)
        else:
            checkpoint = args.out / "single.json"
            logged, receipt = invoke(raw, "single-batch", args.binary,
                ["kernel", "append-document-batch", target, "--manifest", append_manifest,
                 "--expect-revision", base_revision, "--expect-target-sha256", base_hash,
                 "--checkpoint-out", checkpoint])
            rows.append(logged)
            artifact = verify_receipt(logged, receipt, checkpoint, base_revision+BATCHES,
                BATCHES*BODIES_PER_BATCH+1, BATCHES+1, base_hash)
            check(receipt["checkpoint_bytes"] == artifact["bytes"] and
                  len(receipt["batches"]) == BATCHES, "batch receipt omitted completed stages")
            for index, (reported, stage) in enumerate(zip(receipt["batches"], staged["sources"]), 1):
                check(reported["source_sha256"] == stage["sha256"] and
                      reported["base_revision"] == base_revision+index-1 and
                      reported["revision"] == base_revision+index and
                      reported["undo_depth"] == index+1 and reported["redo_depth"] == 0 and
                      reported["document"]["objects"] == index*BODIES_PER_BATCH+1 and
                      reported["document"]["groups"] == 10*index,
                      f"batch receipt drift at stage {index}")
        measurement["measured_cli_wall_seconds"] = sum(r["wall_seconds"] for r in rows)
        measurement["observed_pipeline_wall_seconds_with_external_checks"] = perf_counter()-start
        measurement["max_peak_rss_kib"] = max(r["peak_rss_kib"] for r in rows)
        measurement["final_checkpoint"] = artifact
        persist(report_path, report)
    chain = report["cold_chain"]["final_checkpoint"]
    batch = report["single_process"]["final_checkpoint"]
    check(chain["bytes"] == batch["bytes"] and chain["sha256"] == batch["sha256"],
          "final compact checkpoint is not byte-identical")
    report["byte_exact_final_checkpoint"] = True

    # Both byte-identical carriers are now verified by strict cold decoding
    # one representative, preserving the complete object graph and all ten
    # independent Undo and Redo boundaries against the original fixed source.
    verified, proof = invoke(raw, "cold-integrity-proof", args.helper,
                            ["append-proof", source, target, batch["file"]])
    report["independent_cold_proof"] = verified
    check(verified["return_code"] == 0 and proof["exactBodiesAndObjectGraph"] is True and
          proof["batchesUndone"] == proof["batchesRedone"] == BATCHES,
          "cold topology or Undo/Redo failed")
    verified["receipt"] = proof
    check(proof["count"] == BATCHES*BODIES_PER_BATCH+1 and
          proof["historyDepths"] == [BATCHES+1, 0], "cold revision inventory drift")
    check(all(file_identity(item["file"]) == item for item in inputs), "immutable input changed")
    report["all_inputs_unchanged"] = True
    report["cli_speedup_ratio"] = (report["cold_chain"]["measured_cli_wall_seconds"] /
                                     report["single_process"]["measured_cli_wall_seconds"])
    report["status"] = "verified"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("binary", "helper", "fixtures", "out"):
        parser.add_argument(f"--{name}", type=lambda p: Path(p).resolve(), required=True)
    parser.add_argument("--batch-first", action="store_true", help="Counterbalance the timing order")
    parser.add_argument("--keep-intermediate", action="store_true")
    args = parser.parse_args()
    args.order = ["cold_chain", "single_process"]
    if args.batch_first:
        args.order.reverse()
    args.out.mkdir()
    report_path = args.out / "measurement-summary.json"
    report = {
        "schema": "tomo.fixed-architecture-batch-append-benchmark/1",
        "status": "in_progress",
        "platform": platform.platform(),
        "cli": file_identity(args.binary),
        "native_helper": file_identity(args.helper),
        "order": args.order,
        "batches": BATCHES,
        "bodies_per_batch": BODIES_PER_BATCH,
        "method": "Fresh Linux children, ordinary OS cache; cold chain peak is max per command, not sum.",
    }
    try:
        run(args, report, report_path)
    except (OSError, KeyError, ValueError, StopIteration, subprocess.SubprocessError) as err:
        report["status"] = "failed"
        report["failure"] = str(err)
        raise
    finally:
        persist(report_path, report)
    print(json.dumps({key: report[key] for key in
                      ("status", "cli_speedup_ratio", "byte_exact_final_checkpoint")}))


if __name__ == "__main__":
    main()
