#!/usr/bin/env python3
"""Measure one comparable release binary against immutable synthetic fixtures.

Run separately for baseline and candidate, using distinct NEW --out log paths
and the same --artifact-dir path (rename the previous artifacts between runs).
Raw actual receipts, GNU time -v, measured wall time, full page hash checks,
and explicit unverified/refused results are retained. No filesystem cache
purging or source mutations. Run the fixture generator example once.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import time


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def load(path):
    return json.loads(path.read_text())


def verify_source(directory, row):
    path = directory / row["path"]
    assert path.stat().st_size == row["bytes"]
    assert sha(path) == row["sha256"], f"source changed: {path}"
    return path


def run(out, label, binary, args):
    command = [str(binary), *map(str, args)]
    with (out / (label+".stdout.json")).open("xb") as stdout, (out / (label+".stderr.txt")).open("xb") as stderr:
        start = time.perf_counter()
        timing_file=out/(label+".time.txt")
        if Path("/usr/bin/time").is_file():
            method="gnu-time-v"
            process=subprocess.run(["/usr/bin/time","-v","-o",str(timing_file),*command],
                                   stdout=stdout, stderr=stderr)
            code=process.returncode
        else:
            # Some minimal cloud images omit GNU time. wait4 gives the
            # specific child rusage (not the cumulative maximum of prior runs).
            # This is equivalent process RSS evidence on Linux.
            method="linux-wait4"
            process=subprocess.Popen(command,stdout=stdout,stderr=stderr)
            _, status, usage=os.wait4(process.pid,0)
            code=os.waitstatus_to_exitcode(status)
            process.returncode=code
            timing_file.write_text(f"user_seconds: {usage.ru_utime}\nsystem_seconds: {usage.ru_stime}\n"
                                   f"Maximum resident set size (kbytes): {usage.ru_maxrss}\n")
        elapsed = time.perf_counter() - start
    try:
        receipt = load(out / (label+".stdout.json"))
    except (ValueError, UnicodeError):
        receipt = {}
    return {"label":label,"command":command,"return_code":code,"wall_seconds":elapsed,"timing_method":method}, receipt


def verify_pages(output, dxf, receipt):
    index = output/"index.json"
    assert sha(index) == receipt["index_sha256"]
    manifest = load(index)
    for key, source_key in [
        ("source_record_count","expected_source_records"),
        ("curve_count","expected_native_line_fragments"),
        ("label_count","expected_label_locators")]:
        assert receipt[key] == manifest[key] == dxf[source_key]
    assert manifest["source_sha256"] == dxf["sha256"]
    assert manifest["source_bytes"] == dxf["bytes"]
    assert not manifest["complete_geometry"], "labels remain evidence, not native curve geometry"
    assert len(manifest["geometry_pages"]) == dxf["expected_geometry_pages_256"]
    assert len(manifest["label_pages"]) == dxf["expected_label_pages_256"]
    total_bytes = 0
    for entry in manifest["geometry_pages"]+manifest["label_pages"]:
        file = output/entry["relative_path"]
        assert file.stat().st_size == entry["bytes"]
        assert sha(file) == entry["sha256"]
        total_bytes += entry["bytes"]
    assert total_bytes == receipt["page_bytes"] == manifest["page_bytes"]
    return {"verified":True,"native_records":receipt["source_record_count"],
            "native_curves":receipt["curve_count"],"source_locators":receipt["label_count"],
            "page_bytes":total_bytes,"index_sha256":receipt["index_sha256"]}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--binary",type=Path,required=True)
    ap.add_argument("--fixture-dir",type=Path,required=True)
    ap.add_argument("--out",type=Path,required=True)
    ap.add_argument("--artifact-dir",type=Path,help="NEW artifact directory; share its path across versions by renaming the previous output first")
    ap.add_argument("--tasks",nargs="+",choices=["dxf","append","dense","lint","ifc"],default=["dxf","append","ifc"])
    a=ap.parse_args()
    binary, fixtures, out = (p.resolve() for p in [a.binary,a.fixture_dir,a.out])
    out.mkdir()
    artifacts = a.artifact_dir.resolve() if a.artifact_dir else out
    if artifacts != out:
        artifacts.mkdir()
    results = []
    sources = []
    if "dxf" in a.tasks:
        dxf=load(fixtures/"dxf-manifest.json")
        drawing=verify_source(fixtures,dxf)
        sources.append(dxf)
        pages=artifacts/"drawing-pages"
        r,receipt=run(out,"dxf-source-pages",binary,["kernel","dxf-prepare-source-pages",drawing,
            "--limit",256,"--expect-source-sha256",dxf["sha256"],"--include-ordinary-attributed","--out",pages])
        r["verified"]=False
        if r["return_code"]==0:
            r.update(verify_pages(pages,dxf,receipt))
        results.append(r)
    if any(t in a.tasks for t in ["append","dense","lint","ifc"]):
        manifest=load(fixtures/"native-manifest.json")
        target=manifest["target"]
        verify_source(fixtures,target)
        sources.append(target)
        for model in manifest["fixtures"]:
            n=model["root_count"]
            flat,mapping,shared=(model[k] for k in ["flat","ifc_mapping","shared"])
            for item in (flat,mapping,shared):
                verify_source(fixtures,item)
                sources.append(item)
            for dense in [False,True]:
                task = "dense" if dense else "append"
                if task not in a.tasks:
                    continue
                if dense:
                    dense_manifest=load(fixtures/"dense-target-5000-manifest.json")
                    selected_target=dense_manifest["target"]
                    verify_source(fixtures,selected_target)
                    sources.append(selected_target)
                    target_instances=dense_manifest["instance_count"]
                    target_objects=dense_manifest["object_count"]
                    label=f"dense-append-{n}"
                else:
                    selected_target=target
                    target_instances=0
                    target_objects=1
                    label=f"append-{n}"
                result_path=artifacts/f"{label}.checkpoint.json"
                r,receipt=run(out,label,binary,["kernel","append-document",fixtures/selected_target["path"],
                    "--source",fixtures/shared["path"],"--expect-revision",1,
                    "--expect-target-sha256",selected_target["sha256"],"--expect-source-sha256",shared["sha256"],
                    "--checkpoint-out",result_path,"--checkpoint-schema","compact"])
                r["verified"]=False
                if r["return_code"]==0:
                    assert receipt["ok"] and receipt["revision"]==2 and receipt["undo_depth"]==2 and receipt["redo_depth"]==0
                    assert receipt["document"]["instances"]==model["instance_count"]+target_instances
                    assert receipt["document"]["objects"]==model["loose_count"]+model["definition_member_count"]+target_objects
                    assert receipt["target_sha256"]==selected_target["sha256"] and receipt["source_sha256"]==shared["sha256"]
                    assert sha(result_path)==receipt["checkpoint_sha256"]
                    r.update(verified=True,checkpoint_sha256=receipt["checkpoint_sha256"],checkpoint_bytes=result_path.stat().st_size)
                results.append(r)
            if "lint" in a.tasks:
                r,receipt=run(out,f"lint-{n}",binary,["lint",fixtures/flat["path"],
                    "--input-format","checkpoint","--require-closed"])
                r.update(verified=r["return_code"]==0 and receipt.get("ok") is True
                         and len(receipt.get("bodies",[]))==n,
                         native_bodies=len(receipt.get("bodies",[])),status=receipt.get("status"),
                         diagnostics=receipt.get("diagnostics",[]))
                results.append(r)
            if "ifc" in a.tasks:
                ifc=artifacts/f"model-{n}.ifc"
                r,receipt=run(out,f"ifc-export-{n}",binary,["ifc","export-model",fixtures/flat["path"],
                    "--mapping",fixtures/mapping["path"],"--out",ifc])
                r["verified"]=False
                if r["return_code"]==0:
                    assert receipt["complete_scene_export"] and len(receipt["occurrences"])==n
                    r.update(verified=True,native_products=len(receipt["occurrences"]),ifc_bytes=ifc.stat().st_size,ifc_sha256=sha(ifc))
                results.append(r)
                if r["verified"]:
                    lint,report=run(out,f"ifc-lint-{n}",binary,["lint-ifc",ifc,"--json"])
                    lint.update(verified=lint["return_code"]==0 and report.get("status")=="verified",status=report.get("status"),products=len(report.get("products",[])),issues=len(report.get("issues",[])))
                    if lint["verified"]:
                        assert lint["products"]==n and lint["issues"]==0
                    results.append(lint)
    for row in sources:
        verify_source(fixtures,row)
    proof={"binary":str(binary),"binary_sha256":sha(binary),"all_fixture_sources_unchanged":True,"results":results}
    (out/"measurement-summary.json").write_text(json.dumps(proof,indent=2)+"\n")
    print(json.dumps(proof,indent=2))


if __name__ == "__main__":
    main()
