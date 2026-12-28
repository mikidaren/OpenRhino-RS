#!/usr/bin/env python3
"""Real production Chromium/WASM control point acceptance.
After npm run build, serve dist and run:
 CHROMIUM_PATH=/path/to/chromium python bench/pack3_control_grips_browser.py http://127.0.0.1:1420 --out /tmp/control-proof
The synthetic fixture is authored by Rust. Observers read actual renderer and
Worker outputs, never manufacture geometry, picks, command receipts or history.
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
b4.grips=kind=>{
  const o=b4.frame?.scene.getObjectByName('native-control-'+kind);
  if(!o)return null;
  const p=o.geometry.attributes.position,c=o.geometry.attributes.color;
  return Array.from({length:p.count},(_,i)=>({
    point:[p.getX(i),p.getY(i),p.getZ(i)],
    selected:c.getX(i)>.7&&c.getY(i)<.6&&c.getZ(i)<.2
  }));
};
b4.lattices=[];
const originalPost=Worker.prototype.postMessage,observed=new WeakSet();
Worker.prototype.postMessage=function(data,...rest){
  if(!observed.has(this)){
    observed.add(this);
    this.addEventListener('message',event=>{
      if(typeof event.data?.output!=='string')return;
      try{const r=JSON.parse(event.data.output);
        if(r.ok&&r.result?.op==='query_control_lattice')b4.lattices.push({revision:r.revision,rows:r.result.lattices});
      }catch{}
    });
  }
  return originalPost.call(this,data,...rest);
};
b4.controlGhost=()=>{const g=b4.frame?.scene.getObjectByName('exact-native-batch-preview');
return g?g.children.map(o=>o.name):[]};
"""
def run(url,chrome,out):
    out.mkdir(parents=True,exist_ok=True)
    seed=out/"seed.json"
    subprocess.run(["node",str(Path(__file__).with_name("pack3_control_grips_fixture.mjs")),
                    str(ROOT/"apps/desktop/src/api/generated"),str(seed)],check=True)
    dist=ROOT/"apps/desktop/dist/assets"
    result={"artifacts":{f.name:hashlib.sha256(f.read_bytes()).hexdigest()
                         for pat in ("prism_bg-*.wasm","kernelSession.worker-*.js")
                         for f in dist.glob(pat)}}
    main=re.search(r'assets/(index-[a-zA-Z0-9_-]+\.js)',dist.parent.joinpath("index.html").read_text())
    assert main and len(result["artifacts"])==2
    result["artifacts"][main.group(1)]=hashlib.sha256(dist.joinpath(main.group(1)).read_bytes()).hexdigest()
    with sync_playwright() as pw:
        template=make_template(pw,url,chrome,out)
        fixture=out/"pack3-controls.tomo3d.json"
        fixture.write_text(json.dumps({**template,**json.loads(seed.read_text())}))
        w=Workbench(pw,url,chrome);p=w.page
        def load(w,path,revision):
            p=w.page;mark=w.mark()
            p.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
            stage=w.receipt(mark,"stage_open")
            assert stage["revision"]==revision,stage
            expect(p.locator(".command-bar__log-text").filter(has_text=path.name)).to_be_visible(timeout=90000)
            r=w.receipt(mark,"read",revision);assert r["rows"]==2,r
            w.fit(top=True)
        def grips(kind,n):
            return w.wait("([k,n])=>{const a=b4.grips(k);return a?.length===n?a:false}",[kind,n])
        def selected(kind,n):
            return w.wait("([k,n])=>{const a=b4.grips(k);return a?.filter(g=>g.selected).length===n?a:false}",[kind,n])
        def screen(pt):
            q=p.evaluate("v=>b4.world(v)",pt)
            assert q and all(v>0 for v in q),q
            return q
        def click(pt,key=None):
            if key:p.keyboard.down(key)
            try:p.mouse.click(*screen(pt))
            finally:
                if key:p.keyboard.up(key)
        def choose_curve():
            w.issue("PointsOff");w.issue("SelNone");click([0,0,2])
        def choose_surface():
            w.issue("PointsOff");w.issue("SelNone");click([3.5,.5,1.2])
        def wait_ghost(mark,expected_id):
            ghost=w.wait("([m,id])=>b4.calls.slice(m).some(q=>q.preview&&q.op==='read'&&q.ok)&&"
                         "b4.controlGhost().some(n=>n.endsWith(id))?b4.controlGhost():false",[mark,expected_id])
            assert not p.evaluate("m=>b4.calls.slice(m).some(q=>q.op==='execute'&&q.command==='control_edit'&&q.ok)",mark)
            return ghost
        def commit_receipt(mark,expected_id):
            ex=w.wait("m=>b4.calls.slice(m).find(q=>q.op==='execute'&&q.command==='control_edit'&&q.ok)",mark)
            rd=w.receipt(mark,"read",ex["revision"]);assert rd["deltaIds"]==[expected_id],rd
            assert p.evaluate("m=>b4.calls.slice(m).filter(q=>q.op==='execute'&&q.command==='control_edit'&&q.ok).length",mark)==1
            return ex["revision"]
        def history(step):
            m=w.mark();verb="undo" if step=="Control+z" else "redo"
            p.keyboard.press(step);r=w.receipt(m,"execute");assert r["command"]==verb,r
            w.receipt(m,"read",r["revision"]);return r["revision"]
        def native_lattice(revision,n):
            # Only the native UI's passive query is observed; no synthetic responses or direct app calls.
            choose_curve();w.issue("PointsOn");grips("pole",n)
            row=w.wait("([r,n])=>b4.lattices.findLast(x=>x.revision===r&&x.rows.some(y=>y.entityId==='rational-elevated'&&y.dimensions[0]===n))?.rows.find(y=>y.entityId==='rational-elevated')||false",[revision,n])
            assert len(row["controls"])==n and row["source"]=="stored_nurbs",row
            return row
        def drag(pt,expected_id,kind):
            mark=w.mark();x,y=screen(pt)
            p.mouse.move(x,y);p.mouse.down();p.mouse.move(x+25,y-18,steps=5)
            ghost=wait_ghost(mark,expected_id);p.mouse.up()
            revision=commit_receipt(mark,expected_id)
            versions=[history("Control+z"),history("Control+y")]
            return {"kind":kind,"nativeGhost":ghost,"commitRevision":revision,"undoRedo":versions}
        def numeric_pill(name,value):
            # This is a physical button click, then actual keyboard entry into
            # the command bar's seeded value field, not a controller call.
            pill=p.locator(".command-option-pill").filter(has_text=name+"=").first
            expect(pill).to_be_visible()
            pill.click()
            expect(w.field).to_have_value(name+"=")
            w.field.press("End");w.field.press_sequentially(str(value));w.field.press("Enter")
        def typed(command,before,after):
            choose_curve();w.issue("PointsOn");grips("pole",before)
            mark=w.mark()
            if command.startswith("InsertControlPoint "):
                w.issue("InsertControlPoint")
                expect(p.locator(".command-option-pill").filter(has_text="Direction=")).to_have_text("Direction=U")
                numeric_pill("Parameter",0.5)
            else:w.issue(command)
            ghost=wait_ghost(mark,"rational-elevated")
            w.field.press("Enter");rev=commit_receipt(mark,"rational-elevated")
            changed=native_lattice(rev,after)
            undo=history("Control+z");restored=native_lattice(undo,before)
            redo=history("Control+y");again=native_lattice(redo,after)
            assert changed["controls"]==again["controls"]
            return {"command":command,"nativeGhost":ghost,"commitRevision":rev,"undoRedo":[undo,redo],
                    "nativeCounts":[len(changed["controls"]),len(restored["controls"]),len(again["controls"])]}
        def typed_transform(command):
            choose_curve();w.issue("PointsOn");cp=grips("pole",4)
            click(cp[1]["point"]);click(cp[2]["point"],"Shift");selected("pole",2)
            mark=w.mark();w.issue(command);ghost=wait_ghost(mark,"rational-elevated")
            w.field.press("Enter");rev=commit_receipt(mark,"rational-elevated")
            return {"command":command,"nativeGhost":ghost,"commitRevision":rev,
                    "undoRedo":[history("Control+z"),history("Control+y")]}
        try:
            p.evaluate(WITNESS);load(w,fixture,2);p.set_default_timeout(20000);print("fixture loaded",flush=True)
            w.issue("Gumball");expect(p.locator(".command-bar__log-text").filter(has_text="Gumball: OFF.").last).to_be_visible()
            choose_curve();p.keyboard.press("F10");poles=grips("pole",4);print("F10 native grips",poles,flush=True)
            assert poles[0]["point"]==[-5,0,2] and poles[1]["point"]==[-3,2,2.5],poles
            click(poles[0]["point"]);selected("pole",1)
            click(poles[1]["point"],"Shift");selected("pole",2)
            click(poles[0]["point"],"Control");selected("pole",1)
            # Window-select the first two real poles; exclude the other two.
            a=screen(poles[0]["point"]);b=screen(poles[1]["point"])
            start=[min(a[0],b[0])-12,min(a[1],b[1])-12];end=[max(a[0],b[0])+12,max(a[1],b[1])+12]
            p.mouse.move(*start);p.mouse.down();p.mouse.move(*end,steps=5);p.mouse.up();selected("pole",2)
            result["poleSelection"]=["F10","plain","Shift add","Ctrl remove","marquee two"];print("physical selection passed",flush=True)
            result["curveDrag"]=drag(poles[1]["point"],"rational-elevated","two poles");print(result["curveDrag"],flush=True)
            # Start with no selection, then acquire the actual curve by physical post-pick.
            w.issue("PointsOff");w.issue("SelNone");w.issue("PointsOn");click([0,0,2]);grips("pole",4)
            result["emptyPostselection"]=True
            result["insertControlPoint"]=typed("InsertControlPoint Parameter=0.5",4,5);print(result["insertControlPoint"],flush=True)
            result["removeControlPoint"]=typed("RemoveControlPoint Index=2",5,4);print(result["removeControlPoint"],flush=True)
            result["rotatePoles"]=typed_transform("Rotate 12");print(result["rotatePoles"],flush=True)
            result["scalePoles"]=typed_transform("Scale 1.1");print(result["scalePoles"],flush=True)
            choose_curve();w.issue("EditPtOn")
            edits=grips("edit",4)
            assert edits[1]["point"]!=poles[1]["point"],edits
            result["editPtOn"]={"greville":edits[1]["point"],"authoredPole":poles[1]["point"]}
            result["editPointDrag"]=drag(edits[1]["point"],"rational-elevated","Greville edit point");print(result["editPointDrag"],flush=True)
            choose_curve();w.issue("CageEdit");grips("cage",8)
            numeric_pill("UCount",3);cage=grips("cage",12)
            expect(p.locator(".command-option-pill").filter(has_text="UCount=")).to_have_text("UCount=3")
            result["actualCapsules"]={"InsertParameter":0.5,"CageUCount":3,"CageGripCount":12}
            result["cageDrag"]=drag(cage[-1]["point"],"rational-elevated","3D cage corner");print(result["cageDrag"],flush=True)
            choose_surface();w.issue("PointsOn");surf=grips("pole",16)
            result["surfaceDrag"]=drag(surf[5]["point"],"rational-panel_1","surface control pole");print(result["surfaceDrag"],flush=True)
            w.issue("PointsOff")
            saved=out/"edited.tomo3d.json";info=w.save(saved)
            cold=Workbench(pw,url,chrome)
            try:
                load(cold,saved,info["revision"])
                resaved=cold.save(out/"cold-resaved.tomo3d.json")
                assert info["checkpointSha256"]==resaved["checkpointSha256"]
                assert not cold.errors,cold.errors
                result["coldReopen"]={"revision":resaved["revision"],"sha256":resaved["checkpointSha256"]}
            finally:cold.close()
            assert not w.errors,w.errors
            result["chromium"]=w.browser.version
            (out/"result.json").write_text(json.dumps(result,indent=2));print(json.dumps(result,indent=2))
        except Exception:
            print(p.locator(".command-bar").inner_text(),flush=True)
            print(p.evaluate("b4.calls.slice(-12)"),flush=True)
            p.screenshot(path=str(out/"last.png"));raise
        finally:w.close()
if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("--chromium",default=os.getenv("CHROMIUM_PATH"))
    parser.add_argument("--out",type=Path)
    a=parser.parse_args()
    run(a.url,a.chromium,a.out or Path(tempfile.mkdtemp(prefix="tomo-pack3-")))
