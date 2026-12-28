#!/usr/bin/env python3
"""Issue #592: open ordinary DXF-derived CAD and replay actual mouse input.

Run against an unmodified baseline and a candidate loopback workbench:
  CHROMIUM_PATH=/path/to/chromium python bench/pack1_cad_browser.py \
      http://127.0.0.1:1420 --out /tmp/pack1
Use the same build flavor, Chromium, DPR and machine for both runs.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import subprocess
import time
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

DESKTOP = Path(__file__).resolve().parents[1] / "apps/desktop"
VIEWPORT = {"width": 1440, "height": 900}
WITNESSES = [
    ("cad-crv-00001", (130, 109, 4)),
    ("cad-crv-00002", (150, 109, 4)),
]

# Three publishes this existing development observer event on construction.
# Don't walk the scene or run expensive test callbacks inside the timed frames.
OBSERVE = r"""
const b = window.cadBench = {frame:null, frames:null};
const targets = new Set(["cad-crv-00001","cad-crv-00002"]);
const events = window.__THREE_DEVTOOLS__ = new EventTarget();
const known = new WeakSet();
events.addEventListener("observe", e => {
    const renderer = e.detail;
    if (!renderer.isWebGLRenderer || known.has(renderer)) return;
    known.add(renderer);
    const original = renderer.render.bind(renderer);
    renderer.render = (scene,camera) => {
        if (renderer.getRenderTarget() || !scene.isScene ||
            !renderer.domElement.closest(".viewport3d") || !camera.isPerspectiveCamera)
            return original(scene,camera);
        const start = performance.now();
        const result = original(scene,camera);
        const end = performance.now();
        const {calls,lines,triangles} = renderer.info.render;
        b.frame = {scene,camera,renderer,start,end,calls,lines,triangles,seq:(b.frame?.seq??0)+1};
        if (b.frames) b.frames.push({start,submitMs:end-start,calls,lines,triangles,
            dpr:renderer.getPixelRatio()});
        return result;
    };
});
b.pose = () => [...b.frame.camera.position.toArray(), ...b.frame.camera.quaternion.toArray()];
b.objects = () => {
    if (!b.frame) return null;
    const {scene} = b.frame, model = scene.getObjectByName("Tomo3DModel");
    if (!model) return null;
    const out = {count:0, selected:0, triangles:0, witnesses:{}, draftingChildren:0};
    model.traverse(o => {
        if (o.isMesh && o.userData.meshId?.startsWith("cad-mesh-"))
            out.triangles += (o.geometry.index?.count ?? o.geometry.attributes.position.count) / 3;
        const id=o.userData.curveId;
        if (!id?.startsWith("cad-crv-")) return;
        out.count++;
        if (o.material.color?.getHex()===0xffd84d) out.selected++;
        if (targets.has(id)) out.witnesses[id] = {rgb:o.material.color.getHex(),uuid:o.uuid};
    });
    out.draftingChildren = scene.getObjectByName("draftingGroup")?.children.filter(o=>o.userData.annotationId?.startsWith("cad-ann-")).length ?? 0;
    return out;
};
b.project = (world) => {
    const {camera,renderer} = b.frame;
    const p = camera.position.clone().set(...world).project(camera);
    const r = renderer.domElement.getBoundingClientRect();
    return [r.left+(p.x+1)*r.width/2,r.top+(1-p.y)*r.height/2];
};
b.renderer = () => {
    const {renderer} = b.frame, gl=renderer.getContext();
    const info=gl.getExtension("WEBGL_debug_renderer_info");
    return info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
};
"""


def build_fixture(line_count: int, text_count: int) -> bytes:
    """World metres. Two elevated witnesses and tiles separate from the grid."""
    parts = []

    def pair(*values):
        parts.extend(str(x) for x in values)

    def line(a, b, layer="CAD_LINES"):
        pair(0, "LINE", 8, layer, 10, a[0], 20, a[1], 30, a[2],
             11, b[0], 21, b[1], 31, b[2])

    pair(0, "SECTION", 2, "HEADER", 9, "$ACADVER", 1, "AC1015",
         9, "$INSUNITS", 70, 6, 0, "ENDSEC", 0, "SECTION", 2, "ENTITIES")
    line((126, 109, 4), (134, 109, 4))
    line((146, 109, 4), (154, 109, 4))
    for i in range(line_count - len(WITNESSES)):
        x, y = (i % 300) - 150, (i // 300) - 55
        line((x, y, 0), (x + 0.65, y + 0.23, 0))
    for i in range(8):
        x = -140 + i * 30
        pair(0, "3DFACE", 8, "CAD_TRIANGLES", 10, x, 20, 66, 30, 2,
             11, x + 10, 21, 66, 31, 2, 12, x, 22, 78, 32, 10,
             13, x, 23, 78, 33, 10)
    for i in range(text_count):
        pair(0, "TEXT", 8, "CAD_TEXT", 10, -140 + i % 12 * 24, 20, 87 + i // 12 * 6,
             30, 0, 40, 2.4, 1, f"Grid {i + 1:02}")
    pair(0, "ENDSEC", 0, "EOF")
    return ("\n".join(parts) + "\n").encode("ascii")


def summary(values):
    a = sorted(values)
    assert a, "No browser samples"
    def percentile(p):
        i = (len(a) - 1) * p
        j = math.floor(i)
        return a[j] + (a[math.ceil(i)] - a[j]) * (i - j)
    return {"p50": percentile(.50), "p95": percentile(.95), "max": a[-1]}


def issue(page, command):
    field = page.locator(".command-bar__input")
    if field.evaluate("e=>e.readOnly"):
        field.focus()
        field.evaluate("""(e,value)=>{e.select();const d=new DataTransfer();d.setData("text/plain",value);
            e.dispatchEvent(new ClipboardEvent("paste",{clipboardData:d,bubbles:true,cancelable:true}));}""", command)
    else:
        field.fill(command)
    field.press("Enter")


def drag(page, canvas, *, pan: bool, steps: int):
    bounds = canvas.bounding_box()
    x = bounds["x"] + bounds["width"] * .47
    y = bounds["y"] + bounds["height"] * .53
    pose = page.evaluate("cadBench.pose()")
    page.mouse.move(x, y)
    if pan:
        page.keyboard.down("Shift")
    page.mouse.down(button="right")
    page.evaluate("()=>{cadBench.frames=[]}")
    start = time.perf_counter()
    try:
        # Same physical trajectory. A slower renderer may backpressure CDP;
        # preserve actual elapsed time and input count instead of estimating FPS.
        for i in range(1, steps + 1):
            t = i / steps
            page.mouse.move(x + 109 * t, y + 28 * math.sin(t * math.pi))
            time.sleep(.025)
        frames = page.evaluate("()=>{const f=cadBench.frames;cadBench.frames=null;return f}")
    finally:
        page.mouse.up(button="right")
        if pan:
            page.keyboard.up("Shift")
    elapsed = (time.perf_counter() - start) * 1000
    new_pose = page.evaluate("cadBench.pose()")
    assert any(abs(a-b) > 1e-6 for a,b in zip(pose,new_pose)), (pan,pose,new_pose)
    if pan:
        assert min(max(abs(a-b) for a,b in zip(pose[3:],new_pose[3:])),
                   max(abs(a+b) for a,b in zip(pose[3:],new_pose[3:]))) < 1e-5, (pose,new_pose)
    assert len(frames) >= 5, (pan, frames)
    p = {
        "elapsedMs":elapsed, "steps":steps, "samples":len(frames),
        "frameCadenceMs":summary([q["start"]-p["start"] for p,q in zip(frames,frames[1:])]),
        "cpuSubmitMs":summary([f["submitMs"] for f in frames]),
        "drawCalls":summary([f["calls"] for f in frames]),
        "linesDrawn":summary([f["lines"] for f in frames]),
        "trianglesDrawn":summary([f["triangles"] for f in frames]),
        "effectiveDpr":sorted({f["dpr"] for f in frames}),
        "rawFrames":frames,
    }
    return p


def one_run(pw,args,path,source,text_count,repeat):
    browser=pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
        args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    try:
        page=browser.new_page(viewport=VIEWPORT,device_scale_factor=1,locale="en-US")
        page.set_default_timeout(180_000)
        page.add_init_script(OBSERVE)
        errors=[]
        page.on("pageerror",lambda e:errors.append(str(e)))
        page.goto(args.url,wait_until="domcontentloaded")
        canvas=page.locator(".viewport3d canvas").first
        expect(canvas).to_be_visible(timeout=90_000)
        start=time.perf_counter()
        page.locator('input[type=file][aria-label="Open TOMO3D project"]').set_input_files(str(path))
        expect(page.locator(".command-bar__log-text").filter(has_text=path.name).last).to_be_visible(timeout=120_000)
        page.wait_for_function("n=>cadBench.frame?.lines>=100&&cadBench.objects()?.count===n",arg=args.lines)
        import_ms=(time.perf_counter()-start)*1000
        issue(page,"Perspective")
        expect(page.locator(".vp-display-badge")).to_have_text("Concept",timeout=20_000)
        print(f"loaded text={text_count} repeat={repeat}",flush=True)
        # Wait for draw state once, outside sampling, and ensure real lines and
        # triangles survived import, even if the draw proxy chooses other Objects.
        state=page.evaluate("cadBench.objects()")
        assert state["count"]==args.lines and state["triangles"]==8,state
        assert state["draftingChildren"]==text_count,state
        renderer=page.evaluate("cadBench.renderer()")
        picks=[]
        if not args.navigation_only:
            issue(page,"Gumball")
            expect(page.locator(".command-bar__log-text").filter(has_text="Gumball: OFF.").last).to_be_visible(timeout=60_000)
            issue(page,"SelNone")
            issue(page,"ZoomExtents")
            page.wait_for_timeout(1600)
            for action,index,key,want in (("click",0,None,1),("shift-add",1,"Shift",2),("ctrl-subtract",0,"Control",1)):
                id,world=WITNESSES[index]
                xy=page.evaluate("world=>cadBench.project(world)",world)
                box=canvas.bounding_box()
                assert box["x"]+8<xy[0]<box["x"]+box["width"]-8 and box["y"]+8<xy[1]<box["y"]+box["height"]-8,(id,xy,box)
                if key: page.keyboard.down(key)
                mark=time.perf_counter()
                try:
                    page.mouse.click(*xy)
                finally:
                    if key: page.keyboard.up(key)
                try:
                    observed=page.wait_for_function("""([id,n,subtract])=>{
                    const o=cadBench.objects();
                    return o?.selected===n&&(o.witnesses[id]?.rgb===0xffd84d)===!subtract&&o;
                    }""",arg=[id,want,action=="ctrl-subtract"],timeout=20_000).json_value()
                except Exception:
                    print("Pick witness mismatch",action,id,xy,page.evaluate("cadBench.objects()"),flush=True)
                    raise
                print("physical pick",action,id,"selected",observed["selected"],flush=True)
                picks.append({"action":action,"id":id,"pixels":xy,"clickToHighlightMs":(time.perf_counter()-mark)*1000,
                              "selected":observed["selected"],"witnesses":observed["witnesses"]})
            canvas.screenshot(path=str(args.out / f"highlight-text{text_count}-rep{repeat}.png"))
            issue(page,"Gumball")
            expect(page.locator(".command-bar__log-text").filter(has_text="Gumball: ON.").last).to_be_visible(timeout=60_000)
        metrics={}
        # Pan before orbit so no preceding rotational damping can pollute it.
        for motion in args.motion:
            for selected in (a=="selected" for a in args.selection):
                issue(page,"SelAll" if selected else "SelNone")
                name="selected" if selected else "unselected"
                issue(page,"ZoomExtents")
                page.wait_for_timeout(1600)
                observed=page.evaluate("cadBench.objects()")
                assert observed["selected"]==(args.lines if selected else 0),observed
                metrics[name+"/"+motion]=drag(page,canvas,pan=motion=="pan",steps=args.steps)
                print(f"text={text_count} repeat={repeat} {name}/{motion}: "+
                      str({k:metrics[name+"/"+motion][k] for k in ("samples","frameCadenceMs","cpuSubmitMs","drawCalls")}),flush=True)
        assert not errors,errors
        return {"browser":browser.version,"renderer":renderer,"textCount":text_count,"repeat":repeat,
                "sourceBytes":source.stat().st_size,"sourceSha256":hashlib.sha256(source.read_bytes()).hexdigest(),
                "projectSha256":hashlib.sha256(path.read_bytes()).hexdigest(),
                "wallProjectOpenMs":import_ms,"curves":state["count"],"triangles":state["triangles"],
                "draftingObjects":state["draftingChildren"],"navigation":metrics,"picks":picks}
    finally:
        browser.close()


def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("url")
    ap.add_argument("--out",type=Path,required=True)
    ap.add_argument("--lines",type=int,default=33_000)
    ap.add_argument("--repeats",type=int,default=3)
    ap.add_argument("--steps",type=int,default=24)
    ap.add_argument("--text",nargs="+",type=int,default=[0,24])
    ap.add_argument("--motion",nargs="+",choices=("pan","orbit"),default=["pan","orbit"])
    ap.add_argument("--selection",nargs="+",choices=("unselected","selected"),default=["unselected","selected"])
    ap.add_argument("--navigation-only",action="store_true",help="Partial diagnostic; does not verify picking.")
    args=ap.parse_args()
    if urlsplit(args.url).hostname not in {"localhost","127.0.0.1","::1"}:
        ap.error("Use a loopback workbench.")
    if args.lines < 5000 or args.steps < 10 or args.repeats < 1 or min(args.text) < 0:
        ap.error("Use at least 5000 curves, 10 steps and 1 repeat.")
    args.out.mkdir(parents=True,exist_ok=True)
    result={"schema":"tomo.pack1.cad-browser/1","viewport":VIEWPORT,"platform":platform.platform(),
            "devicePixelRatio":1,"runs":[],"startedUtc":datetime.now(timezone.utc).isoformat(),
            "timingScope":"Frame cadence between actual renderer.render starts. CPU submission excludes async GPU completion. Project open is a separate wall-clock observation."}
    with sync_playwright() as pw:
        for count in args.text:
            source=(args.out / f"synthetic-cad-{args.lines}-{count}.dxf").resolve()
            source.write_bytes(build_fixture(args.lines,count))
            path=source.with_suffix(".tomo3d.json")
            subprocess.run([str(DESKTOP / "node_modules/vite-node/vite-node.mjs"),
                            "scripts/pack1-cad-project.ts", str(source), str(path)],
                           cwd=DESKTOP,check=True)
            for repeat in range(1,args.repeats+1):
                result["runs"].append(one_run(pw,args,path,source,count,repeat))
                result["updatedUtc"]=datetime.now(timezone.utc).isoformat()
                (args.out/"results.json").write_text(json.dumps(result,indent=2)+"\n")


if __name__ == "__main__":
    main()
