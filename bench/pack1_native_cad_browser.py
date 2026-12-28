#!/usr/bin/env python3
"""Measure the current Rust DXF import and ordinary Perspective/Concept controls.

Run against equally built baseline and candidate workbenches, e.g.:
  CHROMIUM_PATH=/path/to/chromium python bench/pack1_native_cad_browser.py \
      http://127.0.0.1:17125 --out /tmp/native-cad
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import time
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright
from pack1_cad_browser import OBSERVE, VIEWPORT, drag, issue

WITNESSES = ((-58, 46, 3), (58, 46, 3))

# Observe actual WASM responses; this neither supplies outputs nor changes the
# worker requests. Identifiers are discovered from returned native line geometry.
OBSERVE_NATIVE = r"""
const ctor = window.Worker;
const native = window.cadNative = {reads:[], review:null, accepted:null, errors:[]};
window.Worker = class extends ctor {
    constructor(...args) {
        super(...args);
        this.addEventListener("message", ({data}) => {
            if (typeof data?.output !== "string") return;
            let w;
            try { w = JSON.parse(data.output); } catch { return; }
            if (w.protocolVersion !== 2) return;
            if (!w.ok) { native.errors.push(w.error); return; }
            const r = w.result;
            if (r.op === "review_dxf") native.review = r.summary;
            if (r.op === "accept_dxf") native.accepted = {revision:w.revision, documentId:w.documentId};
            if (r.op === "read" && Array.isArray(r.views)) {
                native.reads.push({revision:w.revision,documentId:w.documentId,rows:r.views});
            }
        });
    }
};
native.snapshot = witnesses => {
    const read = native.reads.findLast(r => r.documentId === native.accepted?.documentId &&
        r.rows.some(x => x.display.kind === "curve"));
    if (!read || !cadBench.frame) return null;
    const rows = read.rows.filter(r => r.display.status === "ready" && r.display.representation === "line");
    // Source positions are exact and can be centered by the import UI.
    const templates=witnesses.map((xyz) => xyz.map((v,i) => v-native.review.shiftMetres[i]));
    const match=(a,b) => a.every((v,i) => Math.abs(v-b[i])<1e-5);
    const hits = templates.map(p => {
        const row=rows.find(r => {
            const {placement:{origin:o},positions:[a,b]} = r.display;
            return match([o.x,o.y,o.z].map((v,i)=>v+(a[i]+b[i])/2),p);
        });
        if (!row) return null;
        const origin=row.display.placement.origin;
        const ends=row.display.positions;
        let object;
        cadBench.frame.scene.traverse(o => {
            if (!o.isLineSegments || o.geometry.attributes.position?.count !== 2 ||
                !match(o.position.toArray(),[origin.x,origin.y,origin.z])) return;
            const position=o.geometry.attributes.position;
            if (match([position.getX(0),position.getY(0),position.getZ(0)],ends[0])&&
                match([position.getX(1),position.getY(1),position.getZ(1)],ends[1]))
                object=o;
        });
        return {entityId:row.entityId,world:p,uuid:object?.uuid,color:object?.material.color.getHex()};
    });
    return {count:rows.length,revision:read.revision,hits};
};
"""


def fixture(count: int) -> bytes:
    words: list[str] = []

    def pair(*values):
        words.extend(map(str, values))

    pair(0, "SECTION", 2, "HEADER", 9, "$ACADVER", 1, "AC1015",
         9, "$INSUNITS", 70, 6, 0, "ENDSEC", 0, "SECTION", 2, "TABLES")
    pair(0, "TABLE", 2, "LAYER", 70, 1, 0, "LAYER", 2, "PLAN", 70, 0,
         62, 7, 6, "CONTINUOUS", 0, "ENDTAB", 0, "ENDSEC", 0, "SECTION", 2, "ENTITIES")

    def segment(i, x, y, z, end_x, end_y):
        pair(0, "LINE", 5, format(i + 256, "X"), 8, "PLAN", 10, x, 20, y, 30, z,
             11, end_x, 21, end_y, 31, z)

    for i, (x, y, z) in enumerate(WITNESSES):
        segment(i, x-4, y, z, x+4, y)
    for i in range(count - 2):
        x, y = (i % 100) - 50, (i // 100) - 35
        segment(i+2, x, y, 0, x+.75, y+.25)
    pair(0, "ENDSEC", 0, "EOF")
    return ("\n".join(words)+"\n").encode("ascii")


def run(args):
    args.out.mkdir(parents=True, exist_ok=True)
    source=fixture(args.lines)
    path=args.out / f"native-{args.lines}.dxf"
    path.write_bytes(source)
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
            args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        page=browser.new_page(viewport=VIEWPORT,device_scale_factor=1,locale="en-US")
        page.set_default_timeout(90_000)
        page.add_init_script(OBSERVE + OBSERVE_NATIVE)
        errors=[]
        page.on("pageerror", lambda e:errors.append(str(e)))
        try:
            page.goto(args.url,wait_until="domcontentloaded")
            canvas=page.locator(".viewport3d canvas").first
            expect(canvas).to_be_visible(timeout=35_000)
            print("viewport ready",flush=True)
            page.locator('input[type=file][aria-label="Import CAD .dxf or .dwg file"]').set_input_files(str(path))
            review=page.get_by_role("button",name="Review native DXF",exact=True)
            expect(review).to_be_enabled(timeout=35_000)
            print("native chooser ready",flush=True)
            t0=time.perf_counter()
            review.click()
            summary_locator=page.locator('[role="dialog"] [role="status"]').filter(has_text="native exact curves")
            accept=page.get_by_role("button",name="Import reviewed exact curves",exact=True)
            early_failure=page.locator('[role="dialog"] [role="alert"]')
            expect(accept.or_(early_failure).first).to_be_visible(timeout=35_000)
            if args.probe_limit:
                assert not accept.is_visible(), "above-cap file unexpectedly offered import"
                receipt=page.evaluate("""()=>({errors:cadNative.errors,accepted:cadNative.accepted,
                    reads:cadNative.reads.map(r=>[r.revision,r.rows.length])})""")
                assert receipt["accepted"] is None and receipt["reads"]==[[0,0]],receipt
                assert receipt["errors"]==[{"code":"dxfReviewRejected",
                    "message":"invalid parameter batch: expected 1 to 4096 entities"}],receipt
                result={"schema":"tomo.pack1.native-dxf-limit/1","curves":args.lines,
                    "sourceSha256":hashlib.sha256(source).hexdigest(),
                    "browser":browser.version,"visibleMessage":early_failure.inner_text(),**receipt}
                (args.out/"native-dxf-limit.json").write_text(json.dumps(result,indent=2)+"\n")
                print(result,flush=True)
                return
            assert accept.is_visible(),early_failure.all_text_contents()
            review_ms=(time.perf_counter()-t0)*1000
            summary=summary_locator.inner_text()
            print(summary,flush=True)
            assert f"{args.lines} native exact curves" in summary,summary
            t0=time.perf_counter()
            accept.click()
            print("confirmed exact import in chooser",flush=True)
            page.wait_for_function("""n=>cadNative.accepted?.revision===1&&
                cadNative.reads.some(r=>r.revision===1&&r.rows.length===n)""",arg=args.lines)
            print("observed native publication revision 1",flush=True)
            page.wait_for_function("()=>cadBench.frame&&cadBench.frame.lines>=100")
            import_ms=(time.perf_counter()-t0)*1000
            print(f"reviewed and imported {args.lines} actual exact lines {review_ms:.1f}/{import_ms:.1f} ms",flush=True)
            issue(page,"Perspective")
            issue(page,"Concept")
            expect(page.locator(".vp-display-badge")).to_have_text("Concept",timeout=35_000)
            issue(page,"ZoomExtents")
            page.wait_for_timeout(1400)
            snap=page.evaluate("xy=>cadNative.snapshot(xy)",WITNESSES)
            assert snap and snap["count"]==args.lines and snap["revision"]==1,snap
            assert all(h and h.get("uuid") and h["entityId"] for h in snap["hits"]),snap
            baseline=[(h["uuid"],h["entityId"]) for h in snap["hits"]]
            native_ids=[h["entityId"] for h in snap["hits"]]
            rgb=[h["color"] for h in snap["hits"]]
            assert all(color!=0x11bde8 for color in rgb),snap
            print(f"native witnesses: {native_ids}",flush=True)
            # Measure both pans before initiating any orbit so pending damping
            # cannot be mistaken for a pan modifying the camera quaternion.
            metrics={"unselected/pan":drag(page,canvas,pan=True,steps=args.steps)}
            issue(page,"ZoomExtents")
            page.wait_for_timeout(1400)
            picks=[]
            for action,index,key,colors in (("click",0,None,[0x11bde8,rgb[1]]),
                                             ("shift-add",1,"Shift",[0x11bde8,0x11bde8]),
                                             ("ctrl-subtract",0,"Control",[rgb[0],0x11bde8])):
                xy=page.evaluate("xyz=>cadBench.project(xyz)",snap["hits"][index]["world"])
                box=canvas.bounding_box()
                assert box["x"]+8<xy[0]<box["x"]+box["width"]-8 and box["y"]+8<xy[1]<box["y"]+box["height"]-8,(xy,box)
                if key:
                    page.keyboard.down(key)
                t0=time.perf_counter()
                try:
                    page.mouse.click(*xy)
                finally:
                    if key:
                        page.keyboard.up(key)
                snapshot=page.wait_for_function("""([world,colors])=>{
                    const s=cadNative.snapshot(world);
                    return s?.hits.every((h,i)=>h?.color===colors[i])&&s;
                }""",arg=[WITNESSES,colors],timeout=15_000).json_value()
                assert [(h["uuid"],h["entityId"]) for h in snapshot["hits"]]==baseline,snapshot
                picks.append({"action":action,"entityId":native_ids[index],"px":xy,
                              "clickToHighlightMs":(time.perf_counter()-t0)*1000,"witnesses":snapshot["hits"]})
                print(f"{action} native ID {native_ids[index]}: {picks[-1]['clickToHighlightMs']:.1f} ms",flush=True)
            canvas.screenshot(path=str(args.out/"native-highlight.png"))
            issue(page,"ZoomExtents")
            page.wait_for_timeout(1200)
            metrics["selected/pan"]=drag(page,canvas,pan=True,steps=args.steps)
            issue(page,"ZoomExtents")
            page.wait_for_timeout(1200)
            metrics["selected/orbit"]=drag(page,canvas,pan=False,steps=args.steps)
            after=page.evaluate("xy=>cadNative.snapshot(xy)",WITNESSES)
            assert [(h["uuid"],h["entityId"],h["color"]) for h in after["hits"]]==[
                (*baseline[0],rgb[0]),(*baseline[1],0x11bde8)],after
            issue(page,"SelNone")
            page.wait_for_function("""([world,colors])=>{
                const s=cadNative.snapshot(world);
                return s?.hits.every((h,i)=>h?.color===colors[i]);
            }""",arg=[WITNESSES,rgb],timeout=15_000)
            issue(page,"ZoomExtents")
            page.wait_for_timeout(1200)
            metrics["unselected/orbit"]=drag(page,canvas,pan=False,steps=args.steps)
            issue(page,"Undo")
            page.wait_for_function("""()=>cadNative.reads.some(r=>r.revision===2&&
                r.documentId===cadNative.accepted.documentId&&r.rows.length===0)""",timeout=30_000)
            issue(page,"Redo")
            page.wait_for_function("""n=>cadNative.reads.some(r=>r.revision===3&&
                r.documentId===cadNative.accepted.documentId&&r.rows.length===n)""",arg=args.lines,timeout=30_000)
            replay=page.wait_for_function("""xy=>{const s=cadNative.snapshot(xy);
                return s?.revision===3&&s.hits.every(h=>h?.uuid)&&s;}""",arg=WITNESSES,timeout=30_000).json_value()
            assert [h["entityId"] for h in replay["hits"]]==native_ids,replay
            assert not errors,errors
            result={"schema":"tomo.pack1.native-cad-browser/1","sourceBytes":len(source),
                "sourceSha256":hashlib.sha256(source).hexdigest(),
                "curves":args.lines,"nativeReview":summary,"nativeRevision":snap["revision"],
                "undoRedo":{"emptyRevision":2,"restoredRevision":3,"stableWitnessIds":native_ids},
                "browser":browser.version,"renderer":page.evaluate("cadBench.renderer()"),
                "reviewWallMs":review_ms,"publicationWallMs":import_ms,"navigation":metrics,"picks":picks}
            (args.out/"native-dxf.json").write_text(json.dumps(result,indent=2)+"\n")
            for key,m in metrics.items():
                print(key,{k:m[k] for k in ("drawCalls","cpuSubmitMs","frameCadenceMs")})
        except Exception:
            print("Native UAT failed:",page.locator('[role="alert"]').all_text_contents(),errors,
                  page.evaluate("window.cadNative && ({review:cadNative.review,accepted:cadNative.accepted,errors:cadNative.errors,reads:cadNative.reads.map(r=>[r.revision,r.rows.length])})"),
                  flush=True)
            try:
                page.screenshot(path=str(args.out/"native-error.png"),timeout=10_000)
            except Exception:
                pass
            raise
        finally:
            browser.close()


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("--out",type=Path,required=True)
    parser.add_argument("--lines",type=int,default=4096)
    parser.add_argument("--steps",type=int,default=15)
    parser.add_argument("--probe-limit",action="store_true",help="Verify existing checked DXF batch rejection; use --lines 5000.")
    args=parser.parse_args()
    valid_count = 4096 < args.lines <= 6000 if args.probe_limit else 512 <= args.lines <= 4096
    if urlsplit(args.url).hostname not in {"localhost","127.0.0.1","::1"} or not valid_count or args.steps<10:
        parser.error("Use a loopback workbench and ten or more steps. Lines: 512–4,096 normally; 4,097–6,000 for --probe-limit.")
    run(args)
