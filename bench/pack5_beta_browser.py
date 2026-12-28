#!/usr/bin/env python3
"""Six-stage actual beta architect workflow; only real commands or UI input.

Build production dist first, then serve it and invoke in the same shell:
  CHROMIUM_PATH=/path/to/chromium python bench/pack5_beta_browser.py http://127.0.0.1:4185 --out /tmp/pack5-proof
Three independent blank browser starts are required for acceptance. --stages / --rounds
allow focused diagnosis; those runs are never labelled a complete gate.
"""
import argparse
import hashlib
import importlib
import io
import json
import os
import platform
import subprocess
from statistics import median
import time
import traceback
from pathlib import Path
from PIL import Image, ImageChops
from playwright.sync_api import expect, sync_playwright
from b4_browser import Workbench

ROOT=Path(__file__).resolve().parents[1]
# Observers only record actual worker requests/replies and render state.
OBSERVE=r"""
if(!window.beta){
const beta=window.beta={calls:[],frames:new Map(),documents:new Map(),current:null};
const send=Worker.prototype.postMessage,workers=new WeakMap(),oldRender=new WeakSet();
Worker.prototype.postMessage=function(msg,...rest){
 let requests=workers.get(this);
 if(!requests){requests=new Map();workers.set(this,requests);
 this.addEventListener('message',({data})=>{
   const q=requests.get(data?.id);if(!q)return;requests.delete(data.id);
   if(typeof data.output!=='string')return;
   try{
     const r=JSON.parse(data.output);
     beta.calls.push({request:q,reply:r});
     if(q.op!=='read'||q.previewLease||q.entityId||q.entityIds||!r.ok||!Array.isArray(r.result?.views))return;
     let frame=r.result;
     if(!beta.documents.has(r.documentId))beta.documents.set(r.documentId,new Map());
     const history=beta.documents.get(r.documentId);
     if('baseRevision' in frame){
       const base=history.get(frame.baseRevision);if(!base)return;
       const byId=new Map(base.views.map(v=>[v.entityId,v]));
       for(const id of frame.removedEntityIds??[])byId.delete(id);
       for(const row of frame.views)byId.set(row.entityId,row);
       const {baseRevision,removedEntityIds,...result}=frame;
       frame={...base,...result,views:[...byId.values()]};
       if(frame.documentGraph===null)delete frame.documentGraph;
     }
     history.set(r.revision,frame);beta.current={documentId:r.documentId,revision:r.revision};
   }catch{}
 });}
 if(typeof msg?.input==='string')try{const q=JSON.parse(msg.input);if(q.protocolVersion===2)requests.set(msg.id,q);}catch{}
 return send.call(this,msg,...rest);
};
beta.read=r=>{const d=beta.current;if(!d)return null;return beta.documents.get(d.documentId)?.get(r??d.revision)??null;};
beta.commandMatches=(c,types)=>{if(!c||typeof c!=='object')return false;if(types.includes(c.type)||types.includes(c.op)||types.includes(c.kind))return true;return Object.values(c).some(v=>beta.commandMatches(v,types));};
beta.committed=row=>row.request.op==='execute'&&!row.request.previewLease&&!['preview','cancel_preview'].includes(row.request.command?.type);
const install=renderer=>{
 if(!renderer?.isWebGLRenderer||oldRender.has(renderer))return;
 oldRender.add(renderer);const render=renderer.render.bind(renderer);
 renderer.render=(scene,camera)=>{
  const result=render(scene,camera);
  if(renderer.getRenderTarget()!==null||!scene.isScene||!renderer.domElement.closest('.viewport3d'))return result;
  const canvas=renderer.domElement,v={copy(t){Object.assign(this,{x:t.x,y:t.y,w:t.z,h:t.w});return this;}};
  renderer.getCurrentViewport(v);const four=v.w<canvas.width*.75&&v.h<canvas.height*.75;
  const dir=camera.getWorldDirection(camera.position.clone());
  const key=four?(v.y>0?(v.x>0?'perspective':'top'):(v.x>0?'right':'front')):
     camera.isPerspectiveCamera?'perspective':Math.abs(dir.z)>.99?'top':Math.abs(dir.y)>.99?'front':Math.abs(dir.x)>.99?'right':'other';
  if(beta.four!==four){beta.frames.clear();beta.four=four;}
  const grid=scene.getObjectByName("RhinoCPlaneGrid"),gridNormal=grid?camera.position.clone().set(0,0,1).applyQuaternion(grid.quaternion).toArray():null;
  const gridVisible=!!grid?.visible&&grid.children.some(o=>o.visible&&o.geometry?.getAttribute("stripSide"));
  beta.frames.set(key,{camera,scene,canvas,v,gridNormal,gridVisible});beta.latest=key;
  return result;
 };
};
window.__THREE_DEVTOOLS__?.addEventListener('observe',e=>install(e.detail));
const attachCurrentRenderer=()=>{const renderer=window.b4?.frame?.renderer;if(renderer)install(renderer);else requestAnimationFrame(attachCurrentRenderer);};
attachCurrentRenderer();
beta.pane=(key)=>beta.frames.get(key?.toLowerCase());
beta.pixel=(key,p)=>{const f=beta.pane(key);if(!f)return null;const {camera,canvas,v}=f,r=canvas.getBoundingClientRect();
 const q=camera.position.clone().set(...p).project(camera);
 return [r.left+(v.x+(q.x+1)*v.w/2)*r.width/canvas.width,r.bottom-(v.y+(q.y+1)*v.h/2)*r.height/canvas.height];};
beta.pose=key=>{const f=beta.pane(key);if(!f)return null;const dir=f.camera.getWorldDirection(f.camera.position.clone()).toArray();
 return {direction:dir,orthographic:!!f.camera.isOrthographicCamera,position:f.camera.position.toArray(),viewport:f.v,key,gridNormal:f.gridNormal,gridVisible:f.gridVisible};};
beta.grid=key=>!!beta.pane(key)?.gridVisible;
beta.samples=()=>{const frame=beta.pane(beta.latest),b=[];if(!frame)return b;
 frame.scene.traverseVisible(o=>{if(o.isMesh&&o.parent?.matrixAutoUpdate===false&&o.geometry?.index?.count>0&&o.parent.children.some(c=>c.isLineSegments)){
  const wire=o.parent.children.find(c=>c.isLineSegments).material,m=o.material;b.push({fill:m.colorWrite,wire:wire.colorWrite,opacity:m.opacity,depth:wire.depthTest,color:m.color?.getHex(),objectId:o.uuid,geometryId:o.geometry.uuid});
 }});return b;};
beta.preview=()=>{const frame=beta.pane(beta.latest);if(!frame)return null;let names=[];
 for(const name of ['exact-native-batch-preview','RhinoInteractivePreview']){
   const g=frame.scene.getObjectByName(name);if(g?.visible)g.traverseVisible(o=>{if(o.geometry&&o.visible)names.push(o.name||o.type);});
 }
 return names.length?names:null;
};
}
"""

class BetaContext:
    def __init__(self,w,out,pw=None,url=None,chrome=None):
        self.out=Path(out);self.out.mkdir(parents=True,exist_ok=True);self.entities={}
        self.pw=pw;self.url=url or w.page.url;self.chrome=chrome or os.environ.get("CHROMIUM_PATH")
        self.replace_workbench(w)
    def replace_workbench(self,w):
        self.w=w;self.page=w.page
        self.page.add_init_script(OBSERVE)
        self.page.evaluate("()=>{"+OBSERVE+"}")
        self.page.set_default_timeout(45000)
    def spawn_workbench(self):
        assert self.pw is not None,"BetaContext needs the existing Playwright session for a cold browser"
        return Workbench(self.pw,self.url,self.chrome)
    def mark(self):return self.page.evaluate("beta.calls.length")
    def wait(self,js,arg=None):return self.w.wait(js,arg)
    def execs(self,mark=0):
        return self.page.evaluate("m=>beta.calls.slice(m).filter(beta.committed)",mark)
    def read(self,rev=None):
        return self.wait("r=>beta.read(r)||false",rev)
    def graph(self,rev=None):
        return self.read(rev)["documentGraph"]
    def wait_exec(self,mark,type=None):
        types=[type] if isinstance(type,str) else list(type or [])
        row=self.wait("([m,types])=>beta.calls.slice(m).find(r=>beta.committed(r)&&(!types.length||beta.commandMatches(r.request.command,types)))||false",[mark,types])
        assert row["reply"]["ok"],row
        self.read(row["reply"]["revision"])
        return row
    def issue(self,text,expected_type=None):
        mark=self.mark();self.w.issue(text)
        return self.wait_exec(mark,expected_type) if expected_type is not None else mark
    def enter(self):self.w.field.press("Enter")
    def space(self,text):
        self.w.field.fill(text);self.w.field.press("Space")
    def prompt(self,text):
        self.wait("s=>document.querySelector('.command-bar__prompt-text')?.textContent?.toLowerCase().includes(s.toLowerCase())||false",text)
    def screen(self,pane,xyz):
        xy=self.wait("([k,p])=>beta.pixel(k,p)||false",[pane,xyz]);rect=self.w.canvas.bounding_box()
        assert rect["x"]<=xy[0]<=rect["x"]+rect["width"] and rect["y"]<=xy[1]<=rect["y"]+rect["height"],(pane,xyz,xy,rect)
        return xy
    def click(self,pane,xyz,modifier=None):
        modifiers=modifier.split("+") if isinstance(modifier,str) else list(modifier or [])
        for key in modifiers:self.page.keyboard.down(key)
        try:self.page.mouse.click(*self.screen(pane,xyz))
        finally:
            for key in reversed(modifiers):self.page.keyboard.up(key)
    def hover(self,pane,xyz):self.page.mouse.move(*self.screen(pane,xyz))
    def preview(self,mark):
        names=self.wait("()=>beta.preview()||false")
        assert not self.execs(mark),self.execs(mark)
        return names
    def fit(self,view="Top"):
        key=view.lower();self.issue(view)
        if key=="4view":
            self.wait("()=>beta.four&&['top','front','right','perspective'].every(k=>beta.pane(k))")
            self.issue("ZEA")
        else:
            self.wait("k=>!beta.four&&beta.latest===k&&beta.pose(k)",key)
            self.issue("ZoomExtents")
        self.page.evaluate("()=>{window.betaFit=undefined}")
        self.wait("""()=>{const keys=beta.four?['top','front','right','perspective']:[beta.latest];
          const values=keys.flatMap(k=>[...beta.pane(k).camera.matrixWorld.elements,...beta.pane(k).camera.projectionMatrix.elements]);
          const q=window.betaFit;if(!q||q.values.length!==values.length||values.some((v,i)=>Math.abs(v-q.values[i])>1e-5))window.betaFit={values,n:0};
          return ++window.betaFit.n>=6;}""")
    def layer_panel(self):
        panel=self.page.get_by_role("region",name="Layer Manager")
        if not panel.is_visible():self.page.get_by_role("button",name="Layers",exact=True).first.click()
        expect(panel).to_be_visible();return panel
    def set_layer(self,name):
        panel=self.layer_panel();current=panel.get_by_role("button",name="Current layer: "+name,exact=True)
        if not current.is_visible():
            select=panel.get_by_role("button",name="Set current layer: "+name,exact=True);expect(select).to_be_visible();select.click()
        expect(current).to_be_visible()
    def checkpoint(self,name):
        return self.w.save(self.out/name)
    def download(self,command,name):
        with self.page.expect_download(timeout=120000) as event:self.issue(command)
        path=self.out/name;event.value.save_as(path);assert path.stat().st_size>0
        return path
    def screenshot(self,name):
        path=self.out/name;self.page.screenshot(path=str(path));return str(path)

def grid_pixels(image):
    """Count real rasterized grid-stripe transitions in unoccupied pane areas.
    A world XY grid viewed edge-on has no horizontal crossings and only its
    axes vertically. This distinguishes a true visible elevation grid from
    a shared grid resident which merely exists in the scene."""
    width,height=image.size
    def transitions(points):
        samples=[image.getpixel(p) for p in points]
        return sum(max(abs(a-b) for a,b in zip(old,new))>6 for old,new in zip(samples,samples[1:]))
    horizontal=[transitions([(x,int(y*height)) for x in range(int(.55*width),int(.95*width))]) for y in (.15,.22,.32,.4,.6,.7,.82)]
    vertical=[transitions([(int(x*width),y) for y in range(int(.15*height),int(.85*height))]) for x in (.6,.7,.8,.9)]
    return {"horizontal":horizontal,"vertical":vertical,"horizontalMedian":median(horizontal),"verticalMedian":median(vertical)}

def stage1(ctx):
    p=ctx.page;panel=ctx.layer_panel();colors={"Grid":"#497eb0","Walls":"#b97e62","Slabs":"#748e77","Roof":"#b69750"};created={}
    for name,color in colors.items():
        mark=ctx.mark();panel.get_by_role("button",name="New Layer",exact=True).click()
        panel.get_by_role("textbox",name="New layer name").fill(name);panel.get_by_role("button",name="Create layer",exact=True).click()
        row=ctx.wait_exec(mark,"layer");layer=next(l for l in ctx.graph(row["reply"]["revision"])["layers"] if l["name"]==name)
        mark=ctx.mark();swatch=panel.locator(f'input[type=color][aria-label^="Layer color {name}:"]')
        expect(swatch).to_be_visible();swatch.fill(color)
        row=ctx.wait_exec(mark,"layer");after=next(l for l in ctx.graph(row["reply"]["revision"])["layers"] if l["name"]==name)
        assert after["id"]==layer["id"] and after["color"][:3]==list(bytes.fromhex(color[1:])),after
        created[name]=after
    ctx.set_layer("Grid")
    # Genuine first Grid object, not a planted fixture; its native graph layer is asserted.
    ctx.fit("Top");row=ctx.issue("Line From=0m,0m,0m To=12m,0m,0m","line")
    graph=ctx.graph(row["reply"]["revision"])
    axis=next(o for o in graph["objects"] if o["layer"]==created["Grid"]["id"])
    ctx.entities["grid_axis"]={"id":axis["entityId"],"objectId":axis["id"],"point":[6,0,0]}
    ctx.entities["layers"]={name:layer["id"] for name,layer in created.items()}
    # Display-mode witness is a real editable box on active Grid; delete after testing.
    before={o["id"] for o in graph["objects"]};row=ctx.issue("Box Width=2m Depth=2m Height=2m","box")
    graph=ctx.graph(row["reply"]["revision"]);body=next(o for o in graph["objects"] if o["id"] not in before)
    assert body["layer"]==created["Grid"]["id"],body
    views={}
    for view in ("Top","Front","Right","Perspective","4View"):
        ctx.fit(view)
        keys=["top","front","right","perspective"] if view=="4View" else [view.lower()]
        poses={key:ctx.wait("k=>beta.pose(k)",key) for key in keys}
        assert all(ctx.wait("k=>beta.grid(k)",k) for k in keys),poses
        assert all(poses[key]["orthographic"]==(key!="perspective") for key in keys),poses
        for key,pose in poses.items():
            assert pose["gridVisible"] and pose["gridNormal"] is not None,pose
            if key!="perspective":
                assert abs(sum(a*b for a,b in zip(pose["direction"],pose["gridNormal"])))>.99,(key,pose)
            else:assert pose["gridNormal"][2]>.99,pose
        if view!="4View":expect(p.locator(".vp-title-pill")).to_contain_text(view)
        else:
            for key in keys:expect(p.get_by_title(key.capitalize()+" view — double-click to maximize",exact=True)).to_be_visible()
        canvas_img=Image.open(io.BytesIO(ctx.w.canvas.screenshot())).convert("RGB")
        width,height=canvas_img.size
        pane_images={view.lower():canvas_img} if view!="4View" else {
            "top":canvas_img.crop((0,0,width//2,height//2)),
            "perspective":canvas_img.crop((width//2,0,width,height//2)),
            "front":canvas_img.crop((0,height//2,width//2,height)),
            "right":canvas_img.crop((width//2,height//2,width,height)),
        }
        for key,part in pane_images.items():
            stripes=grid_pixels(part);poses[key]["gridRaster"]=stripes
            if key!="perspective":assert stripes["horizontalMedian"]>=5 and stripes["verticalMedian"]>=5,(key,stripes)
        views[view]=poses
        ctx.screenshot(f"stage1-{view.lower()}.png")
    # Start at an empty position in a real pane, so browser keyboard shortcuts hit model viewport.
    r=ctx.w.canvas.bounding_box();p.mouse.click(r["x"]+r["width"]*.14,r["y"]+r["height"]*.3)
    mark=ctx.mark();modes={};images=[]
    for key,name,want in [("w","Wireframe",[False,True,1,True]),("s","Shaded",[True,True,1,True]),("r","Rendered",[True,False,1,True]),("g","Ghosted",[True,True,.47,True]),("x","XRay",[True,True,.19,False])]:
        p.keyboard.press("Control+Alt+"+key)
        sample=ctx.wait("want=>beta.samples().find(s=>[s.fill,s.wire,s.opacity,s.depth].every((v,i)=>v===want[i]))||false",want)
        modes[name]=sample;ctx.screenshot(f"stage1-display-{name.lower()}.png")
        images.append(Image.open(io.BytesIO(ctx.w.canvas.screenshot())).convert("RGB"))
    assert not ctx.execs(mark),ctx.execs(mark)
    assert len({(r["objectId"],r["geometryId"]) for r in modes.values()})==1,modes
    width,height=images[0].size
    for x in (0,width//2):
        for y in (0,height//2):
            bounds=(x+12,y+25,min(width,x+width//2)-12,min(height,y+height//2)-12)
            for i,first in enumerate(images):
                for j,second in enumerate(images[i+1:],i+1):
                    assert ImageChops.difference(first.crop(bounds),second.crop(bounds)).getbbox() is not None,(i,j,bounds)
    p.keyboard.press("Control+Alt+s");ctx.fit("Top")
    ctx.click("top",[1,1,2]);row=ctx.issue("Delete",["remove","remove_batch","document_edit"])
    graph=ctx.graph(row["reply"]["revision"]);assert all(o["id"]!=body["id"] for o in graph["objects"])
    assert any(o["id"]==axis["id"] for o in graph["objects"])
    return {"layers":created,"gridAxis":ctx.entities["grid_axis"],"views":views,"displayModes":modes,"temporaryBodyRemoved":True}

def captured_files(out):
    return {str(p.relative_to(out)):{"bytes":p.stat().st_size,"sha256":hashlib.sha256(p.read_bytes()).hexdigest()}
            for p in sorted(out.rglob("*")) if p.is_file() and p.name not in ("round-result.json","beta-result.json")}

def _run_round(pw,url,chrome,out,stages):
    w=Workbench(pw,url,chrome);ctx=BetaContext(w,out,pw,url,chrome);result={"stages":{},"chromium":w.browser.version,"renderer":w.renderer}
    try:
        for n in stages:
            start=time.monotonic();function=stage1 if n==1 else getattr(importlib.import_module(f"pack5_stage{n}"),f"stage{n}")
            print(f"BEGIN stage {n}",flush=True);mark=ctx.mark()
            detail=function(ctx);detail["elapsedS"]=time.monotonic()-start
            detail["committedReceipts"]=[r for r in ctx.execs(mark)]
            detail["screenshot"]=ctx.screenshot(f"stage{n}-complete.png")
            result["stages"][str(n)]=detail
            result["files"]=captured_files(out)
            (out/"round-result.json").write_text(json.dumps(result,indent=2))
            assert not ctx.w.errors,ctx.w.errors
            print(f"PASS stage {n}: {detail['elapsedS']:.1f}s",flush=True)
        if stages==list(range(1,7)):
            from pack5_checkpoint_audit import audit
            result["finalSave"]=ctx.checkpoint("beta-final.tomo3d.json")
            result["finalNativeAudit"]=audit(out/"beta-final.tomo3d.json")
            result["files"]=captured_files(out)
            (out/"round-result.json").write_text(json.dumps(result,indent=2))
        return result
    except Exception as e:
        result["error"]={"stage":n,"message":str(e),"exception":repr(e),"traceback":traceback.format_exc(),"pageErrors":ctx.w.errors}
        try:
            result["commandLog"]=ctx.page.locator(".command-bar").inner_text()
            result["lastReceipts"]=ctx.page.evaluate("beta.calls.slice(-12).map(({request,reply})=>({request,reply:{ok:reply.ok,revision:reply.revision,error:reply.error,result:reply.result?.op}}))")
            result["failedScreenshot"]=ctx.screenshot("failed.png")
        except Exception as capture_error:result["captureError"]=repr(capture_error)
        result["files"]=captured_files(out)
        (out/"round-result.json").write_text(json.dumps(result,indent=2));raise
    finally:ctx.w.close()

def main():
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument("url");ap.add_argument("--out",type=Path,required=True);ap.add_argument("--chromium",default=os.getenv("CHROMIUM_PATH"));ap.add_argument("--dist",type=Path,default=ROOT/"apps/desktop/dist");ap.add_argument("--rounds",type=int,default=3);ap.add_argument("--stages",default="1,2,3,4,5,6")
    a=ap.parse_args();stages=list(map(int,a.stages.split(",")));assert a.rounds>0 and stages and all(n in range(1,7) for n in stages)
    a.out.mkdir(parents=True,exist_ok=True);dist=a.dist.resolve()/"assets"
    assets={p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in dist.iterdir() if p.name.startswith(("index-","prism_bg-","kernelSessionV2.worker-")) and p.suffix in (".js",".wasm")}
    report={"commit":subprocess.check_output(["git","rev-parse","HEAD"],cwd=ROOT,text=True).strip(),"platform":platform.platform(),"artifacts":assets,"requestedStages":stages,"requestedRounds":a.rounds,"rounds":[],"completeGate":False}
    try:
        with sync_playwright() as pw:
            for n in range(1,a.rounds+1):
                print(f"BEGIN round {n}",flush=True);out=a.out/f"round-{n}";out.mkdir(exist_ok=True)
                try:report["rounds"].append(_run_round(pw,a.url,a.chromium,out,stages))
                except Exception:
                    evidence=out/"round-result.json"
                    if evidence.exists():report["rounds"].append(json.loads(evidence.read_text()))
                    raise
        report["completeGate"]=stages==list(range(1,7)) and a.rounds==3
    finally:(a.out/"beta-result.json").write_text(json.dumps(report,indent=2))
if __name__=="__main__":main()
