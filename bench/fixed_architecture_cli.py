#!/usr/bin/env python3
"""Run the fixed native architectural benchmark with real fresh processes.

Run the native fixture helper once, then pass the immutable input directory and
the actual release CLI/helper binaries. Timing includes process launch, I/O and
verification where documented. No OS caches are flushed. Genuine failures stay
in the report; smaller substitutes are not used when a large tier refuses.
"""
import argparse
import hashlib
import importlib.util
import json
import os
import platform
import re
import shutil
import statistics
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
PREVIOUS = REPO / "crates/tomo-cli/bench"
ALL_TASKS = ("startup", "dxf", "append", "save", "cold", "ifc", "3dm", "step")
FIXED_COUNTS = (200, 1500, 10000)


def imported_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Cannot load existing benchmark support: {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


legacy = imported_module("large_native_runner", PREVIOUS / "perf_large_run.py")
dxf_generator = imported_module("large_dxf_generator", PREVIOUS / "perf_large_fixture.py")


def sha(path):
    with Path(path).open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def file_identity(path):
    path = Path(path)
    return {"file": str(path), "bytes": path.stat().st_size, "sha256": sha(path)}


def load(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def near(actual, expected, tolerance=1e-9):
    if isinstance(expected, dict):
        return isinstance(actual, dict) and all(near(actual.get(key), val, tolerance)
                                                 for key, val in expected.items())
    if isinstance(expected, list):
        return isinstance(actual, list) and len(actual) == len(expected) and all(
            near(a, b, tolerance) for a, b in zip(actual, expected))
    if isinstance(expected, (int, float)) and not isinstance(expected, bool):
        return isinstance(actual, (int, float)) and abs(actual-expected) <= tolerance*max(1., abs(expected))
    return actual == expected


def check(condition, message):
    if not condition:
        raise ValueError(message)


class Benchmark:
    def __init__(self, binary, helper, output, fixtures, tasks, counts, discard):
        self.binary, self.helper, self.output = binary, helper, output
        self.fixtures, self.tasks, self.counts, self.discard = fixtures, tasks, counts, discard
        self.raw = output / "raw"
        self.artifacts = output / "artifacts"
        self.raw.mkdir()
        self.artifacts.mkdir()
        self.sources = {}
        self.summary = {
            "schema": "tomo.fixed-native-architecture-cli/1",
            "status": "in_progress",
            "scope": "fresh process native headless production CLI/helper on same fixed synthetic architecture; not viewport FPS, desktop GPU or hardware timing",
            "platform": platform.platform(),
            "python": platform.python_version(),
            "cpu_count": os.cpu_count(),
            "cli": file_identity(binary),
            "native_helper": file_identity(helper),
            "tasks": list(tasks),
            "fixture_counts": list(counts),
            "all_fixture_sources_unchanged": None,
            "results": [],
        }

    def watch(self, path, digest=None, length=None):
        identity = file_identity(path)
        if digest is not None:
            check(identity["sha256"] == digest, f"Input SHA mismatch: {path}")
        if length is not None:
            check(identity["bytes"] == length, f"Input byte count mismatch: {path}")
        self.sources[str(Path(path).resolve())] = identity
        return identity

    def persist(self):
        self.summary["source_files"] = list(self.sources.values())
        temp = self.output / "measurement-summary.tmp"
        temp.write_text(json.dumps(self.summary, indent=2, sort_keys=True, allow_nan=False)+"\n", encoding="utf-8")
        temp.replace(self.output / "measurement-summary.json")

    def invoke(self, label, binary, args, verifier, *, artifact=None, stdout_text=False):
        # The previous published benchmark's helper already performs true
        # wait4 per-child measurements or GNU time -v. Retain all raw receipts.
        result, receipt = legacy.run(self.raw, label, binary, args)
        result["verified"] = False
        result["scope"] = label
        timing = self.raw / (label+".time.txt")
        raw = timing.read_text(encoding="utf-8", errors="replace") if timing.exists() else ""
        rss = re.search(r"Maximum resident set size \(kbytes\):\s*(\d+)", raw)
        if rss:
            result["peak_rss_kib"] = int(rss.group(1))
            result["peak_rss_mib"] = int(rss.group(1)) / 1024
        else:
            result["peak_rss_kib"] = None
            result["peak_rss_mib"] = None
        result["raw_receipt"] = str(Path("raw") / (label+".stdout.json"))
        result["raw_stderr"] = str(Path("raw") / (label+".stderr.txt"))
        result["raw_timing"] = str(Path("raw") / (label+".time.txt"))
        if result["return_code"] != 0:
            result["failure"] = (self.raw / (label+".stderr.txt")).read_text(
                encoding="utf-8", errors="replace")[-3000:]
        else:
            try:
                evidence = verifier(
                    (self.raw / (label+".stdout.json")).read_text(encoding="utf-8")
                    if stdout_text else receipt
                )
                result["evidence"] = evidence
                if artifact is not None:
                    result["artifact"] = file_identity(artifact)
                result["verified"] = True
            except Exception as error:
                result["failure"] = str(error)
        self.summary["results"].append(result)
        self.persist()
        print(json.dumps({"label":label,"verified":result["verified"],
                          "wall_seconds":result["wall_seconds"],
                          "peak_rss_mib":result["peak_rss_mib"],
                          "failure":result.get("failure")}), flush=True)
        return result, receipt

    def skipped(self, label, reason):
        self.summary["results"].append({"label":label,"verified":False,"skipped":True,"failure":reason})
        self.persist()

    def remove(self, *paths):
        # Optional space-saving run: keep hashes/bytes and raw verification
        # receipts, discard bulky derived artifacts only after their cold proof.
        if self.discard:
            for path in paths:
                if path.is_dir():
                    shutil.rmtree(path)
                elif path.exists():
                    path.unlink()

    def startup(self, repeats):
        rows = []
        for i in range(repeats):
            def verify(text):
                check("tomo3d" in text and "kernel" in text, "CLI did not return actual help")
                return {"help_bytes": len(text.encode("utf-8"))}
            result, _ = self.invoke(f"startup-{i+1}", self.binary, ["--help"], verify, stdout_text=True)
            rows.append(result)
        passed = [r for r in rows if r["verified"]]
        self.summary["startup_summary"] = {
            "repeats":len(rows),"verified":len(passed),
            "median_seconds":statistics.median(r["wall_seconds"] for r in passed) if passed else None,
            "max_seconds":max((r["wall_seconds"] for r in passed),default=None),
            "max_peak_rss_kib":max((r["peak_rss_kib"] for r in passed if r["peak_rss_kib"] is not None), default=None),
        }
        self.persist()

    def dxf(self, directory):
        if directory is None:
            directory = self.output / "generated-dxf"
            directory.mkdir()
            manifest = dxf_generator.generate(directory, 50, 30, 40)
            (directory / "dxf-manifest.json").write_text(json.dumps(manifest,indent=2)+"\n", encoding="utf-8")
        manifest_path = directory / "dxf-manifest.json"
        self.watch(manifest_path)
        source = load(manifest_path)
        check(source["bytes"] >= 40_000_000, "fixed DXF must be at least 40 MB of authored entities")
        drawing = directory / source["path"]
        self.watch(drawing, source["sha256"], source["bytes"])
        self.summary["dxf_fixture"] = source
        pages = self.artifacts / "drawing-pages"
        result, _ = self.invoke("dxf-source-pages", self.binary,
            ["kernel","dxf-prepare-source-pages",drawing,"--limit",256,
             "--expect-source-sha256",source["sha256"],"--include-ordinary-attributed","--out",pages],
            lambda receipt: legacy.verify_pages(pages,source,receipt),
            artifact=pages/"index.json")
        if result["verified"]:
            self.remove(pages)

    def native(self):
        manifest_path = self.fixtures / "manifest.json"
        self.watch(manifest_path)
        manifest = load(manifest_path)
        targets = manifest["target"]
        target = self.fixtures / targets["file"]
        self.watch(target, targets["checkpointSha256"], targets["checkpointBytes"])
        models = {row["count"]:row for row in manifest["fixtures"]}
        for n in self.counts:
            fixture = models[n]
            print(f"Building tier {n}: {fixture['file']}", flush=True)
            source = self.fixtures / fixture["file"]
            self.watch(source, fixture["checkpointSha256"], fixture["checkpointBytes"])
            mapping = self.fixtures / fixture["ifcMappingFile"]
            self.watch(mapping)
            self.watch(self.fixtures / fixture["measurementsFile"])
            if "append" in self.tasks:
                out = self.artifacts / f"appended-{n}.json"
                def verify_append(r):
                    check(r.get("ok") is True,"append native receipt not OK")
                    check(r["revision"] == targets["revision"]+1,"append must commit in one revision")
                    check(r["source_sha256"] == fixture["checkpointSha256"] and
                          r["target_sha256"] == targets["checkpointSha256"],"append source pin drift")
                    check(sha(out) == r["checkpoint_sha256"],"committed checkpoint SHA mismatch")
                    check(out.stat().st_size > 0,"empty append checkpoint")
                    check(r["document"]["objects"] == n + targets["count"] and
                          r["document"]["instances"] == 0, "append graph inventory mismatch")
                    check(r["undo_depth"] == 2 and r["redo_depth"] == 0, "append lost atomic undo history")
                    return {k:r[k] for k in ("revision","undo_depth","redo_depth","document","checkpoint_sha256")}
                result, _ = self.invoke(f"append-{n}", self.binary,
                    ["kernel","append-document",target,"--source",source,
                     "--expect-revision",targets["revision"],
                     "--expect-target-sha256",targets["checkpointSha256"],
                     "--expect-source-sha256",fixture["checkpointSha256"],
                     "--checkpoint-out",out,"--checkpoint-schema","compact"],verify_append,artifact=out)
                if result["verified"]:
                    def verify_appended(r):
                        check(r["count"] == n+targets["count"], "cold append lost native bodies")
                        check(r["revision"] == targets["revision"]+1, "cold append revision drift")
                        check(r["historyDepths"] == [2,0], "cold append undo history drift")
                        return r
                    cold, _=self.invoke(f"append-cold-{n}",self.helper,["cold",out],verify_appended)
                    if cold["verified"]:
                        self.remove(out)
                else:
                    self.skipped(f"append-cold-{n}","native append failed")
            if "save" in self.tasks:
                out=self.artifacts/f"saved-{n}.json"
                def verify_save(r):
                    check(r["revision"]==fixture["revision"], "save revision changed")
                    check(r["sha256"]==sha(out) and r["bytes"]==out.stat().st_size,"saved checkpoint pin mismatch")
                    check(r["sha256"]==fixture["checkpointSha256"] and r["bytes"]==fixture["checkpointBytes"],
                          "compact cold-save changed immutable native archive")
                    return r
                result,_=self.invoke(f"save-{n}",self.helper,["save",source,out],verify_save,artifact=out)
                if result["verified"]:
                    cold,_=self.invoke(f"save-cold-{n}",self.helper,["cold",out],
                                       lambda r:self.verify_geometry(r,fixture))
                    if cold["verified"]:
                        self.remove(out)
                else:
                    self.skipped(f"save-cold-{n}","native save failed")
            if "cold" in self.tasks:
                self.invoke(f"cold-{n}",self.helper,["cold",source],lambda r:self.verify_geometry(r,fixture))
            if "ifc" in self.tasks:
                out=self.artifacts/f"building-{n}.ifc"
                def verify_ifc(r):
                    check(r["complete_scene_export"] and len(r["occurrences"])==n,"physical IFC inventory not complete")
                    return {"native_products":len(r["occurrences"]),"complete_scene_export":True}
                result,_=self.invoke(f"ifc-export-{n}",self.binary,
                    ["ifc","export-model",source,"--mapping",mapping,"--out",out],verify_ifc,artifact=out)
                if result["verified"]:
                    def verify_lint(r):
                        check(r.get("status")=="verified","IFC lint not verified")
                        check(len(r.get("products",[]))==n and not r.get("issues"),"IFC lint inventory/issues")
                        return {"status":r["status"],"products":len(r["products"]),"issues":len(r["issues"])}
                    lint,_=self.invoke(f"ifc-lint-{n}",self.binary,["lint-ifc",out,"--json"],verify_lint)
                    if lint["verified"]:
                        self.remove(out)
                else:
                    self.skipped(f"ifc-lint-{n}","IFC export failed")
            if "3dm" in self.tasks:
                out=self.artifacts/f"building-{n}.3dm"
                def verify_3dm(r):
                    check(r.get("ok") is True and r.get("approximation") is False,"3DM not native exact exchange")
                    check(r["document"]["objects"]==n and len(r["document"]["entity_ids"])==n,
                          "3DM export omitted native bodies")
                    return r["document"]
                result, export=self.invoke(f"3dm-export-{n}",self.binary,
                    ["kernel","3dm-export",source,"--version",8,"--expect-revision",fixture["revision"],"--out",out],
                    verify_3dm,artifact=out)
                if result["verified"]:
                    restored=self.artifacts/f"building-{n}-3dm-cold.json"
                    def verify_import(r):
                        actual=verify_3dm(r)
                        for key in ("layers","materials","groups","definitions","objects","instances","unit_system"):
                            check(actual[key]==export["document"][key], f"3DM cold {key} mismatch")
                        check(sorted(actual["entity_ids"])==sorted(export["document"]["entity_ids"]),
                              "3DM cold native entity IDs changed")
                        return actual
                    imp,_=self.invoke(f"3dm-import-{n}",self.binary,
                        ["kernel","3dm-import",out,"--checkpoint-out",restored],
                        verify_import,artifact=restored)
                    if imp["verified"]:
                        cold,_=self.invoke(f"3dm-cold-{n}",self.helper,["cold",restored],
                            lambda r:self.verify_geometry(r,fixture,revision=False))
                        if cold["verified"]:
                            self.remove(out,restored)
                    else:
                        self.skipped(f"3dm-cold-{n}","3DM import failed")
                else:
                    self.skipped(f"3dm-import-{n}","3DM export failed")
                    self.skipped(f"3dm-cold-{n}","3DM export failed")
            if "step" in self.tasks:
                out=self.artifacts/f"building-{n}.step"
                def verify_step(r):
                    check(r.get("exactBodies") is True,"STEP cold exact body identity not certified")
                    self.verify_geometry(r,fixture,revision=False)
                    check(r["sha256"]==sha(out) and r["bytes"]==out.stat().st_size,"STEP pin mismatch")
                    return r
                result,_=self.invoke(f"step-export-readback-{n}",self.helper,
                    ["step-export",source,out],verify_step,artifact=out)
                if result["verified"]:
                    self.remove(out)

    @staticmethod
    def verify_geometry(receipt,fixture,revision=True):
        check(receipt["count"]==fixture["count"],"cold native body inventory mismatch")
        if revision:
            check(receipt["revision"]==fixture["revision"],"cold native revision mismatch")
            check(receipt["historyDepths"]==fixture["historyDepths"], "cold native history mismatch")
        check(receipt["topology"]==fixture["topology"],"cold native topology mismatch")
        for field in ("volumeM3","areaM2","boundsM"):
            check(near(receipt[field],fixture[field]),f"cold native {field} mismatch")
        return receipt

    def finish(self):
        for path, former in self.sources.items():
            check(file_identity(path)==former,f"fixture source changed: {path}")
        self.summary["all_fixture_sources_unchanged"]=True
        self.summary["completed_all_requested_cases"]=all(r["verified"] for r in self.summary["results"])
        self.summary["complete_fixed_three_tier_gate"]=(set(self.tasks)==set(ALL_TASKS)
            and tuple(self.counts)==FIXED_COUNTS and self.summary["completed_all_requested_cases"])
        self.summary["status"]="complete" if self.summary["completed_all_requested_cases"] else "incomplete"
        self.persist()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",type=Path,required=True,help="Release tomo3d CLI")
    parser.add_argument("--helper",type=Path,required=True,help="Release fixed_architecture_bench executable")
    parser.add_argument("--fixtures",type=Path,required=True,help="Native fixture directory")
    parser.add_argument("--out",type=Path,required=True,help="New output directory")
    parser.add_argument("--dxf-fixture-dir",type=Path,help="Reuse an already generated DXF fixture")
    parser.add_argument("--tasks",nargs="+",choices=ALL_TASKS,default=list(ALL_TASKS))
    parser.add_argument("--counts",nargs="+",type=int,choices=FIXED_COUNTS,default=list(FIXED_COUNTS))
    parser.add_argument("--startup-repeats",type=int,default=5)
    parser.add_argument("--discard-verified-artifacts",action="store_true")
    args=parser.parse_args()
    check(args.startup_repeats>=3,"startup requires at least three fresh process observations")
    check(len(set(args.tasks))==len(args.tasks),"duplicate tasks")
    check(len(set(args.counts))==len(args.counts),"duplicate fixture counts")
    binary,helper,fixtures,out=(p.resolve() for p in (args.binary,args.helper,args.fixtures,args.out))
    out.mkdir()
    runner=Benchmark(binary,helper,out,fixtures,args.tasks,sorted(args.counts),args.discard_verified_artifacts)
    runner.persist()
    try:
        if "startup" in args.tasks:
            runner.startup(args.startup_repeats)
        if "dxf" in args.tasks:
            runner.dxf(args.dxf_fixture_dir.resolve() if args.dxf_fixture_dir else None)
        if set(args.tasks)-{"startup","dxf"}:
            runner.native()
        runner.finish()
    except Exception as error:
        runner.summary["status"]="aborted"
        runner.summary["error"]=str(error)
        runner.persist()
        raise
    if not runner.summary["completed_all_requested_cases"]:
        return 1
    return 0


if __name__=="__main__":
    sys.exit(main())
