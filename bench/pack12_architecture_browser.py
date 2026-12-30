#!/usr/bin/env python3
"""Actual production workbench native drawing/STEP gate for the CLI specimen.

Run from the target repo with its real built dist served locally. This is an
interactive Chromium *cold open/drawing/export/reopen* witness, not a human
from-blank desktop authoring certification or Windows hardware proof.
"""
import argparse
import hashlib
import json
import math
import base64
import os
import pathlib
import sys
import traceback

from playwright.sync_api import sync_playwright

def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def run(args):
    bench=pathlib.Path(args.repo).resolve()/"bench"
    sys.path.insert(0,str(bench))
    from b4_browser import Workbench
    from pack5_beta_browser import BetaContext
    from pack5_stage5 import cold_open
    from pack5_stage6 import receipt, vector_info, step_info

    src=pathlib.Path(args.source).resolve()
    evidence=json.loads((src/"receipt.json").read_text())
    source=src/evidence["source_checkpoint"]
    assert sha(source)==evidence["source_sha256"]
    # The real production native engine compacts a cold CLI /4 checkpoint
    # to /7; validate against the independently reconstructed semantic
    # history receipt from the *same* verified WASM rather than comparing
    # bytes of two different on-disk codec versions.
    native_receipt=json.loads(pathlib.Path(args.native_wasm_receipt).read_text())
    assert native_receipt["sourceSha256"]==sha(source)
    assert native_receipt["sourceUnchanged"] and native_receipt["coldCodecSemanticHistoryEqual"]
    out=pathlib.Path(args.out).resolve()
    out.mkdir(parents=True,exist_ok=False)
    seed=out/"pavilion-seed.tomo3d.json"
    # Current strict /2 portable project envelope requires canonical
    # scene-free metadata. Geometry remains opaque, byte-exact CLI archive.
    meta={"schemaVersion":2,"app":"TOMO3D","savedAt":"2000-01-01T00:00:00.000Z","name":"Generic pavilion",
          "meshes":[],"curves":[],"layers":[{"name":n,"color":[100,140,180]} for n in
                    ("S-Structure","A-Envelope","A-Roof-Access","A-Eaves","A-Grid")],
          "activeLayer":"S-Structure","blueprint":{"version":"1.0","name":"Generic pavilion","description":"",
              "nodes":[{"id":"event_begin_build","kind":"event.on_build","position":[120,160],"params":{},"label":"Event BeginBuild"}],"wires":[]}}
    seed.write_text(json.dumps({"app":"TOMO3D","schemaVersion":"tomo3d.project.kernel-session/2",
                                "kernelRevision":evidence["source_revision"],"kernelCheckpoint":source.read_text(),"projectMetadata":meta}))
    report={"schema":"tomo.pack12.browser-workflow/1","sourceSha256":sha(source),
            "syntheticFixture":True,"windowsInstalled":False,"humanFromBlank":False,
            "results":{},"blockers":[],"roadmap5Pass":False}
    def native_file(ctx, command, filename, fmt, view=None):
        mark=ctx.mark()
        downloads=[]
        def capture(item):downloads.append(item)
        ctx.page.on("download",capture)
        try:
            ctx.issue(command)
            # Observe the actual worker receipt. A native rejection finishes
            # immediately rather than waiting 120 seconds for a nonexistent file.
            row=receipt(ctx,mark,fmt,view)
            data=row["reply"]["result"]
            for _ in range(300):
                if downloads:break
                ctx.page.wait_for_timeout(100)
            assert len(downloads)==1,("expected one actual browser download",command,len(downloads))
            path=ctx.out/filename
            downloads[0].save_as(path)
            assert data["format"]==fmt and path.read_bytes()==base64.b64decode(data["bytesBase64"],validate=True)
            assert len(path.read_bytes())==data["byteLength"]
            assert not ctx.execs(mark),"passive export mutated source"
            return path,{"sha256":sha(path),"bytes":data["byteLength"],"request":row["request"],
                         "revision":row["reply"]["revision"],"summary":data.get("summary"),
                         "omitted":data.get("omitted",[]),"assemblyProjection":data.get("assemblyProjection")}
        finally:
            ctx.page.remove_listener("download",capture)
    def persist():
        (out/"receipt.json").write_text(json.dumps(report,indent=2,ensure_ascii=False))
    with sync_playwright() as pw:
        w=Workbench(pw,args.url,args.chromium)
        ctx=BetaContext(w,out,pw,args.url,args.chromium)
        try:
            report["renderer"]=w.renderer
            print("workbench rendered; opening canonical portable seed",flush=True)
            report["coldOpen"]=cold_open(ctx,seed,evidence["source_revision"])
            print("same native model cold open",flush=True)
            assert report["coldOpen"]["readRows"]==len(evidence["expected_parts"])+evidence["grid_curve_count"]
            ctx.fit("Perspective")
            ctx.screenshot("pavilion-perspective.png")
            before=ctx.checkpoint("before-drawing.tomo3d.json")
            assert before["checkpointSha256"]==native_receipt["actualColdCheckpointSha256"],(before,native_receipt["actualColdCheckpointSha256"])
            report["nativeColdCodecHistoryEqual"]=True
            report["nativeColdCheckpointSha256"]=before["checkpointSha256"]
            for view in ("Top","Front","Right"):
                v=view.lower()
                mark=ctx.mark()
                try:
                    ctx.issue("SelNone")
                    mark=ctx.mark()
                    options=f"View={view} Scale=1:50 Unit=mm Hidden=Yes SourceLayers=Yes Section=Off"
                    ctx.issue("Make2D "+options)
                    row=receipt(ctx,mark,"drawing",v)
                    drawing=row["reply"]["result"]
                    assert drawing["summary"]["bodies"]==len(evidence["expected_parts"]),drawing["summary"]
                    assert drawing["summary"]["curves"]==evidence["grid_curve_count"],drawing["summary"]
                    assert not drawing["summary"]["skipped"],drawing["summary"]
                    (out/f"{v}-drawing-native.json").write_text(json.dumps(drawing,indent=2))
                    ctx.screenshot(f"{v}-drawing.png")
                    files={}
                    for fmt,command in (("svg","Make2DSVG"),("dxf","Make2DDXF"),("pdf","ExportPDF")):
                        path,meta=native_file(ctx,f"{command} {options}",f"{v}.{fmt}",fmt,v)
                        files[fmt]=meta
                    checked=vector_info(*(out/f"{v}.{fmt}" for fmt in ("svg","dxf","pdf")),drawing)
                    report["results"][v]={"files":files,"independent":checked,
                        "nativeReceiptSha256":sha(out/f"{v}-drawing-native.json")}
                    button=ctx.page.get_by_role("button",name="Close Make2D",exact=True)
                    if button.count():button.click()
                except Exception as e:
                    # A real received native refusal is captured, not converted
                    # into an SVG screenshot or counted as a pass.
                    trace=ctx.page.evaluate("m=>beta.calls.slice(m).filter(x=>x.request.op==='export_exact')",mark)
                    report["blockers"].append({"step":v,"exception":str(e),"actualNativeRequests":trace})
                    ctx.screenshot(f"{v}-blocked.png")
                    button=ctx.page.get_by_role("button",name="Close Make2D",exact=True)
                    if button.count() and button.is_visible():button.click()
                finally:persist()
            # If the complete scene drawing was refused, exercise an
            # explicit supported subset of the SAME pinned source. The native
            # Make2D IDs option is passed unchanged; no source clone, layer
            # deletion or silent broadening. A mixed root (grid line) remains.
            if any(v not in report["results"] for v in ("top","front","right")):
                mark=ctx.mark()
                try:
                    selected=["floor-slab","wall-south","window-a","window-b","grid-x0"]
                    options="View=Top Scale=1:50 Unit=mm Hidden=Yes SourceLayers=Yes Section=Off IDs="+",".join(selected)
                    ctx.issue("SelNone");ctx.issue("Make2D "+options)
                    row=receipt(ctx,mark,"drawing","top")
                    assert row["request"]["export"]["scope"]["ids"]==selected,row["request"]
                    drawing=row["reply"]["result"]
                    assert drawing["summary"]=={"bodies":4,"curves":1,"skipped":0},drawing["summary"]
                    (out/"selected-top-drawing-native.json").write_text(json.dumps(drawing,indent=2))
                    files={}
                    for fmt,command in (("svg","Make2DSVG"),("dxf","Make2DDXF"),("pdf","ExportPDF")):
                        path,meta=native_file(ctx,f"{command} {options}",f"selected-top.{fmt}",fmt,"top")
                        assert meta["request"]["export"]["scope"]["ids"]==selected,meta["request"]
                        files[fmt]=meta
                    checked=vector_info(*(out/f"selected-top.{fmt}" for fmt in ("svg","dxf","pdf")),drawing)
                    report["results"]["selectedDrawing"]={"scope":selected,"files":files,"independent":checked}
                except Exception as e:
                    trace=ctx.page.evaluate("m=>beta.calls.slice(m).filter(x=>x.request.op==='export_exact')",mark)
                    report["blockers"].append({"step":"selectedDrawing","exception":str(e),"actualNativeRequests":trace})
                finally:
                    button=ctx.page.get_by_role("button",name="Close Make2D",exact=True)
                    if button.count() and button.is_visible():button.click()
                    persist()
            # Verify the strict full document first. Explicit native
            # geometry-mode exchange and a separate real selected-root
            # command below do not retroactively erase this refusal.
            mark=ctx.mark()
            try:
                path,meta=native_file(ctx,"ExportSTEP Schema=AP242 Unit=mm","pavilion.step","step")
                checked=step_info(path)
                assert len(checked["solidVolumesM3"])==len(evidence["expected_parts"])
                report["results"]["step"]={"file":meta,"independent":checked}
            except Exception as e:
                trace=ctx.page.evaluate("m=>beta.calls.slice(m).filter(x=>x.request.op==='export_exact')",mark)
                report["blockers"].append({"step":"step","exception":str(e),"actualNativeRequests":trace})
            finally:persist()
            # Production Assembly=Geometry enumerates all loose model roots,
            # including analytic grid lines, and reports each unsupported
            # carrier. The source remains the exact same 19-root document.
            mark=ctx.mark()
            try:
                ctx.issue("SelNone")
                path,meta=native_file(ctx,"ExportSTEP Schema=AP242 Unit=mm Assembly=Geometry","pavilion-geometry.step","step")
                assert meta["request"]["export"]["assembly"]=="geometry"
                projection=meta["assemblyProjection"]
                assert projection and projection["linksPreserved"] is False
                assert projection["rootInstances"]==0 and projection["occurrenceLeaves"]==0
                omitted=meta["omitted"]
                omitted_ids={x["entityId"] for x in omitted}
                assert len(omitted_ids)==len(omitted)
                full_ids={r["id"] for r in evidence["expected_parts"]}|{f"grid-{a}{i}" for a in "xy" for i in range(3)}
                assert omitted_ids<=full_ids and projection["exportedLooseObjects"]+len(omitted_ids)==len(full_ids)
                expected=sorted(r["volume"] for r in evidence["expected_parts"] if r["id"] not in omitted_ids)
                checked=step_info(path)
                got=sorted(checked["solidVolumesM3"])
                assert len(got)==len(expected) and all(math.isclose(a,b,rel_tol=1e-8,abs_tol=1e-8) for a,b in zip(got,expected)),(got,expected)
                report["results"]["stepGeometry"]={"file":meta,"independent":checked,"expectedExportedVolumesM3":expected}
                if omitted:
                    report["blockers"].append({"step":"stepGeometryOmissions","actualNativeOmissions":omitted,
                                               "reason":"Explicit geometry-only export succeeded for admitted roots; omitted native roots remain unresolved."})
            except Exception as e:
                trace=ctx.page.evaluate("m=>beta.calls.slice(m).filter(x=>x.request.op==='export_exact')",mark)
                report["blockers"].append({"step":"stepGeometry","exception":str(e),"actualNativeRequests":trace})
            finally:persist()
            # Select a single known exposed part by real viewport click in
            # unlocked/unhidden Top view (x=1,y=2.5 lies in the slab outside
            # roof, eaves, columns, window/rail/stair, and reference axes).
            # Assert actual export scope before accepting any selected STEP.
            mark=ctx.mark()
            try:
                ctx.issue("SelNone");ctx.fit("Top");ctx.click("top",(1.,2.5,0.))
                ctx.screenshot("selected-floor-slab.png")
                path,meta=native_file(ctx,"ExportSelected Format=STEP Schema=AP242 Unit=mm Assembly=Geometry","selected-slab.step","step")
                assert meta["request"]["export"]["ids"]==["floor-slab"],meta["request"]
                assert not meta["omitted"] and meta["assemblyProjection"]["exportedLooseObjects"]==1
                checked=step_info(path)
                assert checked["validSolids"]==1 and math.isclose(checked["solidVolumesM3"][0],12.,rel_tol=1e-8,abs_tol=1e-8),checked
                report["results"]["selectedStep"]={"file":meta,"independent":checked}
            except Exception as e:
                trace=ctx.page.evaluate("m=>beta.calls.slice(m).filter(x=>x.request.op==='export_exact')",mark)
                report["blockers"].append({"step":"selectedStep","exception":str(e),"actualNativeRequests":trace})
            finally:persist()
            saved=ctx.checkpoint("after-drawing.tomo3d.json")
            assert saved["checkpointSha256"]==before["checkpointSha256"]
            # New browser process, not hot context refresh.
            w.close()
            w=Workbench(pw,args.url,args.chromium)
            ctx.replace_workbench(w)
            report["secondColdOpen"]=cold_open(ctx,out/saved["file"],saved["revision"])
            resave=ctx.checkpoint("after-second-cold.tomo3d.json")
            assert resave["checkpointSha256"]==saved["checkpointSha256"]
            report["readOnlySourceUnchanged"]=sha(source)==evidence["source_sha256"]
            report["coldSaveSha256"]=resave["checkpointSha256"]
            report["browserErrors"]=w.errors
        except Exception as e:
            report["blockers"].append({"step":"workflow","exception":str(e),"traceback":traceback.format_exc()})
            try:
                report["actualCommandLog"]=ctx.page.locator(".command-bar__log-text").all_text_contents()
                report["actualWorkerRequests"]=ctx.page.evaluate("()=>beta.calls.map(c=>({op:c.request.op,revision:c.reply.revision,ok:c.reply.ok,error:c.reply.error}))")
                ctx.screenshot("workflow-blocked.png")
            except Exception:pass
        finally:
            persist()
            w.close()
    return not report["blockers"]

if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("--repo",required=True);p.add_argument("--source",required=True)
    p.add_argument("--out",required=True);p.add_argument("--url",required=True);p.add_argument("--native-wasm-receipt",required=True)
    p.add_argument("--chromium",default=os.environ.get("CHROMIUM_PATH"))
    a=p.parse_args()
    sys.exit(0 if run(a) else 1)
