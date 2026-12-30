#!/usr/bin/env python3
"""Aggregate actual, already captured Pack12 native/browser/oracle evidence.

No geometry, export or pass receipt is fabricated; inputs must be completed
actual probe directories. Stores only public relative artifact names, hashes,
measurement values and original refusal meanings; excludes workspace paths.
"""
import argparse, hashlib, json, math
from collections import Counter, defaultdict
from pathlib import Path
def load(p):return json.loads(p.read_text())
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def hashed(p):return {"sha256":sha(p),"bytes":p.stat().st_size}
def near(a,b):return math.isclose(a,b,rel_tol=1e-8,abs_tol=1e-8)
def topology(raw):
    s=load(raw);rows={};layers={}
    g=next(e["document"] for e in reversed(s["edits"][:s["cursor"]]) if e.get("document"))
    for l in g["layers"]:layers[l["id"]]=l["name"]
    for i in s["current"]:
        e=s["snapshots"][i]
        if e["kind"]=="body":
            b=json.loads(e["archive"]);t={k:len(b[k]) for k in ("vertices","edges","coedges","loops","faces","shells")}
            t["closedShells"]=sum(sh["kind"] in ("inner","outer") for sh in b["shells"])
            t["innerLoops"]=sum(len(f["inner_loops"]) for f in b["faces"])
            t["nativeArcEdges"]=sum(ed["curve"]["kind"]=="arc" for ed in b["edges"])
            rows[b["id"]]=t
        else:rows[e["id"]]={"kind":e["kind"]}
    return s,rows,layers,g
def group_blockers(items,ignore=()):
    grouped=defaultdict(list)
    for b in items:
        k=b["step"]
        if k in ignore:continue
        if "stderr" in b:
            try:
                j=json.loads(b["stderr"]);msg=j["error"];code=j.get("code")
            except (json.JSONDecodeError,KeyError,TypeError):raise ValueError("Raw stderr not eligible for public aggregation")
            grouped[(b["exit"],code,msg)].append(k)
        elif "actualOmissions" in b:
            grouped[(None,None,b["reason"])].append(k)
        else:grouped[(None,None,b["reason"])].append(k)
    return [{"steps":sorted(keys),**({"exit":status} if status is not None else {}),
             **({"code":code} if code else {}),"reason":reason}
            for (status,code,reason),keys in grouped.items()]
def main():
    p=argparse.ArgumentParser();p.add_argument("--cli-probe",type=Path,required=True);p.add_argument("--section-probe",type=Path,required=True)
    p.add_argument("--wasm-probe",type=Path,required=True);p.add_argument("--browser-probe",type=Path,required=True);p.add_argument("--dist-hashes",type=Path,required=True);p.add_argument("--out",type=Path,required=True)
    p.add_argument("--source-head",required=True);p.add_argument("--source-tree-kind",choices=("formal","test-only-merged-preflight"),default="formal");p.add_argument("--fixture-cli-head",required=True);p.add_argument("--source-build-tree");p.add_argument("--equivalent-build-head");a=p.parse_args()
    c,s,w,b=a.cli_probe,a.section_probe,a.wasm_probe,a.browser_probe
    cr,sr,wr,br=(load(x/"receipt.json") for x in (c,s,w,b));oracle=load(w/"independent-oracle.json")
    full=c/cr["source_checkpoint"];physical=c/cr["physical_scope_checkpoint"]
    assert sha(full)==cr["source_sha256"]==sr["sourceHashesUnchanged"]["full"]==wr["sourceSha256"]==br["sourceSha256"]
    assert sha(physical)==cr["physical_scope_sha256"]==sr["sourceHashesUnchanged"]["physical"]
    src,top,layers,graph=topology(full);cold,ctop,clayers,cgraph=topology(c/"pavilion-3dm-cold.json")
    assert top==ctop and layers==clayers and src["revision"]==20
    totals=Counter();rows={}
    q=load(c/"quantity-report.json");qmap={x["entityId"]:x for x in q["rows"]}
    cq=load(c/"3dm-cold-quantities.json");cqmap={x["entityId"]:x for x in cq["rows"]}
    assert q["complete"] and cq["complete"] and set(qmap)==set(top)==set(cqmap)
    for name,r in top.items():
        qc=qmap[name];other=cqmap[name]
        assert qc["objectId"]==other["objectId"] and qc["layer"]["name"]==other["layer"]["name"]
        if "kind" not in r:
            totals.update(r);v=qc["metrics"]["volume"]["value"]
            rows[name]={**r,"volumeM3":v,"layer":qc["layer"]["name"]}
            for key in ("volume","area"):
                assert near(qc["metrics"][key]["value"],other["metrics"][key]["value"])
        else:
            assert near(qc["metrics"]["length"]["value"],other["metrics"]["length"]["value"])
    brief=load(c/"brief-report/report.json")
    assert brief["sourceSha256"]==cr["source_sha256"] and all(r["status"]=="pass" for r in brief["report"]["rows"])
    lint=load(c/"ifc-physical-lint.stdout");iv=load(c/"ifc-direct-checkpoint-verify.stdout");icq=load(c/"ifc-direct-cold-quantities.stdout")
    assert lint["status"]=="verified" and lint["issues"]==[] and iv["checkpoint_matches_source_bundle"] and iv["body_count"]==13
    assert len(lint["products"])==icq["leafCount"]==13
    icmap={x["entityId"]:x for x in icq["rows"]};occ={x["name"]:x for x in iv["model"]["occurrences"]}
    for name,r in rows.items():
        i=occ[name];m=icmap[i["body_id"]]["metrics"];assert i["layer"]["name"]==r["layer"]
        assert near(m["volume"]["value"],r["volumeM3"]) and all(near(x,y) for x,y in zip(m["centroid"],qmap[name]["metrics"]["centroid"]))
    per_body_step={}
    for name in sorted(rows):
        f=c/f"step-{name}.step"
        if not f.exists():continue
        proof=load(c/f"step-{name}-ocp.json");cq1=load(c/f"step-{name}-cold-quantity.stdout")
        assert proof["validSolids"]==1 and cq1["complete"] and cq1["leafCount"]==1
        assert near(proof["solidVolumesM3"][0],rows[name]["volumeM3"]) and near(cq1["totals"]["volume"]["value"],rows[name]["volumeM3"])
        per_body_step[name]={**hashed(f),"nativeColdBodyCount":cq1["leafCount"],"ocpValidSolids":proof["validSolids"],
                            "faceCount":proof["faceCount"],"volumeM3":proof["solidVolumesM3"][0]}
    assert len(per_body_step)>0
    missing_step_ids=sorted(set(rows)-set(per_body_step))
    for id_ in missing_step_ids:assert any(x["step"]==f"step-{id_}" for x in cr["blockers"]),id_
    output_artifacts={}
    for name,h in cr["artifact_hashes"].items():assert sha(c/name)==h;output_artifacts[name]=hashed(c/name)
    drawings={}
    for v in ("top","front","right","selected-top"):
        d=oracle["native"][v];scope=wr["results"][v+"-drawing"]["summary"];out_files={}
        assert d["dxfAuditErrors"]==0 and d["dxfAuditFixes"]==0
        for fmt in ("svg","dxf","pdf"):
            leaf=f"{v}.{fmt}";f=w/leaf;rec=wr["results"][leaf]
            assert sha(f)==rec["sha256"] and f.stat().st_size==rec["bytes"]
            if v!="selected-top":
                assert sha(b/leaf)==sha(f)==oracle["native"]["browserByteEquality"][leaf]==br["results"][v]["files"][fmt]["sha256"]
            out_files[fmt]=hashed(f)
        drawings[v]={"nativeBodyCount":scope["bodies"],"nativeCurveCount":scope["curves"],"skipped":scope["skipped"],
                     "scaleDenominator":50,"paperDimensionsMm":d["paperMm"],"modelBoundsM":d["modelBoundsM"],
                     "strokes":d["sourceStrokes"],"svgStrokes":d["svgStrokes"],"dxfEntities":d["dxfEntities"],
                     "pdfPaths":d["pdfPaths"],"pdfLayers":d["pdfLayers"],"dxfUnitCode":d["dxfUnitCode"],"dxfAuditErrors":d["dxfAuditErrors"],
                     "dxfAuditFixes":d["dxfAuditFixes"],"files":out_files,"actualBrowserDownloads":v!="selected-top",
                     "nativeDrawingReceipt":hashed(w/f"{v}-drawing.json")}
    assert br["coldOpen"]["documentId"]!=br["secondColdOpen"]["documentId"] and br["coldOpen"]["revision"]==br["secondColdOpen"]["revision"]==20
    assert br["coldOpen"]["readRows"]==br["secondColdOpen"]["readRows"]==19
    assert br["nativeColdCodecHistoryEqual"] and wr["coldCodecSemanticHistoryEqual"] and wr["sourceUnchanged"] and br["readOnlySourceUnchanged"]
    assert br["coldSaveSha256"]==wr["actualColdCheckpointSha256"] and not br["browserErrors"]
    actual_strict=next((r["error"] for r in wr["blockers"] if r["step"]=="strict-full"),None)
    step={}
    if actual_strict is not None:
        actual_browser_strict=next(x for x in br["blockers"] if x["step"]=="step")["actualNativeRequests"]
        assert any(x["reply"]["error"]==actual_strict for x in actual_browser_strict if x.get("reply",{}).get("error"))
    else:
        f=w/"strict-full.step";r=br["results"]["step"];assert sha(f)==sha(b/"pavilion.step")==r["file"]["sha256"]
        q1=r["independent"];expected=sorted(x["volumeM3"] for x in rows.values());actual=sorted(q1["solidVolumesM3"])
        assert len(actual)==len(expected) and all(near(x,y) for x,y in zip(actual,expected))
        step["strictFull"]={"request":r["file"]["request"]["export"],"validSolids":q1["validSolids"],
                            "solidVolumesM3":q1["solidVolumesM3"],"omitted":r["file"]["omitted"],"file":hashed(f)}
    for ui,wasm,name in (("stepGeometry","geometry-full.step","pavilion-geometry.step"),("selectedStep","selected-slab.step","selected-slab.step")):
        r=br["results"][ui];f=w/wasm;assert sha(f)==sha(b/name)==r["file"]["sha256"]
        proj=r["file"]["assemblyProjection"];q1=r["independent"]
        step[ui]={"request":r["file"]["request"]["export"],"actualProjectedLooseObjects":proj["exportedLooseObjects"],
                  "omitted":r["file"]["omitted"],"validSolids":q1["validSolids"],"solidVolumesM3":q1["solidVolumesM3"],
                  "totalMaterialVolumeM3":sum(q1["solidVolumesM3"]),"boundingBoxM":q1["boundingBoxM"],"file":hashed(f)}
    dist={}
    for line in a.dist_hashes.read_text().splitlines():
        h,f=line.split(maxsplit=1)
        leaf=Path(f).name
        dist[leaf]=h
    assert wr["wasmSha256"] in dist.values() and len(dist)==3
    assert len(oracle["native"]["browserByteEquality"])==9
    cblocked=group_blockers(cr["blockers"],ignore=("interactive-pdf","3dm-archive"))
    sblocked=group_blockers([{**b,"exit":next(x["exit"] for x in sr["processes"] if x["name"]==b["step"])} for b in sr["blockers"]])
    result={"schema":"tomo.pack12.architecture-measurements/1","scope":{"syntheticGenericBuilding":True,
         "commissionedRealProject":False,"productionChromiumUi":True,"nativeCli":True,"actualNativeWasm":True,
         "installedWindows":False,"hardwareGpu":False,"humanFromBlankWorkflow":False,"roadmap5Complete":False,"roadmap14Complete":False},
        "source":{"fixtureCliHead":a.fixture_cli_head,"fixtureCliSha256":cr["cli_sha256"],"sectionProbeCliSha256":sr["sourceHashesUnchanged"]["cli"],
                  "formalProductionBase":a.source_head,"sourceTreeKind":a.source_tree_kind,**({"sourceBaseTree":a.source_build_tree} if a.source_build_tree else {}),**({"equivalentBuildBaseHead":a.equivalent_build_head} if a.equivalent_build_head else {}),"formalDistSha256":dist,"nativeWasmSha256":wr["wasmSha256"],
                  "checkpoint":hashed(full),"physicalOnlyCheckpoint":hashed(physical),"nativeRevision":src["revision"],"retainedHistoryEdits":len(src["edits"]),
                  "nativeCodec":src["schema"],"compactColdCheckpointSha256":wr["actualColdCheckpointSha256"],
                  "compactColdHistorySemanticallyEqual":wr["coldCodecSemanticHistoryEqual"],"sourceUnchanged":True},
        "nativeInventory":{"bodies":len(rows),"curves":len(top)-len(rows),"layers":sorted(layers.values()),"bodyTopologyTotals":dict(totals),
                           "bodyRows":rows,"quantityComplete":q["complete"],"totalMaterialVolumeM3":q["totals"]["volume"]["value"],
                           "totalGridLineLengthM":q["totals"]["length"]["value"],"programBriefRows":brief["report"]["rows"],
                           "briefFile":hashed(c/"brief.json"),"verifiedNativeQuantityReport":hashed(c/"quantity-report.json")},
        "baselineCli":{"completedProcesses":len(cr["processes"]),"success":sum(x["exit"]==0 for x in cr["processes"]),
                       "refused":sum(x["exit"]!=0 for x in cr["processes"]),"processWallSeconds":sum(x["wall_seconds"] for x in cr["processes"]),
                       "actualSuccessfulArtifacts":output_artifacts,"refusals":cblocked},
        "native3dm":{"objects":len(ctop),"layers":len(clayers),"coldCheckpoint":hashed(c/"pavilion-3dm-cold.json"),
                     "entityIdsAndTopologyCountsEqual":True,"objectIdsLayersAndMeasuredValuesEqual":True,
                     "archiveLossless":load(c/"3dm-full-cold.stdout")["lossless_archive"],"sourceOmissions":load(c/"3dm-full-cold.stdout")["document"]["source_omissions"]},
        "nativeIfc":{"lintStatus":lint["status"],"lintIssues":len(lint["issues"]),"logicalPhysicalProducts":len(lint["products"]),
                     "classCounts":lint["class_counts"],"bodyCount":iv["body_count"],"checkpointMatchesSourceBundle":iv["checkpoint_matches_source_bundle"],
                     "allVolumeAndCentroidValuesEqual":True,"layerNamesRetainedInOriginalSemanticBundle":True,
                     "geometryOnlyExtractedCheckpoint":iv["geometry_only_checkpoint"],"editableIfcSemantics":iv["editable_ifc_semantics"],
                     "directImportBundle":hashed(c/"pavilion-direct-ifc.json"),"coldCheckpoint":hashed(c/"pavilion-direct-ifc-cold.json"),
                     "factorizedStyledLayerCarrierRefused":any(x["step"]=="ifc-physical-cold" for x in cr["blockers"]),"openingRelationshipsClaimed":False},
        "perBodyStep":{"verifiedBodyCount":len(per_body_step),"results":per_body_step,"omitted":missing_step_ids},
        "nativeSections":{"sourceUnchanged":sr["sourceHashesUnchanged"],"checks":sr["checks"],"actualRefusals":sblocked},
        "formalWasmAndBrowser":{"nativeCalls":len(wr["processes"]),"nativeSuccessfulCalls":sum(x["ok"] for x in wr["processes"]),
                                 "nativeRefusedCalls":sum(not x["ok"] for x in wr["processes"]),
                                 "nativeProcessElapsedMs":sum(x["elapsedMs"] for x in wr["processes"]),"renderer":br["renderer"],
                                 "browserErrors":br["browserErrors"],"independentFreshBrowserColdOpenCount":2,
                                 "coldOpenRootCount":br["coldOpen"]["readRows"],"coldOpenRevision":br["coldOpen"]["revision"],
                                 "distinctDocumentIncarnations":True,"browserCheckpointBeforeAfterAndSecondColdSaveSha256":br["coldSaveSha256"],
                                 "actualBrowserDownloadsEqualIndependentWasmBytes":oracle["native"]["browserByteEquality"],
                                 "drawings":drawings,"strictStepNativeAndBrowserRefusal":actual_strict,"stepGeometryAndSelected":step,
                                 "nativeProbeExit":2 if wr["blockers"] else 0,"browserProbeExit":1 if br["blockers"] else 0,"independentOracleExit":2 if (wr["blockers"] or oracle["missing"]) else 0,
                                 "screenshots":{f.name:hashed(f) for f in sorted(b.glob("*.png"))},
                                 "reopenDownloads":{f.name:hashed(f) for f in sorted(b.glob("*.tomo3d.json"))}},
        "rawReceiptSha256":{"baselineNativeCli":sha(c/"receipt.json"),"sectionProbe":sha(s/"receipt.json"),
                            "formalNativeWasm":sha(w/"receipt.json"),"formalIndependentOracle":sha(w/"independent-oracle.json"),
                            "formalBrowser":sha(b/"receipt.json")}}
    text=json.dumps(result,indent=2,sort_keys=True,ensure_ascii=False)+"\n"
    assert not any(x in text for x in ("/workspace/","/tmp/","/home/agent/","file:///")), "private workspace path in output"
    a.out.write_text(text)
if __name__=="__main__":main()
