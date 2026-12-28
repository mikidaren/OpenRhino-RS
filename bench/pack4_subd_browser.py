#!/usr/bin/env python3
"""Production Chromium native SubD authoring/editing and cold-reopen proof.

After building the production bundle, serve dist at a loopback address:
 CHROMIUM_PATH=/path/to/chromium python bench/pack4_subd_browser.py http://127.0.0.1:1420 --out /tmp/pack4-proof
All commands and physical clicks go through the normal UI/Worker. Observers
only record native read projection metadata and drawn previews.
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path
from playwright.sync_api import expect,sync_playwright
from b4_browser import Workbench,make_template

ROOT=Path(__file__).resolve().parents[1]
WITNESS=r"""
b4.nativeReads=[];b4.subdQuality=[];
const post=Worker.prototype.postMessage,seen=new WeakSet();
Worker.prototype.postMessage=function(data,...rest){
 if(!seen.has(this)){seen.add(this);this.addEventListener('message',e=>{
   try{const q=JSON.parse(e.data.output);
   if(q.ok&&q.result?.op==='query_subd_conversion_quality')b4.subdQuality.push({revision:q.revision,rows:q.result.rows});
   if(q.ok&&q.result?.op==='read'&&q.result?.views)
     b4.nativeReads.push({revision:q.revision,rows:q.result.views.map(v=>({
       id:v.entityId,kind:v.display.kind,status:v.display.status,bodyClass:v.display.bodyClass,flat:v.display.subdFlat,
       cage:v.display.subdCage,triangles:(v.display.indices?.length||0)/3
     }))});}catch{}
 });}
 return post.call(this,data,...rest);
};
b4.nativeGhost=()=>{const r=b4.frame?.scene.getObjectByName("exact-native-batch-preview");
return r?r.children.filter(o=>o.name.startsWith("preview-body:")).map(o=>o.name.slice(13)):[]};
"""
def run(url,chrome,out):
    out.mkdir(parents=True,exist_ok=True);seed=out/"seed.json"
    subprocess.run(["node",str(Path(__file__).with_name("pack4_subd_fixture.mjs")),str(ROOT/"apps/desktop/src/api/generated"),str(seed)],check=True)
    dist=ROOT/"apps/desktop/dist/assets"
    result={"artifacts":{f.name:hashlib.sha256(f.read_bytes()).hexdigest()
            for pattern in ("prism_bg-*.wasm","kernelSession.worker-*.js") for f in dist.glob(pattern)}}
    main=re.search(r'assets/(index-[a-zA-Z0-9_-]+\.js)',dist.parent.joinpath("index.html").read_text())
    assert main and len(result["artifacts"])==2
    result["artifacts"][main.group(1)]=hashlib.sha256(dist.joinpath(main.group(1)).read_bytes()).hexdigest()
    with sync_playwright() as pw:
        template=make_template(pw,url,chrome,out)
        fixture=out/"subd-workflows.tomo3d.json"
        fixture.write_text(json.dumps({**template,**json.loads(seed.read_text())}))
        w=Workbench(pw,url,chrome);p=w.page
        def load(w,path,revision,n=None):
            p=w.page;m=w.mark();p.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
            opened=w.receipt(m,"stage_open");assert opened["revision"]==revision,opened
            expect(p.locator(".command-bar__log-text").filter(has_text=path.name)).to_be_visible(timeout=90000)
            read=w.receipt(m,"read",revision)
            if n is not None:assert read["rows"]==n,read
            w.fit(top=True)
        def screen(pt):
            q=p.evaluate("v=>b4.world(v)",pt);assert q,q
            return q
        def click(pt,shift=False):
            if shift:p.keyboard.down("Shift")
            try:p.mouse.click(*screen(pt))
            finally:
                if shift:p.keyboard.up("Shift")
        def hover(pt):p.mouse.move(*screen(pt))
        def begin(command):
            w.issue("SelNone");m=w.mark();w.issue(command);return m
        def capsule(name,value):
            pill=p.locator(".command-option-pill").filter(has_text=name+"=").first;expect(pill).to_be_visible()
            pill.click();expect(w.field).to_have_value(name+"=");w.field.press("End");w.field.press_sequentially(str(value));w.field.press("Enter")
        def preview(mark):
            ids=w.wait("m=>b4.calls.slice(m).some(q=>q.preview&&q.op==='read'&&q.ok)&&b4.nativeGhost().length?b4.nativeGhost():false",mark)
            assert not p.evaluate("m=>b4.calls.slice(m).some(q=>q.op==='execute'&&q.command==='extra_subd_op'&&q.ok)",mark)
            return sorted(ids)
        def finish(name,mark,subd=True,commit=True,exact_sharp=None,exact_grid=None,approximated=False):
            ids=preview(mark)
            quality=None
            if not subd:
                quality=w.wait("m=>b4.calls.slice(m).some(q=>q.op==='query_subd_conversion_quality'&&q.ok)&&b4.subdQuality.at(-1)||false",mark)
                assert quality["rows"] and all("tolerance_reached" in row["quality"] for row in quality["rows"])
                qs=[row["quality"] for row in quality["rows"]]
                assert all(q["source_faces"]==q["exact_regular_faces"]+q["exact_sharp_planar_faces"]+q["exact_sharp_bilinear_faces"]+q["exact_affine_grid_faces"]+q["approximated_source_faces"] for q in qs),quality
                if exact_sharp is not None:
                    assert sum(q["exact_sharp_planar_faces"] for q in qs)==exact_sharp and all(q["approximation_upper_m"] is None and q["tolerance_reached"] for q in qs),quality
                    assert sum(c["sharp_planar_exact"] for q in qs for c in q["coverage"])==exact_sharp,quality
                    expect(p.locator(".command-bar__log-text").filter(has_text=f"{exact_sharp} sharp planar exact").last).to_be_visible()
                if exact_grid is not None:
                    assert sum(q["exact_affine_grid_faces"] for q in qs)==exact_grid and all(q["approximation_upper_m"] is None and q["tolerance_reached"] for q in qs),quality
                    assert sum(c["affine_grid_exact"] for q in qs for c in q["coverage"])==exact_grid,quality
                    expect(p.locator(".command-bar__log-text").filter(has_text=f"{exact_grid} affine grid exact").last).to_be_visible()
                    screenshot=out/(name.lower().replace(" ","-")+"-preview.png")
                    p.screenshot(path=str(screenshot))
                    result.setdefault("screenshots",{})[name]=screenshot.name
                if approximated:
                    assert any(q["approximated_source_faces"]>0 and q["approximation_upper_m"]>0 for q in qs),quality
                    expect(p.locator(".command-bar__log-text").filter(has_text="approximation upper bound").last).to_be_visible()
            if commit:w.field.press("Enter")
            ex=w.wait("m=>b4.calls.slice(m).find(q=>q.op==='execute'&&q.command==='extra_subd_op'&&q.ok)",mark)
            rd=w.receipt(mark,"read",ex["revision"])
            rows=w.wait("([r,ids])=>{const d=b4.nativeReads.findLast(x=>x.revision===r&&ids.every(id=>x.rows.some(y=>y.id===id)));return d?d.rows.filter(x=>ids.includes(x.id)):false}",[ex["revision"],ids])
            assert len(rows)==len(ids) and all(row["kind"]=="body" and row["status"]=="ready" for row in rows),rows
            assert all((row.get("bodyClass")=="subd")==subd for row in rows),rows
            if subd:assert all(row["cage"]["vertexCount"]>0 and row["cage"]["faceCount"]>0 and row["triangles"]>0 for row in rows)
            versions=[]
            for key,verb in [("Control+z","undo"),("Control+y","redo")]:
                m=w.mark();p.keyboard.press(key);r=w.receipt(m,"execute");assert r["command"]==verb,r
                w.receipt(m,"read",r["revision"]);versions.append(r["revision"])
            result[name]={"nativePreview":ids,"revision":ex["revision"],"outputs":rows,"undoRedo":versions,**({"quality":quality} if quality else {})}
            print(name,result[name],flush=True)
            return rows
        try:
            p.evaluate(WITNESS);load(w,fixture,7,7);p.set_default_timeout(30000)
            w.issue("Gumball");expect(p.locator(".command-bar__log-text").filter(has_text="Gumball: OFF.").last).to_be_visible()
            mark=begin("SubDPlane");capsule("UCount",3);click([-8,-5,0]);hover([-5,-2,0]);preview(mark);click([-5,-2,0]);finish("SubDPlane",mark)
            mark=begin("SubDBox XCount=1 YCount=1 ZCount=1");click([-2,-5,0]);click([0,-3,0]);w.issue("Height=2m");finish("SubDBox",mark)
            mark=begin("SubDSphere Segments=1");click([3,-3,0]);hover([4.5,-3,0]);preview(mark);click([4.5,-3,0]);rows=finish("SubDSphere",mark)
            assert rows[0]["flat"] is False and rows[0]["triangles"]>rows[0]["cage"]["faceCount"]*2,rows
            p.screenshot(path=str(out/"native-smooth-subd-frame.png"))
            result.setdefault("screenshots",{})["SubDSphere Smooth"]="native-smooth-subd-frame.png"
            mark=begin("SubDCylinder");click([8,-3,0]);w.issue("Radius=1.25m");w.issue("Height=2.5m");finish("SubDCylinder",mark)
            mark=begin("SubDRevolve");click([9.5,4,1.5]);w.field.press("Enter")
            w.issue("9m,3m,0m");w.issue("9m,3m,4m");finish("SubDRevolve",mark)
            mark=begin("SubDLoft");click([-6,5,0]);click([-6,8,2],shift=True);w.field.press("Enter");finish("SubDLoft",mark)
            mark=begin("MultiPipe");click([1,8,.5]);click([3,8,1.5],shift=True);click([2,10.5,.5],shift=True);w.field.press("Enter")
            w.issue("Radius=250mm");finish("MultiPipe",mark)
            mark=begin("OffsetSubD");click([-6.5,-3.5,0]);w.field.press("Enter");w.issue("Distance=200mm");finish("OffsetSubD",mark)
            w.issue("Front");w.wait("()=>b4.frame.camera.isOrthographicCamera&&b4.frame.camera.getWorldDirection(b4.frame.camera.position.clone()).y>.99");w.issue("ZE");p.wait_for_timeout(1000)
            mark=begin("ExtractSrf _SubD");click([-1,-5,1]);w.field.press("Enter");w.issue("Tolerance=0.01m");finish("ExtractSrf",mark,subd=False,exact_sharp=1)
            w.fit(top=True)
            mark=begin("ToNURBS");click([-1,-4,2]);w.field.press("Enter");w.issue("Tolerance=0.01m");finish("ToNURBS",mark,subd=False,exact_sharp=6)
            mark=begin("ToggleSubDDisplay");click([3,-3,1.5]);w.field.press("Enter");w.issue("Flat=Yes");rows=finish("ToggleSubDDisplay",mark)
            assert rows[0]["flat"] is True,rows
            mark=begin("ToNURBS");click([3,-3,1.2]);w.field.press("Enter");w.issue("Tolerance=0.01m");finish("ToNURBS Extraordinary",mark,subd=False,approximated=True)
            mark=begin("SubDBox");click([5,4,0]);click([7,6,0]);w.issue("Height=2m");rows=finish("SubDBox Default Grid",mark)
            assert rows[0]["cage"]["faceCount"]==24,rows
            w.issue("Front");w.wait("()=>b4.frame.camera.isOrthographicCamera&&b4.frame.camera.getWorldDirection(b4.frame.camera.position.clone()).y>.99");w.issue("ZE");p.wait_for_timeout(1000)
            mark=begin("ExtractSrf _SubD");click([5.5,4,.5]);w.field.press("Enter");w.issue("Tolerance=0.01m");finish("ExtractSrf Default Grid",mark,subd=False,exact_grid=1)
            w.fit(top=True)
            mark=begin("ToNURBS");click([6.5,5.5,2]);w.field.press("Enter");w.issue("Tolerance=0.01m");finish("ToNURBS Default Grid",mark,subd=False,exact_grid=24)
            saved=out/"subd-edited.tomo3d.json";info=w.save(saved)
            cold=Workbench(pw,url,chrome)
            try:
                load(cold,saved,info["revision"])
                again=cold.save(out/"cold-resaved.tomo3d.json");assert info["checkpointSha256"]==again["checkpointSha256"]
                assert not cold.errors,cold.errors
                result["coldReopen"]={"revision":again["revision"],"checkpointSha256":again["checkpointSha256"]}
            finally:cold.close()
            assert not w.errors,w.errors
            result["chromium"]=w.browser.version;(out/"result.json").write_text(json.dumps(result,indent=2));print(json.dumps(result,indent=2))
        except Exception:
            print(p.locator(".command-bar").inner_text(),flush=True);print(p.evaluate("b4.calls.slice(-16)"),flush=True)
            p.screenshot(path=str(out/"last.png"));raise
        finally:w.close()
if __name__=="__main__":
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument("url");ap.add_argument("--chromium",default=os.getenv("CHROMIUM_PATH"));ap.add_argument("--out",type=Path)
    a=ap.parse_args();run(a.url,a.chromium,a.out or Path(tempfile.mkdtemp(prefix="tomo-pack4-")))
