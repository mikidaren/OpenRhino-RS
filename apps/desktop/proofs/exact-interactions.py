"""Run against a production 'npm run build' served on loopback (Python Playwright, Pillow).
Example: CHROMIUM_PATH=/path/to/chrome python proofs/exact-interactions.py http://127.0.0.1:1420/ lifecycle selection
Pass --renderer system --headful on a hardware-GPU workstation for native-driver timing.
No test-only app hooks: send real commands and mouse input; observe real Worker replies
and projected geometry from Three's DevTools events, never synthesize geometry or replies.
"""
import argparse
import json
import io
from PIL import Image, ImageChops
import os
import re
import sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright, expect

OBSERVE = r"""
const seen = window.proof = { calls: [], frames: new Map(), renderMs: [] };
const observedMaterials = new WeakSet();
const gizmoProbes = new WeakMap();
seen.armSelectionTimer = (trigger='pointerup') => {
  seen.selectionSample = {before:seen.geom().color};
  // Observe the time the real material is assigned without replacing rendering or picking.
  const obj=seen.box, desc=Object.getOwnPropertyDescriptor(obj,'material');
  if(!observedMaterials.has(obj) && desc?.configurable && Object.hasOwn(desc,'value')){
    let material=desc.value; observedMaterials.add(obj);
    Object.defineProperty(obj,'material',{configurable:true,enumerable:desc.enumerable,
      get:()=>material,set:next=>{material=next;const s=seen.selectionSample;
        if(s?.up!==undefined && next.color?.getHex()!==s.before && s.swap===undefined)s.swap=performance.now()-s.up;}});
  }
  document.addEventListener(trigger,() => {seen.selectionSample.up=performance.now();},
    {capture:true, once:true});
};
const events = window.__THREE_DEVTOOLS__ = new EventTarget();
events.addEventListener('observe', e => {
  const renderer = e.detail;
  if (!renderer.isWebGLRenderer) return;
  const original = renderer.render.bind(renderer);
  renderer.render = (scene, camera) => {
    // Scratch-target warmup is never a screen frame or a timing sample.
    if(renderer.getRenderTarget()!==null)return original(scene,camera);
    const sampleBefore=seen.selectionSample;
    if(sampleBefore?.up!==undefined && sampleBefore.pre===undefined && scene.isScene && camera.isPerspectiveCamera && seen.frames.get(scene)?.canvas===renderer.domElement) {
      const color=seen.box?.material?.color?.getHex();
      if(color!==undefined && color!==sampleBefore.before) {
        sampleBefore.pre=performance.now()-sampleBefore.up;
        sampleBefore.programsBefore=renderer.info.programs?.length;
      }
    }
    if(!gizmoProbes.has(scene)){
      const probes=[];
      scene.getObjectByName?.("RhinoGumball")?.traverse(n=>{
        if(n.isMesh&&n.material?.visible&&n.renderOrder===1000&&probes.length<6)probes.push(n);
      });
      gizmoProbes.set(scene,probes);
    }
    const probes=sampleBefore?.up!==undefined&&sampleBefore.gizmoMs===undefined
      ? gizmoProbes.get(scene) : [];
    let gizmoDrawn=false, ret, submitted;
    const oldAfter=probes.map(p=>{
      const previous=p.onAfterRender;
      p.onAfterRender=function(...args){gizmoDrawn=true;return previous?.apply(this,args);};
      return previous;
    });
    const drawStarted=performance.now();
    try{
      ret=original(scene,camera);
      submitted=performance.now();
    }finally{
      for(let i=0;i<probes.length;i++)probes[i].onAfterRender=oldAfter[i];
    }
    if (scene.isScene && camera.isPerspectiveCamera &&
        renderer.domElement.closest('.viewport3d')) {
      const vp = {copy(v){Object.assign(this, {x:v.x,y:v.y,w:v.z,h:v.w});return this;}};
      renderer.getCurrentViewport(vp);
      seen.frames.set(scene, {camera, canvas:renderer.domElement, vp});
      seen.renderMs.push(submitted-drawStarted); if(seen.renderMs.length>120)seen.renderMs.shift();
      const sample=seen.selectionSample;
      if(sample?.up!==undefined && gizmoDrawn && sample.gizmoMs===undefined){
        sample.gizmoMs=submitted-sample.up;
      }
      if (sample?.up!==undefined && sample.ms===undefined) {
        const color=seen.box?.material?.color?.getHex();
        if(color!==undefined && sample.before!==color) {
          sample.ms=submitted-sample.up;
          sample.gizmoIncluded=gizmoDrawn;
          sample.programsAfter=renderer.info.programs?.length;
        }
      }
    }
    return ret;
  };
});
const send = Worker.prototype.postMessage, workers = new WeakMap();
Worker.prototype.postMessage = function(msg, ...rest) {
  let requests = workers.get(this);
  if (!requests) {
    requests = new Map(); workers.set(this, requests);
    this.addEventListener('message', ({data}) => {
      if (typeof data?.output !== 'string' || !requests.has(data.id)) return;
      try { const reply=JSON.parse(data.output);
        seen.calls.push({request:requests.get(data.id),reply}); requests.delete(data.id);
      } catch { /* not this protocol */ }
    });
  }
  if (typeof msg?.input === 'string') {
    try { const request=JSON.parse(msg.input);
      if(request.protocolVersion===2) requests.set(msg.id,request);
    } catch { /* not this protocol */ }
  }
  return send.call(this,msg,...rest);
};
// Fold actual observed whole-document receipts. A delta omits unchanged
// entities, so absence in its rows does not prove absence in the model.
seen.committedRead = (revision, documentId, from=0) => {
  const history=new Map(), encoder=new TextEncoder();
  let current;
  const order=(a,b)=>{
    const x=encoder.encode(a.entityId),y=encoder.encode(b.entityId);
    for(let i=0;i<Math.min(x.length,y.length);i++)if(x[i]!==y[i])return x[i]-y[i];
    return x.length-y.length;
  };
  for(const [i,{request:q, reply:r}] of seen.calls.entries()){
    if(q.op!=='read'||q.entityId||q.entityIds||q.previewLease||q.pencil||q.boxDraft||q.creationDraft||!r.ok||!Array.isArray(r.result?.views)||
      q.documentId!==r.documentId||(documentId&&r.documentId!==documentId))continue;
    if(!history.has(r.documentId))history.set(r.documentId,new Map());
    const doc=history.get(r.documentId);
    let frame=r.result;
    if('baseRevision' in frame){
      const base=doc.get(frame.baseRevision);
      if(!base||!Array.isArray(frame.removedEntityIds))continue;
      const byId=new Map(base.views.map(row=>[row.entityId,row]));
      for(const id of frame.removedEntityIds)byId.delete(id);
      for(const row of frame.views)byId.set(row.entityId,row);
      const {baseRevision,removedEntityIds,...result}=frame;
      frame={...base,...result,views:[...byId.values()].sort(order)};
      if(frame.documentGraph===null)delete frame.documentGraph;
    }
    doc.set(r.revision,frame);
    if(i>=from&&(revision===undefined||r.revision===revision))current=frame;
  }
  return current;
};
seen.gridVisible = () => {
  let count=0, sampled=false;
  for(const [scene,{canvas}] of seen.frames) {
    if(!canvas.isConnected) continue;
    sampled=true;
    scene.traverseVisible(o=>{if(o.geometry?.getAttribute('stripSide')) count++;});
  }
  return sampled ? count>0 : null;
};
seen.projectWorld = xyz => {
  for(const [scene,{canvas,camera,vp}] of seen.frames) {
    if(!canvas.isConnected) continue;
    let body=false;
    scene.traverseVisible(o=>{if(o.isMesh && o.parent?.matrixAutoUpdate===false &&
      o.parent.children.some(c=>c.isLineSegments) && o.geometry.index?.count===36) body=true;});
    if(!body)continue;
    const p=camera.position.clone().set(...xyz).project(camera),r=canvas.getBoundingClientRect();
    return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,
            r.top+r.height-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height];
  }
};
seen.geom = () => {
  for(const [scene,{camera,canvas,vp}] of seen.frames) {
    let box=null, move=null, ball=null, lines=0; const transform=[];
    scene.traverseVisible(o=>{
      if(o.geometry?.getAttribute('stripSide')) lines++;
      if(o.name==='RhinoGumball') ball=o;
      if(['rotate','scale'].includes(o.userData?.rhinoHandle?.kind))transform.push(o);
      if(o.userData?.rhinoHandle?.kind==='move' && o.userData.rhinoHandle.axisIndex===0) move=o;
      if(o.isMesh && o.parent?.matrixAutoUpdate===false &&
        o.parent.children.some(c=>c.isLineSegments) && o.geometry.index?.count===36) box=o;
    });
    const r=canvas.getBoundingClientRect(); if(!r.width||!r.height) continue;
    const project = p => { const n=p.clone().project(camera);
      return [r.left+(vp.x+(n.x+1)*vp.w/2)*r.width/canvas.width,
              r.top+r.height-(vp.y+(n.y+1)*vp.h/2)*r.height/canvas.height,n.z]; };
    if(!box) continue;
    seen.box=box;
    const geo=box.geometry, verts=geo.getAttribute('position');
    const points=Array.from({length:verts.count},(_,i)=>
      box.localToWorld(box.position.clone().fromBufferAttribute(verts,i)));
    const tris=Array.from({length:12},(_,i)=>project(
      points[geo.index.getX(i*3)].clone().add(points[geo.index.getX(i*3+1)]).add(points[geo.index.getX(i*3+2)]).multiplyScalar(1/3)));
    tris.sort((a,b)=>a[2]-b[2]);
    const pix=points.map(project), xs=pix.map(p=>p[0]), ys=pix.map(p=>p[1]);
    const closest=pix.reduce((idx,p,i)=>p[2]<pix[idx][2]?i:idx,0);
    return { origin:box.parent.getWorldPosition(box.position.clone()).toArray(), hit:tris[0].slice(0,2), corner:pix[closest].slice(0,2), cornerWorld:points[closest].toArray(),
      rect:[Math.min(...xs),Math.min(...ys),Math.max(...xs),Math.max(...ys)],
      canvas:[r.left,r.top,r.right,r.bottom], color:box.material.color.getHex(),
      handles:transform.map(o=>{const h=o.userData.rhinoHandle;
        const world=t=>{const v=o.position.clone();return o.localToWorld(h.kind==='rotate'
          ?v.set(.66*Math.cos(t),.66*Math.sin(t),0):v.set(0,0,0));};
        return [h.kind,h.axisIndex,[.65,.8,1].map(t=>[project(world(t)),project(world(t+.7))])];}),
      grid:lines, move:move&&ball?[project(move.getWorldPosition(move.position.clone())).slice(0,2),
        project(ball.getWorldPosition(ball.position.clone())).slice(0,2)]:null };
  }
};
"""

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("url")
    p.add_argument("cases", nargs="*", default=["cold-arm", "grid", "lifecycle", "selection", "marquee", "gumball", "snap", "delete"])
    p.add_argument("--timeout", type=int, default=45000)
    p.add_argument("--renderer", choices=["system","swiftshader"], default=os.getenv("TOMO_PROOF_RENDERER","swiftshader"),
        help="Default is reproducible software rendering. Use --renderer system --headful on a hardware GPU; never equate their timings.")
    p.add_argument("--headful",action="store_true",help="Use the visible browser window on a hardware-GPU workstation")
    p.add_argument("--highlight-budget-ms", type=float, default=16.0, help="Pointer-up to first highlighted draw submission; do not claim GPU presentation latency")
    p.add_argument("--artifacts", help="Optional directory for rendered screenshots and received command summaries")
    args = p.parse_args()
    expect.set_options(timeout=args.timeout)
    supported = {"advanced-gate", "cold-arm", "grid", "lifecycle", "selection", "marquee", "gumball", "snap", "delete", "latency", "gumball-scale-rotate"}
    if set(args.cases)-supported or urlsplit(args.url).hostname not in {"127.0.0.1","localhost","::1"}:
        p.error("Use a loopback URL and one or more supported test cases.")
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),headless=not args.headful,
            args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] if args.renderer=="swiftshader" else [])
        print(f"Chromium {browser.version}, renderer request={args.renderer}, viewport=1400x900",flush=True)
        ctx = browser.new_context(viewport={"width":1400,"height":900}, locale="en-US", accept_downloads=True)
        parsed=urlsplit(args.url)
        ctx.route(re.compile(r"^https?://(?!"+re.escape(parsed.netloc)+r"(?:/|$))"),lambda route:route.abort())
        ctx.add_init_script(OBSERVE)
        page = ctx.new_page()
        errors, wasm = [], []
        page.on("pageerror", lambda e: errors.append(str(e)))
        ctx.on("response", lambda resp: wasm.append(resp.url) if resp.ok and re.search(r'/prism_bg-[^/]+\.wasm$',resp.url) else None)
        accepted = []
        def dialog(d):
            if d.type == "confirm" and re.search(r'blank project|新建空白工程',d.message,re.I):
                accepted.append(d.message); d.accept()
            else:
                errors.append("Unexpected dialog: "+d.message); d.dismiss()
        page.on("dialog", dialog)
        page.set_default_timeout(args.timeout)
        cmd=page.locator(".command-bar__input")
        def run(v):
            if cmd.evaluate("el=>el.readOnly"):
                # Exercise the production Windows paste handler, without writing
                # to the computer's clipboard or editing the readonly DOM value.
                cmd.focus()
                cmd.evaluate("""(el,text)=>{
                  el.select();
                  const payload=new DataTransfer();
                  payload.setData("text/plain",text);
                  el.dispatchEvent(new ClipboardEvent("paste",{
                    clipboardData:payload,bubbles:true,cancelable:true,
                  }));
                }""",v)
                expect(cmd).to_have_value(v)
            else:
                cmd.fill(v)
            cmd.press("Enter")
        def until(js,arg=None): return page.wait_for_function(js,arg=arg,timeout=args.timeout)
        def state(): return page.evaluate("proof.geom()")
        def evidence(name):
            if not args.artifacts: return
            dest=Path(args.artifacts); dest.mkdir(parents=True,exist_ok=True)
            page.screenshot(path=str(dest/(name+".png")))
            rec=page.evaluate("proof.calls.map(c=>[c.request.op,c.request.command?.type,c.reply.ok,c.reply.revision])")
            (dest/(name+".json")).write_text(json.dumps(rec,indent=2)+"\n",encoding="utf-8")
        def start_box():
            if cmd.evaluate("el=>el.readOnly"):
                page.get_by_role("button",name="Box",exact=True).click()
            else:
                run("Box")
        def box(n):
            if cmd.evaluate("el=>el.readOnly") and "gumball-scale-rotate" not in args.cases:
                # Windows may intentionally expose a readonly command field.
                # Use real CAD toolbar and viewport input for the cold fixture.
                # The supported scale proof uses explicit integral dimensions.
                start_box()
                canvas=page.locator(".viewport3d canvas").first
                r=canvas.bounding_box()
                assert r
                prompt=page.locator(".command-bar__prompt-text").first
                for x,y,label in [(.43,.56,"First corner"),(.56,.64,"Other corner"),(.56,.48,"Height")]:
                    expect(prompt).to_contain_text(label)
                    page.mouse.click(r['x']+x*r['width'],r['y']+y*r['height'])
            else:
                run("Box Width=12m Depth=9m Height=6m")
            until("n=>proof.calls.filter(c=>c.request.command?.type==='box' && c.reply.ok).length>=n",n)
            until("()=>!!proof.geom()")
        def save():
            with page.expect_download() as download: run("Save File=exact-wave1.tomo3d.json")
            with open(download.value.path(),encoding="utf-8") as f: data=json.load(f)
            assert data["schemaVersion"]=="tomo3d.project.kernel-session/2"
            return data
        card=page.get_by_test_id("exact-v2-selection-card")
        def select():
            g=state(); page.mouse.click(*g["hit"])
            expect(card).to_be_visible()
            expect(card.locator('strong')).to_have_text(re.compile(r'Body|实体'))
        def esc(): page.keyboard.press("Escape")
        def drag(a,b):
            page.mouse.move(*a); page.mouse.down()
            try: page.mouse.move(*b,steps=10)
            finally: page.mouse.up()
        try:
            if "cold-arm" in args.cases:
                # First-click responsiveness is causal: the user can pick before a
                # deliberately withheld *real* WASM response, not merely within a flaky timeout.
                held=[]
                ctx.route(re.compile(r'/prism_bg-[^/]+\.wasm$'),lambda route:held.append(route))
                page.goto(args.url,wait_until="domcontentloaded"); cmd.wait_for()
                canvas=page.locator(".viewport3d canvas").first
                canvas.wait_for()
                start_box()
                prompt=page.locator(".command-bar__prompt-text").first
                expect(prompt).to_be_visible(timeout=5000)
                first=prompt.inner_text()
                bb=canvas.bounding_box()
                assert bb
                page.mouse.click(bb['x']+bb['width']*.55,bb['y']+bb['height']*.55)
                expect(prompt).not_to_have_text(first)
                assert held and not wasm, "First pick was not exercised during cold kernel initialization"
                for route in held: route.continue_()
                ctx.unroute(re.compile(r'/prism_bg-[^/]+\.wasm$'))
                esc()
                print("PASS first Box pick advanced the prompt before real WASM was released",flush=True)
            page.goto(args.url,wait_until="domcontentloaded"); cmd.wait_for(); page.locator(".viewport3d canvas").first.wait_for()
            renderer_name=page.locator(".viewport3d canvas").first.evaluate("""canvas=>{const gl=canvas.getContext('webgl2');if(!gl)return null;const d=gl.getExtension('WEBGL_debug_renderer_info');return d?gl.getParameter(d.UNMASKED_RENDERER_WEBGL):gl.getParameter(gl.RENDERER);}""")
            print("App and viewport mounted; WebGL renderer:",renderer_name,flush=True)
            if "advanced-gate" in args.cases:
                # The real eligible-but-empty workbench exposes tools without
                # inventing an editable model. Exercise both command entry points.
                last = page.locator(".command-bar__log-text").last
                solid = page.get_by_role("tab", name="Solid", exact=True)
                solid.click()
                page.get_by_role("button", name="DoorwayDifference", exact=True).click()
                expect(last).to_have_text("DoorwayDifference: Create an exact solid or open an exact model first. Nothing changed.")
                run("_Make2DSVG")
                expect(last).to_have_text("Make2DSVG: Create an exact solid or open an exact model first. Nothing changed.")
                assert not page.evaluate("proof.calls.some(c=>c.request.op==='execute'||c.request.op==='export_exact')")
                print("PASS blank Rhino ribbon and command line give the model prerequisite without authoring or exporting",flush=True)
            if "grid" in args.cases:
                canvas=page.locator(".viewport3d canvas").first
                for attempt in range(3):
                    if attempt: page.reload(); cmd.wait_for(); canvas.wait_for()
                    # Compare actual raster data with the live Grid Off control.
                    until("()=>proof.gridVisible()===true")
                    before=Image.open(io.BytesIO(canvas.screenshot())).convert("RGB")
                    run("Grid")
                    expect(page.locator(".command-bar__log-text").last).to_have_text("Grid: OFF.")
                    page.evaluate("new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(ok)))")
                    after=Image.open(io.BytesIO(canvas.screenshot())).convert("RGB")
                    w,h=before.size
                    changed=ImageChops.difference(before,after).convert("L").point(lambda p:255 if p>3 else 0)
                    zones=[changed.crop((w*x//4,h*y//4,w*(x+1)//4,h*(y+1)//4)).histogram()[-1] for x in range(4) for y in range(4)]
                    assert sum(n>10 for n in zones)>=4, "Grid did not affect viewport pixels across multiple regions"
                    run("Grid")
                    expect(page.locator(".command-bar__log-text").last).to_have_text("Grid: ON.")
                    page.evaluate("new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(ok)))")
                    restored=Image.open(io.BytesIO(canvas.screenshot())).convert("RGB")
                    mismatch=ImageChops.difference(before,restored).convert("L").point(lambda p:255 if p>3 else 0)
                    unrestored=ImageChops.multiply(changed,mismatch).histogram()[-1]
                    assert unrestored < sum(zones)*.3, "Grid On did not restore the rasterized lines"
                    print(f"PASS reload {attempt+1}: {sum(zones)} visible grid pixels differ from Grid Off",flush=True)
            if not (set(args.cases)-{"cold-arm","grid"}):
                assert not errors,errors
                return
            box(1)
            assert wasm, "No successful production WASM asset response"
            if "advanced-gate" in args.cases:
                solid.click()
                page.get_by_role("button", name="FilletEdgeChain", exact=True).click()
                expect(cmd).to_have_value("FilletEdgeChain ")
                cmd.press("Escape")
                page.get_by_role("button", name="DoorwayDifference", exact=True).click()
                expect(last).to_have_text(re.compile(r"DoorwayDifference: Click the wall.*\(0\)$"))
                esc()
                expect(last).to_have_text(re.compile(r"DoorwayDifference: .*cancel",re.I))
                assert page.evaluate("proof.calls.filter(c=>c.request.op==='execute').every(c=>c.request.command?.type==='box')")
                print("PASS committed real Box enables dimensions and starts cancellable ordered body picks",flush=True)
            if "lifecycle" in args.cases:
                first=save()
                run("New")
                until("()=>!proof.geom()")
                box(2)
                second=save()
                calls=page.evaluate("proof.calls.filter(c=>c.request.command?.type==='box' && c.reply.ok).map(c=>[c.request.documentId,c.request.command.id])")
                assert len(accepted)==1 and len(calls)==2 and calls[0][0]!=calls[1][0] and calls[0][1]!=calls[1][1]
                assert first["kernelRevision"]==second["kernelRevision"]==1
                print("PASS Box → New → Box: two distinct Rust sessions; both projects save at revision 1",flush=True)
            if set(args.cases)&{"selection","marquee","gumball","delete","latency","gumball-scale-rotate"}:
                rail=page.locator(".right-rail")
                if rail.is_visible():
                    rail.get_by_role("button",name=re.compile(r"Open Properties|打开属性|开启属性",re.I)).click()
                expect(page.locator(".right-dock")).to_be_visible()
                page.evaluate("new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(ok)))")
            if "latency" in args.cases:
                samples=[]; original=state()["color"]
                intervals=page.evaluate("""new Promise(resolve=>{
                  const times=[]; const tick=ts=>{times.push(ts);if(times.length===20)resolve(times.slice(1).map((t,i)=>t-times[i]));else requestAnimationFrame(tick);};requestAnimationFrame(tick);
                })""")
                print("Baseline idle rAF ms:",json.dumps(intervals),flush=True)
                print("Prior actual viewport draws ms:",page.evaluate("proof.renderMs.slice(-20)"),flush=True)
                for i in range(4):
                    page.evaluate("proof.armSelectionTimer()"); select()
                    until("()=>Number.isFinite(proof.selectionSample.ms)")
                    sample=page.evaluate("proof.selectionSample"); samples.append(sample)
                    print(f"Sample {i+1} ms: material assigned={sample.get('swap')}, first highlighted render start={sample.get('pre')}, submission={sample['ms']}, programs={sample.get('programsBefore')}→{sample.get('programsAfter')}",flush=True)
                    until("()=>Number.isFinite(proof.selectionSample.gizmoMs)")  # A real draw must submit the gizmo.
                    gizmo_ms=page.evaluate("proof.selectionSample.gizmoMs")
                    print(f"Gumball {i+1} ms: actual draw submission={gizmo_ms:.2f}; included in highlight={sample.get('gizmoIncluded')}",flush=True)
                    if i==0:
                        assert sample.get("gizmoIncluded") is False,"The cold highlighted frame also drew the Gumball"
                        assert gizmo_ms>=sample["ms"],"The first Gumball preceded the highlighted frame"
                    if i%2==0:
                        page.evaluate("proof.armSelectionTimer('keydown')")
                        esc()
                    else:
                        x,y,_,_=state()["canvas"]
                        page.evaluate("proof.armSelectionTimer()")
                        page.mouse.click(x+25,y+55)
                    expect(card).to_have_count(0)
                    until("orig=>proof.geom().color===orig",original)
                    until("()=>Number.isFinite(proof.selectionSample.ms)")
                    sample=page.evaluate("proof.selectionSample"); samples.append(sample)
                    print(f"Clear {i+1} ms: material assigned={sample.get('swap')}, first restored render start={sample.get('pre')}, submission={sample['ms']}, programs={sample.get('programsBefore')}→{sample.get('programsAfter')}",flush=True)
                assert all(s["ms"]<args.highlight_budget_ms for s in samples), f"Highlight or clear submission exceeded {args.highlight_budget_ms}ms"
            if "selection" in args.cases:
                g=state(); original=g["color"]
                page.evaluate("proof.armSelectionTimer()"); select()
                until("()=>Number.isFinite(proof.selectionSample.ms)")
                ms=page.evaluate("proof.selectionSample.ms")
                assert state()["color"]==0xffd43b
                print(f"Measured pointerup → first submitted highlighted frame: {ms:.2f} ms",flush=True)
                x,y,_,_=state()["canvas"]
                for mod in ["Shift","Control"]:
                    page.keyboard.down(mod)
                    try: page.mouse.click(x+25,y+55)
                    finally: page.keyboard.up(mod)
                    expect(card).to_be_visible()
                    assert state()["color"]==0xffd43b
                evidence("selected-body")
                esc(); expect(card).to_have_count(0)
                until("orig=>proof.geom().color===orig",original)
                select(); x,y,_,_=state()["canvas"]; page.mouse.click(x+25,y+55)
                expect(card).to_have_count(0); until("orig=>proof.geom().color===orig",original)
                print("PASS body selection and highlight, modifier preservation, Esc and unmodified blank clear",flush=True)
                assert ms<args.highlight_budget_ms, f"Highlight draw submission {ms:.2f}ms exceeded {args.highlight_budget_ms:.2f}ms budget on this renderer"
            if "marquee" in args.cases:
                esc(); x0,y0,x1,y1=state()["rect"]
                drag([x0-9,y0-9],[x1+9,y1+9]); expect(card).to_be_visible()
                esc(); expect(card).to_have_count(0)
                drag([x0-9,y0-9],[(x0+x1)/2,y1+9]); expect(card).to_have_count(0)
                drag([x1+9,y0-9],[(x0+x1)/2,y1+9]); expect(card).to_be_visible()
                print("PASS left-to-right window rejects partial coverage; right-to-left crossing accepts it",flush=True)
            if "gumball" in args.cases:
                before=save(); prior_origin=state()["origin"]
                def hold_arrow():
                    esc(); select()
                    toggle=page.get_by_role("button",name="Gumball",exact=True)
                    if toggle.count() and toggle.first.get_attribute("aria-pressed")=="false": toggle.first.click()
                    until("()=>!!proof.geom()?.move")
                    handle,center=state()["move"]
                    vx,vy=handle[0]-center[0],handle[1]-center[1]
                    # Use the long outer part of the translation shaft, away from the planar and origin handles.
                    handle=[center[0]+vx*1.22,center[1]+vy*1.22]
                    print("Arrow screen geometry",handle,center,flush=True)
                    peek="()=>Array.from(document.querySelectorAll('.viewport3d, .viewport3d *')).map(el=>el.style.cursor).filter(Boolean)"
                    page.mouse.move(*handle)
                    print("Hover cursor",page.evaluate(peek),flush=True)
                    page.mouse.down()
                    print("Press cursor",page.evaluate(peek),flush=True)
                    assert "grabbing" in page.evaluate(peek),"Physical pointer did not grab the visible Gumball shaft"
                    dest=[handle[0]+vx*1.4,handle[1]+vy*1.4]
                    page.mouse.move(*dest,steps=10)
                hold_arrow(); esc(); page.mouse.up()
                assert save()["kernelCheckpoint"]==before["kernelCheckpoint"], "Esc committed the drag"
                print("PASS grabbed arrow + Escape: exact checkpoint unchanged",flush=True)
                hold_arrow(); page.mouse.up()
                until("r=>proof.calls.some(c=>c.request.op==='execute'&&c.request.command?.type==='move'&&c.reply.ok&&c.reply.revision>r)",before["kernelRevision"])
                after=save(); assert after["kernelRevision"]==before["kernelRevision"]+1
                until("origin=>proof.geom()?.origin.some((x,i)=>Math.abs(x-origin[i])>1e-8)",prior_origin)
                displacement=page.evaluate("proof.calls.filter(c=>c.request.command?.type==='move' && c.reply.ok).at(-1).request.command.world_displacement")
                actual=state()["origin"]
                for i,axis in enumerate("xyz"): assert abs(actual[i]-prior_origin[i]-displacement[axis])<1e-6
                print("PASS Gumball drag commits once in Rust and persists its world displacement",flush=True)
            if "gumball-scale-rotate" in args.cases:
                before=save()
                peek="()=>Array.from(document.querySelectorAll('.viewport3d, .viewport3d *')).map(el=>el.style.cursor).filter(Boolean)"
                def hold(kind):
                    esc(); select()
                    toggle=page.get_by_role("button",name="Gumball",exact=True)
                    if toggle.count() and toggle.first.get_attribute("aria-pressed")=="false": toggle.first.click()
                    until("k=>proof.geom()?.handles.some(h=>h[0]===k)",kind)
                    g=state()
                    center=g["move"][1] if g.get("move") else [(g["rect"][0]+g["rect"][2])/2,(g["rect"][1]+g["rect"][3])/2]
                    options=[x for x in g["handles"] if x[0]==kind]
                    options.sort(key=lambda x:(x[1]!=2,))
                    for _,axis,pairs in options:
                        for src,dst in (pairs if kind=="rotate" else [pairs[0]]):
                            x,y=src[:2]
                            page.mouse.move(x,y)
                            if "grab" not in page.evaluate(peek):continue
                            page.mouse.down()
                            if "grabbing" not in page.evaluate(peek):page.mouse.up();continue
                            dest=dst[:2] if kind=="rotate" else [x+(x-center[0])*.75,y+(y-center[1])*.75]
                            print("Gesture",kind,axis,src[:2],dest,flush=True)
                            page.mouse.move(*dest,steps=10)
                            factor=None
                            if kind=="scale":
                                preview=page.get_by_test_id("exact-gumball-scale-preview")
                                expect(preview).to_be_visible()
                                factor=float(preview.inner_text().rsplit("×",1)[1])
                                assert factor*1024==round(factor*1024),factor
                            page.mouse.up()
                            return axis,factor
                    raise AssertionError("Cannot grab real "+kind+" handle")
                for kind,op in [("scale","scale_3d"),("rotate","rotate")]:
                    axis,factor=hold(kind)
                    until("""([op,r])=>proof.calls.some(c=>c.request.op==='execute'&&c.request.command?.type===op&&c.reply.ok&&c.reply.revision===r+1)""",[op,before["kernelRevision"]])
                    after=save()
                    rows=page.evaluate("""r=>proof.calls.filter(c=>c.request.op==='execute'&&c.reply.ok&&c.reply.revision>r).map(c=>[c.request.command,c.reply.revision])""",before["kernelRevision"])
                    assert len(rows)==1 and rows[0][0]["type"]==op and after["kernelRevision"]==before["kernelRevision"]+1 and after["kernelCheckpoint"]!=before["kernelCheckpoint"], (rows,after["kernelRevision"])
                    if kind=="scale":
                        assert rows[0][0]["factors"]["xyz"[axis]]==factor,(rows,factor)
                    print("PASS physical",kind,"single Rust receipt",json.dumps(rows[0]),flush=True)
                    before=after
            if "snap" in args.cases:
                esc(); g=state(); c=g["corner"]; run("Line")
                expect(page.locator(".command-bar__prompt-text").first).to_be_visible()
                page.mouse.move(c[0]+1,c[1]+1)
                marker=page.locator(".viewport3d [aria-hidden] span").filter(has_text=re.compile(r'^(End|端点)$',re.I))
                expect(marker.first).to_be_visible()
                page.mouse.click(c[0]+1,c[1]+1)
                x,y,_,_=g["canvas"]; page.mouse.click(x+120,y+150)
                until("()=>proof.calls.some(c=>c.request.command?.type==='line' && c.reply.ok)")
                start=page.evaluate("proof.calls.filter(c=>c.request.command?.type==='line' && c.reply.ok).at(-1).request.command.start")
                assert all(abs(start[k]-g["cornerWorld"][i])<1e-7 for i,k in enumerate("xyz")), (start,g["cornerWorld"])
                print("PASS actual exact line start equals snapped Box vertex in all three world coordinates",flush=True)
            if "delete" in args.cases:
                esc()
                # A preceding Gumball move may put the body in front of the original
                # fixture. Aim at a visible part of the canvas outside its projected bounds.
                curve_x=page.evaluate("""()=>{const g=proof.geom(),[l,t,r,b]=g.rect,[cl,ct,cr,cb]=g.canvas;
                  return [14,-14,28,-28,42,-42].find(x=>{const p=proof.projectWorld([x,4,0]);
                    return p && p[0]>cl+12 && p[0]<cr-12 && p[1]>ct+12 && p[1]<cb-12 &&
                      (p[0]<l-12 || p[0]>r+12 || p[1]<t-12 || p[1]>b+12);});}""")
                assert curve_x is not None,"No unobstructed exact curve fixture in this view"
                mark=page.evaluate("proof.calls.length")
                run(f"Line From={curve_x}m,0m,0m To={curve_x}m,8m,0m")
                # The snap case may already have created another line. Only a new execute
                # receipt and the read at its revision can identify this curve.
                receipt=until("""mark=>{const hit=proof.calls.slice(mark).find(c=>c.request.command?.type==='line' && c.reply.ok);
                  if(!hit)return false;const {id,start,end}=hit.request.command;
                  return proof.calls.some(r=>r.request.op==='read' && r.reply.ok &&
                    r.reply.documentId===hit.reply.documentId && r.reply.revision===hit.reply.revision &&
                    r.reply.result?.views?.some(v=>v.entityId===id)) && {id,start,end};}""",mark).json_value()
                line=receipt["id"]
                # Wait for a real default-framebuffer draw of the line with the acknowledged
                # world endpoints. A Worker read alone does not mean it is pickable on screen.
                until("""({start,end})=>{if(proof.deleteLine?.drawn)return true;
                  for(const [scene,{canvas}] of proof.frames){if(!canvas.isConnected)continue;
                    scene.traverseVisible(wire=>{const pos=wire.geometry?.getAttribute('position');
                      if(proof.deleteLine || !wire.isLineSegments || pos?.count!==2)return;
                      const world=i=>wire.localToWorld(wire.position.clone().fromBufferAttribute(pos,i));
                      const same=(p,q)=>Math.hypot(p.x-q.x,p.y-q.y,p.z-q.z)<1e-7;
                      const a=world(0),b=world(1);
                      if(!((same(a,start)&&same(b,end))||(same(a,end)&&same(b,start))))return;
                      const witness=proof.deleteLine={wire,resting:wire.material,drawn:false};
                      const prev=wire.onAfterRender;
                      wire.onAfterRender=function(renderer,s,camera,...args){prev.call(this,renderer,s,camera,...args);
                        if(renderer.getRenderTarget()===null && renderer.domElement===canvas && camera.isPerspectiveCamera){
                          witness.drawn=true;wire.onAfterRender=prev;}};
                    });
                  }return false;}""",receipt)
                midpoint=[(receipt["start"][axis]+receipt["end"][axis])/2 for axis in "xyz"]
                linepoint=page.evaluate("p=>proof.projectWorld(p)",midpoint)
                assert linepoint and all(isinstance(n,(float,int)) and abs(n)<1e5 for n in linepoint),linepoint
                page.mouse.click(*linepoint)
                until("()=>proof.deleteLine.wire.material!==proof.deleteLine.resting")
                page.keyboard.press("Backspace")
                until("id=>proof.calls.some(c=>c.request.command?.type==='remove' && c.request.command.entity===id && c.reply.ok)",line)
                select(); body=card.locator("code").first.inner_text()
                page.keyboard.press("Delete")
                until("id=>proof.calls.some(c=>c.request.command?.type==='remove' && c.request.command.entity===id && c.reply.ok)",body)
                until("()=>!proof.geom()")
                print(f"PASS clicked exact curve {line} Backspace and selected exact body {body} Delete: both Rust IDs removed",flush=True)
            assert not errors,errors
            evidence("passed-"+"-".join(args.cases))
        except Exception:
            print("Page errors:",errors,file=sys.stderr)
            try:
                print("Recent command log:",page.locator(".command-bar__log-text").all_text_contents()[-10:],file=sys.stderr)
                print("Worker receipts:",page.evaluate("proof.calls.slice(-8).map(c=>[c.request.op,c.request.command?.type,c.reply.ok,c.reply.revision,c.reply.error])"),file=sys.stderr)
                print("Viewport projection:",state(),file=sys.stderr)
                evidence("failed-"+"-".join(args.cases))
            except Exception as diag_error:
                print("Diagnostics unavailable:",diag_error,file=sys.stderr)
            raise
        finally:
            ctx.close(); browser.close()

if __name__=="__main__": main()
