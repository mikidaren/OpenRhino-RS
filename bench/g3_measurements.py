#!/usr/bin/env python3
"""Summarize reproducible public TOMO measurements from actual local receipts.

No download, competitor assumption, generated timing or production mutation.
A debug one-repeat result is a functional regression, not release performance.
Pass only explicitly identified local binaries/fixtures and existing reports.
"""
import argparse,gzip,hashlib,io,json,math
from collections import Counter
from pathlib import Path

def need(ok,msg):
    if not ok: raise ValueError(msg)
def sha(p):
    h=hashlib.sha256()
    with Path(p).open("rb") as f:
        for chunk in iter(lambda:f.read(1024*1024),b""):h.update(chunk)
    return h.hexdigest()
def load(p):return json.loads(Path(p).read_text())
def file_size(p,kind):
    p=Path(p);n=p.stat().st_size
    with p.open("rb") as f: magic=f.read(8)
    if kind.endswith("wasm"):
        need(magic==b"\0asm\x01\x00\x00\x00",f"{p.name}: not a WASM v1 module")
    else:
        need(magic.startswith((b"\x7fELF",b"MZ",b"\xcf\xfa\xed\xfe",b"\xfe\xed\xfa\xcf")),
             f"{p.name}: not a recognized native executable")
    # Deterministic gzip is a packaging reference, not measured web transfer.
    buf=io.BytesIO()
    with gzip.GzipFile(filename="",fileobj=buf,mode="wb",compresslevel=9,mtime=0) as out:
        with p.open("rb") as inp:
            for chunk in iter(lambda:inp.read(1024*1024),b""):out.write(chunk)
    return {"role":kind,"name":p.name,"raw_bytes":n,"gzip9_bytes":len(buf.getvalue()),"sha256":sha(p)}

def checked_source(root,manifest):
    seen=set();root=Path(root).resolve(strict=True)
    for line in Path(manifest).read_text().splitlines():
        expected,rel=line.split("  ",1)
        file=(root/rel).resolve(strict=True)
        need(file.is_relative_to(root) and file.is_file() and file not in seen,
             f"unsafe/duplicate source digest path {rel}")
        need(sha(file)==expected,f"frozen source changed: {rel}")
        seen.add(file)
    need(bool(seen),"source manifest empty")
    return {"verified_file_count":len(seen),"source_manifest_sha256":sha(manifest),
       "root_cargo_lock_sha256":sha(root/"Cargo.lock") if (root/"Cargo.lock").is_file() else None,
       "root_cargo_toml_sha256":sha(root/"Cargo.toml") if (root/"Cargo.toml").is_file() else None}

def retained_case_artifacts(root,cases):
    """Check every observed output occurrence, not merely aggregate hash lists."""
    if root is None:return {"status":"unmeasured","verified_occurrences":0}
    root=Path(root).resolve(strict=True); count=0
    for c in cases:
        if c["status"]!="passed":continue
        for run in c["runs"]:
            for step in run["steps"]:
                for record in step["inputs"]:
                    name=record["name"]
                    if not name.startswith("{out}/"):continue
                    base=root/c["id"]/f"repeat-{run['index']}"
                    p=(base/name.removeprefix("{out}/")).resolve(strict=True)
                    need(p.is_relative_to(base) and p.is_file(),"retained output path escaped")
                    need(p.stat().st_size==record["bytes"] and sha(p)==record["sha256"],
                         f"retained output mismatch: {c['id']}:{name}")
                    count+=1
    need(count>0,"no actual retained outputs")
    return {"status":"verified","verified_occurrences":count}

def checked_process_samples(c,repeats):
    need([r["index"] for r in c["runs"]]==list(range(1,repeats+1)),"invalid repeat sequence")
    per_step={}
    for run in c["runs"]:
        for i,st in enumerate(run["steps"],1):
            if st["entry"]!="cli":continue
            need(type(st["wall_ns"]) is int and st["wall_ns"]>0,"invalid measured process duration")
            need(st["peak_rss_bytes"] is None or (type(st["peak_rss_bytes"]) is int and st["peak_rss_bytes"]>0),"invalid measured RSS")
            per_step.setdefault(i,[]).append(st)
    need(len(per_step)==len(c["process_summary"])>0,"missing process summary")
    for s in c["process_summary"]:
        samples=per_step.pop(s["step"])
        need(len(samples)==s["samples"]==repeats,"sample count mismatch")
        ns=sorted(x["wall_ns"] for x in samples)
        rss=max((x["peak_rss_bytes"] for x in samples if x["peak_rss_bytes"] is not None),default=None)
        need(s["p50_ns"]==ns[math.ceil(.5*repeats)-1] and s["p95_ns"]==ns[math.ceil(.95*repeats)-1] and s["peak_rss_bytes"]==rss,
             "process summary differs from recorded samples")

def report_proof(report,exe,manifest,profile,log,source_root=None,source_digests=None,fixtures=None,retained=None):
    d=load(report)
    need(d["schema"]=="tomo.bench.results/1","bad scorecard schema")
    need(d["binary_sha256"]==sha(exe) and d["manifest_sha256"]==sha(manifest),"scorecard binary/manifest mismatch")
    if profile=="release":
        text=Path(log).read_text()
        need("release" in text and "optimized" in text,"no optimized release build receipt")
    need(type(d["repeats"]) is int and 1<=d["repeats"]<=100,"invalid repeats")
    cases=d["cases"];ids=[x["id"] for x in cases]
    need(len(ids)==len(set(ids))==12 and ids==[x["id"] for x in load(manifest)["cases"]],"F1 regression must contain the actual manifest’s 12 cases")
    need(dict(Counter(c["status"] for c in cases))==d["counts"],"summary count mismatch")
    input_receipts={row["name"]:row["versions"] for row in d["inputs"]}
    by_id={c["id"]:c for c in cases}
    for cid,name in [("continuous-twisted-tower","twist.commands.json"),("native-skp-exact-roundtrip","native-skp.commands.json")]:
        if by_id[cid]["status"]=="passed":
            path=Path(manifest).parent/"fixtures"/name
            need(input_receipts.get("{fixture}/"+name)==[{"bytes":path.stat().st_size,"sha256":sha(path)}],
                 f"passed case not bound to tracked fixture: {cid}")
    raw_3dm=None
    if fixtures and by_id["native-3dm-document"]["status"]=="passed":
        fixture=Path(fixtures)/"native3dm.commands.json"; source=Path(fixtures)/"native3dm-source.3dm"
        if fixture.is_file() and source.is_file():
            command=load(fixture)["commands"][0]
            need(command["type"]=="import_3dm_document","wrong 3DM command type")
            data=bytes(command["bytes"])
            need(data==source.read_bytes(),"actual embedded native 3DM differs from supplied source")
            need(input_receipts.get("{fixture}/native3dm.commands.json")==[{"bytes":fixture.stat().st_size,"sha256":sha(fixture)}],
                 "3DM fixture command digest differs from actual report")
            raw_3dm={"raw_bytes":len(data),"sha256":sha(source),"operation":"native source import + cold checkpoint; no native export"}
    measures=[];independent_step=[];mcp=[]
    for c in cases:
        if c["status"]!="passed":continue
        need(len(c["runs"])==d["repeats"] and c["verified_assertions"]>0,"incomplete passed case")
        checked_process_samples(c,d["repeats"])
        for s in c["process_summary"]:
            need(s["samples"]==d["repeats"],"sample count mismatch")
            measures.append({"case":c["id"],**s})
        for run in c["runs"]:
            for st in run["steps"]:
                if "mcp" in st:
                    budget=st["mcp"]
                    if d["tokenizer"] is None:
                        for group in ("request_wire","response_wire","tool_schema_compact_utf8"):
                            if budget.get(group):need(budget[group]["tokens"] is None,"token claims without tokenizer")
                    mcp.append({"case":c["id"],"repeat":run["index"],"receipt":budget})
                if st.get("command")==["freecad-step"]:
                    obs=st["observed"]
                    need(obs["reader"]=="FreeCAD" and obs["closed"] is True and obs["valid"] is True and obs["solid_count"]==1,
                         "invalid independent STEP witness")
                    independent_step.append({"case":c["id"],"repeat":run["index"],"reader_version":obs["reader_version"],"volume_m3":obs["volume_m3"]})
    actual_artifacts=retained_case_artifacts(retained,cases)
    if by_id["continuous-twisted-tower"]["status"]=="passed":
        need(len(independent_step)==2*d["repeats"],"missing actual independent STEP observations")
    format_files=[]
    for k,versions in input_receipts.items():
        if "/{out}/" not in k or not k.endswith((".step",".stp",".svg",".dxf",".skp",".3dm")):continue
        format_files.append({"logical_name":k,"byte_min":min(x["bytes"] for x in versions),
                        "byte_max":max(x["bytes"] for x in versions),"hash_variants":len(versions),"versions":versions})
    def covered(cid):
        return by_id[cid]["status"]=="passed"
    coverage={
      "STEP_AP214_AP242":{"model_status":"verified" if covered("continuous-twisted-tower") and covered("dual-step-analytic-cylinder") else "incomplete",
        "scope":"native writer/readback; independent FreeCAD on both twist schema files"},
      "SKP":{"model_status":"verified" if covered("native-skp-exact-roundtrip") else "incomplete","scope":"native exact planar VFF write, cold import; no general SKP claim"},
      "3DM":{"model_status":"verified_import_only" if raw_3dm else "unmeasured","scope":"native source and checkpoint, no source-format re-export"},
      "SVG_DXF":{"model_status":"verified_export_only" if covered("svg-visible-hidden-opening") and covered("dxf-visible-hidden-opening") else "incomplete","scope":"independently parsed drawing; no solid roundtrip"},
      "DWG":{"model_status":"unmeasured","scope":"no raw whole-file corpus; clear logical records separate"}
    }
    for name,row in coverage.items():
        row["artifact_retention"]=actual_artifacts["status"] if name!="DWG" else "unmeasured"
    need(bool(source_root)==bool(source_digests),"source proof needs both root and digest manifest")
    source=checked_source(source_root,source_digests) if source_root else None
    return {"schema":"tomo.g3.public.measurements/1","profile":profile,
      "descriptive_release_metrics_eligible":profile=="release" and d["repeats"]>=30 and d["counts"].get("passed")==12 and actual_artifacts["status"]=="verified" and source is not None,
      "measurement_basis":"fresh CLI processes, OS cache not cleared; not cleared-cache or machine reboot latency",
      "repeats":d["repeats"],"platform":d["platform"],"native":file_size(exe,"native_cli"),
      "source":source,"build_log_sha256":sha(log),"report_sha256":sha(report),"manifest_sha256":sha(manifest),
      "counts":d["counts"],"verified_assertions":sum(c["verified_assertions"] for c in cases),
      "lints":d["lint_rates"],"measurements":measures,"observed_peak_rss_bytes":max((s["peak_rss_bytes"] for s in measures if s["peak_rss_bytes"] is not None),default=None),
      "format_files":format_files,"format_coverage":coverage,"actual_retained_artifacts":actual_artifacts,"native_3dm_import":raw_3dm,"freecad_step_observations":independent_step,
      "tokenizer":d["tokenizer"],"mcp_wire_budgets":mcp,"scope":{
        "cad_exchange":"specific synthetic supported fixtures only",
        "raw_dwg":"unverified/unsupported; F3 clear logical scope is not whole DWG",
        "native_3dm_export":"unmeasured in F1 corpus",
        "general_skp":"not established by single planar VFF roundtrip",
        "sculta":"no validated comparable measurements supplied; no superiority conclusion"}}

def parity(native,wasm):
    n=Path(native).read_bytes();w=Path(wasm).read_bytes()
    need(bool(n) and n==w,"native/WASM actual proof receipts empty or unequal")
    return {"native_bytes":len(n),"wasm_bytes":len(w),"sha256":hashlib.sha256(n).hexdigest(),"byte_identical":True,
            "scope":"proof carrier outputs only, not runtime binary size/token throughput/full CAD engine coverage"}

def f2_independent(artifacts,accepts):
    ar=Path(artifacts);ac=Path(accepts);solid=[];vectors=[]
    for name in ("common-prism-i","common-prism-d","common-prism-u","common-prism-i-reverse","common-prism-u-reverse"):
        d=load(ac/(name+".accept.json"));p=ar/name
        need(d["accepted"] is True and d["case"]==name,"F2 actual acceptance absent")
        need(d["lineage"]["checkpoint_sha256"]==sha(p/"result.checkpoint.json") and d["native"]["takeoff_sha256"]==sha(p/"takeoff.json"),
             "F2 archived receipt hash mismatch")
        row={"case":name,"native_volume":d["native"]["rows"],"native_topology":d["lineage"]["native_topology"],"step":{}}
        for schema,file in (("ap214","result-214.step"),("ap242","result-242.step")):
            shape=d[schema]["solids"]
            need(len(shape)==1 and shape[0]["sha256"]==sha(p/file),"F2 STEP artifact differs from independent receipt")
            row["step"][schema]={"raw_bytes":(p/file).stat().st_size,**shape[0]}
        solid.append(row)
    for name in ("roof","roof-diagonal","roof-four","sphere"):
        d=load(ac/(name+".accept.json"));p=ar/(name+"-hlr")
        need(d["accepted"] is True and d["case"]==name,"F2 actual vector acceptance absent")
        for kind,file in (("packet","packet.json"),("checkpoint","source.checkpoint.json"),("svg","actual.svg"),("dxf","actual.dxf")):
            need(d[kind+"_sha256"]==sha(p/file),"F2 vector artifact digest mismatch")
        vectors.append({"case":name,"trace_intervals":d["trace_intervals"],"strokes":d["native_total_line_strokes"],
                       "max_endpoint_error_m":d["trace_endpoint_max_error_m"],
                       "svg_bytes":(p/"actual.svg").stat().st_size,"dxf_bytes":(p/"actual.dxf").stat().st_size})
    return {"solid":solid,"vectors":vectors,"scope":"five bounded common-base prism cases and four mixed-curve HLR witnesses; not arbitrary cylinder crossing"}

def g1_actual(artifacts,receipt,exe):
    """Consume lane-6 actual native product witness, never oracle-only geometry."""
    root=Path(artifacts).resolve(strict=True);d=load(receipt)
    need(d.get("provenance")=="NATIVE_TOMO3D_CLI_ARTIFACTS" and d.get("product_passed") is True,
         "G1 external-only/failed witness is not product acceptance")
    need(d["cli_sha256"]==sha(exe),"G1 witness executable mismatch")
    rows=[]; expected={(f,o) for f in ("cylinder","cone") for o in ("intersection","difference","union")}
    need(len(d["cases"])==6 and {(r["family"],r["op"]) for r in d["cases"]}==expected,
         "G1 product case coverage incomplete")
    for r in d["cases"]:
        p=root/(r["family"]+"-"+r["op"])
        need(r["source_sha256"]==sha(p/"source.checkpoint.json") and r["result_sha256"]==sha(p/"result.checkpoint.json"),
             "G1 checkpoint digest mismatch")
        takeoff=load(p/"takeoff.json")
        need(takeoff["schema"]=="tomo.takeoff/1" and len(takeoff["rows"])==1,"G1 invalid takeoff receipt")
        body=takeoff["rows"][0]
        need(body["is_solid"] is True and body["volume_m3"]==r["native_volume_m3"] and r["cold_undo_redo_step_bytes"] is True,
             "G1 cold or native volume witness mismatch")
        files=[]
        need(len(r["files"])==2,"G1 missing dual-schema STEP witness")
        for schema,witness in zip(("214","242"),r["files"]):
            file=p/("result-"+schema+".step")
            need(witness["sha256"]==sha(file) and witness["material_probes"]>0 and witness["source_degree"]==[4,4],
                 "G1 STEP output or independent probes mismatch")
            files.append({"schema":"AP"+schema,"raw_bytes":file.stat().st_size,
                           "sha256":witness["sha256"],"volume_m3":witness["volume_m3"],
                           "volume_error_m3":witness["volume_error_m3"],"material_probes":witness["material_probes"]})
        rows.append({"family":r["family"],"operation":r["op"],"native_volume_m3":body["volume_m3"],
                     "takeoff_sha256":sha(p/"takeoff.json"),"step":files})
    negatives=d["negative_cases"]
    need({r["family"] for r in negatives}=={"cylinder","cone"} and all(r["atomic"] is True for r in negatives),
         "G1 atomic negative coverage incomplete")
    return {"scope":"six bounded level-intersection U/D/I solids; no arbitrary cylinder/cone/roof claims",
            "receipt_sha256":sha(receipt),"rows":rows,"atomic_negative_cases":len(negatives)}

def markdown(d):
    counts=d["counts"];perf=d["descriptive_release_metrics_eligible"];lines=[
       "# G3 public architectural measurement record",
       f"Build profile: {d['profile']}; {d['repeats']} fresh processes per case; {counts.get('passed',0)}/12 pass, {counts.get('failed',0)} fail, {counts.get('blocked',0)} blocked. {d['verified_assertions']} actual assertions.",
       "Performance panel is eligible for descriptive release metrics." if perf else "Functional regression only; do not quote times as release performance.",
       "", "| Artifact | Raw bytes | deterministic gzip-9 bytes | SHA-256 |","|---|---:|---:|---|"]
    for m in [d["native"],*d.get("wasm_modules",[])]:
        lines.append(f"| {m['role']} ({m['name']}) | {m['raw_bytes']} | {m['gzip9_bytes']} | {m['sha256']} |")
    lines.append(f"\nRetained corpus artifacts: {d['actual_retained_artifacts']['status']}. Historical digest-only reports do not establish retained file availability.")
    if d["product_wasm_status"]=="unmeasured":lines.append("\nActual packaged product WASM size unmeasured; proof module is not a substitute.")
    if d.get("parity"):lines.append(f"\nNative/WASM actual proof outputs identical: {d['parity']['native_bytes']} bytes, SHA {d['parity']['sha256']}; this is not a product binary size.")
    lines.extend(["","| Coverage | Observation |","|---|---|"])
    for k in ("watertight","kernel_topology_and_geometry_validation","lint_status_including_topology"):
        m=d["lints"][k];lines.append(f"| {k} | {m['passed']}/{m['assessed']}; unknown {m['unknown']} |")
    lines.append(f"| Independent FreeCAD STEP observations | {len(d['freecad_step_observations'])} (twist AP214/AP242, all repeats) |")
    if d.get("mcp_wire_budgets"):
        # Protocol bytes and tool call counts remain separate from model tokens.
        budget=d["mcp_wire_budgets"][0]["receipt"]
        lines.append(f"| MCP first measured session | {budget['tool_call_count']} tool call; {budget['tool_schema_compact_utf8']['bytes_utf8']} schema bytes, {budget['request_wire']['bytes_utf8']}/{budget['response_wire']['bytes_utf8']} request/response bytes; tokens {'unmeasured' if d['tokenizer'] is None else 'see supplied tokenizer receipt'} |")
    if "g1_actual" in d:lines.append(f"| G1 separately verified bounded solids / STEP files | {len(d['g1_actual']['rows'])} native solids, {sum(len(r['step']) for r in d['g1_actual']['rows'])} STEP files |")
    if "f2_actual" in d:
        f2=d["f2_actual"];lines.append(f"| F2 verified STEP carriers / HLR files | {len(f2['solid'])*2} actual STEP closed solids; {len(f2['vectors'])*2} SVG/DXF files |")
    for name,row in d["format_coverage"].items():lines.append(f"| {name} | {row['model_status']}: {row['scope']} |")
    lines.extend(["","| File output/roundtrip input | Observed bytes min–max | Distinct byte hashes |","|---|---:|---:|"])
    for f in d["format_files"]:lines.append(f"| {f['logical_name']} | {f['byte_min']}–{f['byte_max']} | {f['hash_variants']} |")
    if d.get("native_3dm_import"):
        x=d["native_3dm_import"];lines.append(f"| native source 3DM (import only) | {x['raw_bytes']} | 1 |")
    lines.extend(["","Timing reference (only if eligible; otherwise preserved as diagnostic JSON):"])
    if perf:
        lines.extend(["| Case | Step and command | samples | p50/p95 ms | peak RSS MiB |","|---|---|---:|---:|---:|"])
        for x in d["measurements"]:
            rss=(f"{x['peak_rss_bytes']/2**20:.2f}" if x["peak_rss_bytes"] is not None else "unmeasured")
            lines.append(f"| {x['case']} | {x['step']} {x['command']} | {x['samples']} | {x['p50_ns']/1e6:.3f}/{x['p95_ns']/1e6:.3f} | {rss} |")
    lines.extend(["","Scope: "+d["measurement_basis"]+".",
                  "RSS is the measured child process high-water mark; FreeCAD is an independent correctness observation, not native CLI latency.",
                  "The 3DM case verifies native import and session durability, not native re-export. SKP is an exact admitted planar geometry scope. F3 supplied clear logical DWG records do not prove whole-file decoding.",
                  "No comparable Sculta measurements supplied. No winner/ranking, no token count inferred from protocol bytes, no full CAD coverage claim."])
    return "\n".join(lines)+"\n"

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("report","native-binary","manifest","build-log","out"):p.add_argument("--"+name,type=Path,required=True)
    p.add_argument("--profile",choices=["debug","release"],required=True)
    for name in ("source-root","source-digests","fixtures","retained-artifacts","product-wasm","product-wasm-receipt","product-wasm-build-log","proof-wasm","native-parity","wasm-parity","f2-artifacts","f2-accepts","g1-artifacts","g1-receipt"):
        p.add_argument("--"+name,type=Path)
    o=p.parse_args()
    d=report_proof(o.report,o.native_binary,o.manifest,o.profile,o.build_log,o.source_root,o.source_digests,o.fixtures,o.retained_artifacts)
    d["wasm_modules"]=[file_size(path,kind) for kind,path in (("product_wasm",o.product_wasm),("proof_wasm",o.proof_wasm)) if path]
    d["product_wasm_status"]="measured" if o.product_wasm else "unmeasured"
    need(bool(o.product_wasm)==bool(o.product_wasm_receipt)==bool(o.product_wasm_build_log),
         "actual product WASM needs explicit source/artifact build receipt and build log")
    if o.product_wasm:
        need(o.proof_wasm is None or sha(o.product_wasm)!=sha(o.proof_wasm),"proof and product module cannot be the same artifact")
        receipt=load(o.product_wasm_receipt)
        need(receipt.get("artifact_role")=="packaged_product_browser_wasm" and receipt.get("artifact_sha256")==sha(o.product_wasm) and
             isinstance(receipt.get("source_head"),str) and bool(receipt["source_head"]) and
             receipt.get("build_log_sha256")==sha(o.product_wasm_build_log),
             "product WASM receipt hash/source mismatch")
        d["product_wasm_build_receipt"]={"source_head":receipt["source_head"],"receipt_sha256":sha(o.product_wasm_receipt),
                                        "build_log_sha256":sha(o.product_wasm_build_log)}

    need(bool(o.native_parity)==bool(o.wasm_parity),"parity requires both actual receipt files")
    if o.native_parity:d["parity"]=parity(o.native_parity,o.wasm_parity)
    need(bool(o.f2_artifacts)==bool(o.f2_accepts),"F2 requires actual artifact and independent acceptance roots")
    if o.f2_artifacts:d["f2_actual"]=f2_independent(o.f2_artifacts,o.f2_accepts)
    need(bool(o.g1_artifacts)==bool(o.g1_receipt),"G1 needs both actual artifact root and independently accepted receipt")
    if o.g1_artifacts:d["g1_actual"]=g1_actual(o.g1_artifacts,o.g1_receipt,o.native_binary)
    o.out.mkdir(parents=True,exist_ok=True);need(not any(o.out.iterdir()),"refusing prior output overwrite")
    (o.out/"g3_measurements.json").write_text(json.dumps(d,ensure_ascii=False,indent=2,allow_nan=False)+"\n")
    (o.out/"g3_measurements.md").write_text(markdown(d))
    print(json.dumps({"counts":d["counts"],"profile":d["profile"],"repeats":d["repeats"],"descriptive_release_metrics_eligible":d["descriptive_release_metrics_eligible"],
          "native_bytes":d["native"]["raw_bytes"],"wasm":d["wasm_modules"],"parity":d.get("parity")},ensure_ascii=False))

if __name__=="__main__":main()
