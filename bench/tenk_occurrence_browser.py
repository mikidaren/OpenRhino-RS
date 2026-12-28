#!/usr/bin/env python3
"""Real production Chromium occurrence benchmark; no injected edits or selection.

First generate immutable seeds with tenk_occurrence_fixture.mjs using the
production kernel *after* P0-3. Test the same seeds against a P0-3/P1 baseline
(before occurrence renderer changes) and a P2 candidate dist. Fresh Chromium
SwiftShader processes, actual file picker, physical mouse/command/layer UI.
The observer only records actual Three draws/raycasts and native worker
request/receipt summaries; it does not make model commands or change picks.

  CHROMIUM_PATH=/path/to/chromium python bench/tenk_occurrence_browser.py \
    --fixture-dir /tmp/tenk-seeds --dist /tmp/baseline-dist \
    --build-ref BASE_SHA --mode baseline --out /tmp/tenk-baseline
  CHROMIUM_PATH=/path/to/chromium python bench/tenk_occurrence_browser.py \
    --fixture-dir /tmp/tenk-seeds --dist /tmp/candidate-dist \
    --build-ref CANDIDATE_SHA --mode candidate --out /tmp/tenk-candidate
"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import runpy
import shutil
import time
from playwright.sync_api import expect, sync_playwright

BASE=runpy.run_path(str(Path(__file__).with_name("b4_browser.py")))
Workbench=BASE["Workbench"]
now=BASE["now"]
sha=BASE["sha"]
percentile=BASE["percentile"]
OBSERVE=r"""
const tenk=window.tenk={frames:null,pick:null,reads:[],quantities:[]};
const ids=new WeakMap();let nextId=0;
const id=o=>{if(!o)return null;if(!ids.has(o))ids.set(o,++nextId);return ids.get(o);};
const root=()=>b4.frame?.scene.getObjectByName("Exact native block instances");
const meshes=()=>{
  const list=[];root()?.traverse(o=>{if(o.isMesh&&(!o.isInstancedMesh||o.count))list.push(o);});return list;
};
const wires=()=>{
  const list=[];root()?.traverse(o=>{if(o.isLineSegments&&o.geometry?.drawRange.count!==0)list.push(o);});return list;
};
tenk.snapshot=()=>{
  const r=root(),ss=meshes(),ww=wires();let objectCount=0;r?.traverse(()=>objectCount++);
  return {rootId:r?.uuid??null,residentLeaves:ss.reduce((n,o)=>n+(o.isInstancedMesh?o.count:1),0),
    objectCount,meshNodes:ss.length,wireNodes:ww.length,
    surfaces:ss.map(o=>({id:o.uuid,geometry:o.geometry.uuid,instanceBuffer:id(o.instanceMatrix),count:o.isInstancedMesh?o.count:1})),
    wires:ww.map(o=>({id:o.uuid,geometry:o.geometry.uuid,positionBuffer:id(o.geometry.getAttribute("position"))}))};
};
tenk.loose=()=>{
  const list=[],r=root();b4.frame?.scene.traverse(o=>{
    if(!o.isMesh||o.isInstancedMesh||!o.geometry?.index||!o.parent||o.parent.matrixAutoUpdate!==false||!o.parent.children.some(c=>c.isLineSegments))return;
    for(let p=o.parent;p;p=p.parent)if(p===r)return;
    list.push({id:o.uuid,geometry:o.geometry.uuid,origin:o.matrixWorld.elements.slice(12,15)});
  });return list;
};
tenk.pose=()=>{const p=b4.pose();return p?{...p,zoom:b4.frame.camera.zoom}:null;};
tenk.armFrame=()=>tenk.frames={start:performance.now(),done:null};
tenk.armPick=()=>{
  const rows=[],callbacks=[];
  for(const o of meshes()){
    const prev=o.raycast;callbacks.push([o,prev]);
    o.raycast=function(ray,hits){
      const start=hits.length,result=prev.call(this,ray,hits);
      for(const h of hits.slice(start)){
        const m=o.matrixWorld.clone();
        if(o.isInstancedMesh&&h.instanceId!==undefined){o.getMatrixAt(h.instanceId,m);m.premultiply(o.matrixWorld);}
        rows.push({object:o.uuid,slot:h.instanceId??null,origin:m.elements.slice(12,15),point:h.point.toArray(),distance:h.distance,faceIndex:h.faceIndex??null});
      }
      return result;
    };
  }
  tenk.pick={rows,callbacks};
};
tenk.finishPick=()=>{const p=tenk.pick;if(!p)return [];for(const [o,prev] of p.callbacks)o.raycast=prev;tenk.pick=null;return p.rows;};
const seenTenK=new WeakSet();
window.__THREE_DEVTOOLS__.addEventListener("observe",e=>{
  const renderer=e.detail;if(!renderer.isWebGLRenderer||seenTenK.has(renderer))return;seenTenK.add(renderer);
  const original=renderer.render.bind(renderer);
  renderer.render=(scene,camera)=>{
    const arm=tenk.frames;
    if(!arm||arm.done||renderer.getRenderTarget()!==null||!scene.isScene||!renderer.domElement.closest(".viewport3d"))return original(scene,camera);
    const native=scene.getObjectByName("Exact native block instances"),callbacks=[],drawn=new Map();
    if(native)native.traverse(o=>{
      if(!o.isMesh)return;
      const before=o.onAfterRender;callbacks.push([o,before]);
      o.onAfterRender=function(...args){drawn.set(o.uuid,o.isInstancedMesh?o.count:1);return before?.apply(this,args);};
    });
    let result;try{result=original(scene,camera);}finally{for(const [o,before] of callbacks)o.onAfterRender=before;}
    if(native)arm.done={at:performance.now(),submittedLeaves:[...drawn.values()].reduce((a,b)=>a+b,0),submittedMeshNodes:drawn.size,
      rendererDrawCalls:renderer.info.render.calls,rendererTriangles:renderer.info.render.triangles,rendererLines:renderer.info.render.lines,...tenk.snapshot()};
    return result;
  };
});
const sendTenK=Worker.prototype.postMessage,seenWorkerTenK=new WeakMap();
Worker.prototype.postMessage=function(msg,...rest){
  let pending=seenWorkerTenK.get(this);
  if(!pending){
    pending=new Map();seenWorkerTenK.set(this,pending);
    this.addEventListener("message",({data})=>{
      const q=pending.get(data?.id);if(!q)return;pending.delete(data.id);
      if(typeof data.output!=="string")return;
      try{
        const reply=JSON.parse(data.output),r=reply.result??{},g=r.documentGraph,patch=r.documentGraphPatch;
        if(q.op==="read")tenk.reads.push({revision:reply.revision,ok:reply.ok,looseViews:r.views?.length,graphStatus:g?.status,instances:g?.instances?.length,definitions:g?.definitions?.length,definitionViews:g?.definitionViews?.length,patchVersion:patch?.version,patchInstances:patch?.instances?.length,patchLayers:patch?.layers?.length,bytes:data.output.length});
        if(q.op==="inspect_mass_properties")tenk.quantities.push({requestTargets:q.targets,ok:reply.ok,revision:reply.revision,rootCount:r.report?.rootCount,leafCount:r.report?.leafCount});
      }catch{}
    });
  }
  if(typeof msg?.input==="string")try{
    const q=JSON.parse(msg.input);
    if(q.protocolVersion===2&&["read","inspect_mass_properties"].includes(q.op))
      pending.set(msg.id,{op:q.op,targets:q.scope?.targets??null});
  }catch{}
  return sendTenK.call(this,msg,...rest);
};
"""
# B4 Workbench installs OBSERVE before navigation; extend (not replace) it.
Workbench.__init__.__globals__["OBSERVE"]=BASE["OBSERVE"]+"\n"+OBSERVE

def capture(w):
    w.page.evaluate("()=>tenk.armFrame()")
    # Explicit fit gesture triggers a fresh visible Perspective paint.
    w.issue("ZoomExtents")
    return w.wait("()=>tenk.frames.done||false")

def load(w,path,count,mode):
    mark=w.mark();start=now()
    w.page.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
    stage=w.receipt(mark,"stage_open")
    expect(w.page.locator(".command-bar__log-text").filter(has_text=path.name)).to_be_visible(timeout=120000)
    read=w.receipt(mark,"read",stage["revision"])
    graph=w.wait("r=>tenk.reads.find(x=>x.revision===r&&x.graphStatus==='ready')||false",stage["revision"])
    assert graph["instances"]==count and graph["definitionViews"]==4 and graph["looseViews"]==2,graph
    w.fit();draw=capture(w)
    assert draw["residentLeaves"]>0,draw
    if mode=="candidate":
        assert draw["residentLeaves"]==count,draw
        assert draw["meshNodes"]<=4 and draw["wireNodes"]<=4,draw
        assert draw["submittedLeaves"]==count,draw
    return {"wallMs":now()-start,"stageRpcMs":stage["rpcMs"],"readRpcMs":read["rpcMs"],"readBytes":read["bytes"],
      "nativeGraph":graph,"draw":draw,"revision":stage["revision"],"truncated":draw["residentLeaves"]<count}

def motion(w,kind):
    bbox=w.canvas.bounding_box();x=bbox["x"]+bbox["width"]*.5;y=bbox["y"]+bbox["height"]*.5
    before=w.page.evaluate("tenk.pose()")
    w.page.mouse.move(x,y);w.page.evaluate("()=>b4.startOrbit()")
    if kind=="zoom":
        for _ in range(12):w.page.mouse.wheel(0,-75);time.sleep(.04)
    else:
        if kind=="pan":w.page.keyboard.down("Shift")
        w.page.mouse.down(button="right")
        try:
            for i in range(1,121):
                t=i/120;w.page.mouse.move(x+140*t,y+30*math.sin(t*math.pi));time.sleep(1/60)
        finally:
            w.page.mouse.up(button="right")
            if kind=="pan":w.page.keyboard.up("Shift")
    frames=w.page.evaluate("b4.finishOrbit()");after=w.page.evaluate("tenk.pose()")
    assert before!=after,(kind,before,after)
    intervals=frames["frames"];assert intervals,kind
    return {"frames":len(intervals),"cadenceMs":intervals,"p50Ms":percentile(intervals,50),"p95Ms":percentile(intervals,95),
        "cpuSubmitMs":frames["submit"],"cameraMoved":True,"before":before,"after":after}

def high_pick(w,meta,mode):
    w.fit(top=True)
    point=w.page.evaluate("p=>b4.world(p)",meta["topPickM"])
    box=w.canvas.bounding_box();assert box["x"]<=point[0]<=box["x"]+box["width"] and box["y"]<=point[1]<=box["y"]+box["height"],point
    w.page.evaluate("()=>tenk.armPick()");start=now()
    try:w.page.mouse.click(*point)
    finally:hits=w.page.evaluate("()=>tenk.finishPick()")
    # Draw-object observer cannot mint an editable root selection. The unique
    # physical origin in the immutable fixture identifies the high root hit.
    matching=[h for h in hits if all(abs(x-y)<1e-5 for x,y in zip(h["origin"],meta["originM"]))]
    if mode=="candidate":assert matching,(meta,{"hitCount":len(hits),"nearest":sorted(hits,key=lambda h:h["distance"])[:6]})
    w.page.keyboard.press("Escape")
    # Real right-to-left crossing then a native read-only quantity command.
    qmark=w.page.evaluate("tenk.quantities.length")
    w.page.mouse.move(point[0]+4,point[1]-4);w.page.mouse.down()
    try:w.page.mouse.move(point[0]-4,point[1]+4,steps=8)
    finally:w.page.mouse.up()
    w.issue("Volume")
    # Floor groups intentionally expand selected crossing hits. Do not
    # equate this scope with a direct editable root occurrence transform.
    scope=None
    try:
        scope=w.page.wait_for_function("m=>tenk.quantities.slice(m).find(q=>q.ok&&q.requestTargets?.some(t=>t.kind==='instance'))||false",
            arg=qmark,timeout=15000).json_value()
    except Exception:
        if mode=="candidate":raise
    selected=[] if not scope else [t["id"] for t in scope["requestTargets"] if t["kind"]=="instance"]
    if mode=="candidate":assert meta["rootId"] in selected,(meta,len(selected))
    w.page.keyboard.press("Escape")
    return {"wallMs":now()-start,"expectedRootId":meta["rootId"],"expectedOriginM":meta["originM"],"physicalRayHit":bool(matching),
      "matchedHits":matching,"allHitCount":len(hits),"readOnlyMarqueeScope":scope,"scopeIncludesHighRoot":meta["rootId"] in selected,
      "editableRootMoveNotClaimed":True}

def set_layer(w,name):
    panel=w.page.get_by_role("region",name="Layer Manager")
    if not panel.is_visible():w.page.get_by_role("button",name="Layers",exact=True).first.click()
    current=panel.get_by_role("button",name="Current layer: "+name,exact=True)
    if not current.is_visible():
        panel.get_by_role("button",name="Set current layer: "+name,exact=True).click()
        expect(current).to_be_visible()
    return panel

def resource_ids(s):
    return sorted((o["id"],o["geometry"],o["instanceBuffer"]) for o in s["surfaces"]),sorted((o["id"],o["geometry"],o["positionBuffer"]) for o in s["wires"])

def pose_unchanged(w,before):
    after=w.page.evaluate("tenk.pose()")
    assert before and after
    # Explicit perspective/top fit is accounted for before the native edit;
    # the native publication itself must not refit or reset the camera.
    stable=(before["orthographic"]==after["orthographic"] and
            abs(before["zoom"]-after["zoom"])<=1e-7 and
            all(abs(x-y)<=1e-5 for x,y in zip(before["position"],after["position"])) and
            all(abs(x-y)<=1e-7 for x,y in zip(before["quaternion"],after["quaternion"])))
    return stable,after

def hide_show(w,meta,mode):
    before=w.page.evaluate("tenk.snapshot()");panel=set_layer(w,meta["activeLayer"]);name=meta["hideLayer"];pose=w.page.evaluate("tenk.pose()")
    mark=w.mark();panel.get_by_role("button",name="Hide layer "+name,exact=True).click()
    hidden=w.receipt(mark,"execute");hidden_read=w.receipt(mark,"read",hidden["revision"])
    w.wait("()=>tenk.snapshot().residentLeaves===0")
    mark=w.mark();panel.get_by_role("button",name="Show layer "+name,exact=True).click()
    shown=w.receipt(mark,"execute");shown_read=w.receipt(mark,"read",shown["revision"])
    after=w.wait("n=>{const s=tenk.snapshot();return s.residentLeaves===n?s:false}",before["residentLeaves"])
    same=before["rootId"]==after["rootId"] and resource_ids(before)==resource_ids(after)
    cameraStable,poseAfter=pose_unchanged(w,pose)
    patches=w.page.evaluate("revs=>tenk.reads.filter(x=>revs.includes(x.revision))",[hidden["revision"],shown["revision"]])
    if mode=="candidate":
        assert same and cameraStable,(before,after,pose,poseAfter)
        assert all(any(p.get("patchVersion")==1 and p.get("patchLayers")==1 and p.get("patchInstances")==0 for p in patches if p["revision"]==rev) for rev in [hidden["revision"],shown["revision"]]),patches
    return {"before":before,"after":after,"restoredAllDisplayedLeaves":True,"unchangedGpuResourceIdentity":same,
      "nativePublishesPreservedCamera":cameraStable,"revision":shown["revision"],"hideRead":hidden_read,"showRead":shown_read,"graphReadWitnesses":patches}

def loose_edit(w,meta,mode):
    target=meta["editTarget"];w.fit(top=True)
    before=w.page.evaluate("tenk.snapshot()");loose=w.page.evaluate("tenk.loose()");pose=w.page.evaluate("tenk.pose()")
    assert len(loose)==2,loose
    point=w.page.evaluate("p=>b4.world(p)",target["topPickM"])
    w.page.mouse.click(*point);mark=w.mark();start=now();delta=target["deltaM"]
    w.issue("Move Delta="+",".join(f"{v}m" for v in delta))
    receipt=w.receipt(mark,"execute");read=w.receipt(mark,"read",receipt["revision"])
    ids=[x.get("id",x.get("bodyId")) for x in receipt.get("targets") or []]
    assert target["entityId"] in ids or receipt.get("entity")==target["entityId"],receipt
    moved=w.wait("""([before,delta])=>{const current=tenk.loose();return current.some(o=>before.some(b=>b.id===o.id&&o.origin.every((v,i)=>Math.abs(v-b.origin[i]-delta[i])<1e-6)))?current:false}""",[loose,delta])
    after=w.page.evaluate("tenk.snapshot()")
    same=resource_ids(before)==resource_ids(after) and before["rootId"]==after["rootId"]
    if mode=="candidate":assert same
    mark=w.mark();w.issue("Undo");undo=w.receipt(mark,"execute");w.receipt(mark,"read",undo["revision"])
    w.wait("before=>tenk.loose().every(o=>before.some(b=>b.id===o.id&&o.origin.every((v,i)=>Math.abs(v-b.origin[i])<1e-6)))",loose)
    restored=w.page.evaluate("tenk.snapshot()")
    undoSame=resource_ids(before)==resource_ids(restored)
    cameraStable,poseAfter=pose_unchanged(w,pose)
    if mode=="candidate":assert undoSame and cameraStable,(pose,poseAfter)
    return {"wallMsIncludingUndo":now()-start,"targetEntityId":target["entityId"],"execute":receipt,"nativeRead":read,
      "looseBefore":loose,"looseMoved":moved,"gpuIdentityAfterEdit":same,"gpuIdentityAfterUndo":undoSame,
      "nativePublishesPreservedCamera":cameraStable,"revision":undo["revision"]}

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--fixture-dir",type=Path,required=True);ap.add_argument("--dist",type=Path,required=True)
    ap.add_argument("--build-ref",required=True);ap.add_argument("--mode",choices=("baseline","candidate"),required=True)
    ap.add_argument("--out",type=Path,required=True);ap.add_argument("--counts",nargs="+",type=int,choices=(1000,5000,10000),default=[1000,5000,10000])
    ap.add_argument("--repeats",type=int,default=1);args=ap.parse_args()
    out=args.out.resolve();out.mkdir(parents=True,exist_ok=True)
    dist=args.dist.resolve();chrome=os.environ.get("CHROMIUM_PATH") or shutil.which("chromium");assert chrome
    manifest=json.loads((args.fixture_dir/"manifest.json").read_text())
    wasm=next((dist/"assets").glob("prism_bg-*.wasm"));worker=next((dist/"assets").glob("kernelSession.worker-*.js"))
    report={"schema":"tomo.tenk.occurrence-browser/1","mode":args.mode,"buildRefSupplied":args.build_ref,
      "wasmSha256":sha(wasm),"workerSha256":sha(worker),"viewport":BASE["VIEWPORT"],"fixtures":[]}
    with BASE["BRIDGE"]["server"](dist) as url,sync_playwright() as pw:
        template=BASE["make_template"](pw,url,chrome,out)
        for count in args.counts:
            meta=next(row for row in manifest["fixtures"] if row["count"]==count);source=args.fixture_dir/meta["file"]
            assert sha(source)==meta["seedSha256"];seed=json.loads(source.read_text())
            assert hashlib.sha256(seed["kernelCheckpoint"].encode()).hexdigest()==meta["checkpointSha256"]
            fixture=out/f"building-{count}.tomo3d.json"
            fixture.write_text(json.dumps({**template,**seed},separators=(",",":")))
            row={"count":count,"seedSha256":sha(source),"metadata":meta,"repeats":[]};report["fixtures"].append(row)
            for rep in range(1,args.repeats+1):
                r={"repeat":rep,"errors":[]};row["repeats"].append(r);w=None
                try:
                    w=Workbench(pw,url,chrome);r["renderer"]=w.renderer;r["chromiumVersion"]=w.browser.version
                    r["load"]=load(w,fixture,count,args.mode);r["memory"]=BASE["process_memory"](w.browser,w.page)
                    r["motion"]={kind:motion(w,kind) for kind in ("orbit","pan","zoom")}
                    r["physicalPickAndMarquee"]=high_pick(w,meta["highPick"],args.mode)
                    r["hideShow"]=hide_show(w,meta,args.mode);r["looseEditUndo"]=loose_edit(w,meta,args.mode)
                    saved=out/f"building-{count}-r{rep}-saved.tomo3d.json";r["save"]=w.save(saved,meta["activeLayer"])
                    r["errors"].extend(w.errors);w.close();w=None
                    cold=Workbench(pw,url,chrome)
                    try:
                        r["reopen"]=load(cold,saved,count,args.mode)
                        resaved=out/f"building-{count}-r{rep}-cold-resave.tomo3d.json"
                        r["coldSave"]=cold.save(resaved,meta["activeLayer"])
                        assert r["coldSave"]["checkpointSha256"]==r["save"]["checkpointSha256"]
                        r["errors"].extend(cold.errors)
                    finally:cold.close()
                    assert not r["errors"],r["errors"]
                except Exception as error:
                    r["errors"].append(str(error));print("FAIL",count,rep,str(error),flush=True)
                    if w is not None:r["errors"].extend(w.errors);w.close()
                finally:(out/"browser-raw.json").write_text(json.dumps(report,indent=2))
                if not r["errors"]:print(count,rep,"native leaves",r["load"]["draw"]["residentLeaves"],"draw calls",r["load"]["draw"]["rendererDrawCalls"],"orbit p95",round(r["motion"]["orbit"]["p95Ms"],2),flush=True)
    if any(r["errors"] for f in report["fixtures"] for r in f["repeats"]):raise SystemExit(1)

if __name__=="__main__":main()
