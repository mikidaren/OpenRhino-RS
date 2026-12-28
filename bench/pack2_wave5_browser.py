#!/usr/bin/env python3
"""Production Chromium acceptance for Pack2 Wave5 Rhino surface workflows.

Run from any directory after npm run build and serve apps/desktop/dist:
  CHROMIUM_PATH=/path/to/chromium python bench/pack2_wave5_browser.py \
      http://127.0.0.1:1420 --out /path/to/new-output-dir --cold-reopen

Exact fixture authoring, draft queries, commits and history use the real Rust
Worker. Three.js observers only report drawn residents and project world points
for physical pointer events; they never insert geometry or mutate UI state.
"""
import argparse, hashlib, json, os, re, subprocess, tempfile
from pathlib import Path
from playwright.sync_api import expect, sync_playwright
ROOT=Path(__file__).resolve().parents[1]
from b4_browser import Workbench,make_template

WITNESS=r"""
b4.ghost=()=>{const r=b4.frame?.scene.getObjectByName("exact-native-batch-preview");return r?[...r.children].filter(o=>o.name.startsWith("preview-body:")).map(o=>o.name):[]};
"""
def run(url, chrome, out, cold_reopen):
  out.mkdir(parents=True,exist_ok=True)
  seed=out/"seed.json"
  subprocess.run(["node",str(Path(__file__).with_name("pack2_wave5_fixture.mjs")),str(ROOT/"apps/desktop/src/api/generated"),str(seed)],check=True)
  with sync_playwright() as pw:
    template=make_template(pw,url,chrome,out)
    fixture=out/"surface-wave5-contract.tomo3d.json"
    fixture.write_text(json.dumps({**template,**json.loads(seed.read_text())}))
    w=Workbench(pw,url,chrome)
    p=w.page
    dist=ROOT/"apps/desktop/dist/assets"
    results={"artifacts":{file.name:hashlib.sha256(file.read_bytes()).hexdigest() for pat in ("prism_bg-*.wasm","kernelSession.worker-*.js") for file in dist.glob(pat)}}
    assert len(results["artifacts"])==2,results
    main=re.search(r'assets/(index-[a-zA-Z0-9_-]+\.js)',dist.parent.joinpath("index.html").read_text())
    assert main,"Production entry bundle not found"
    results["artifacts"][main.group(1)]=hashlib.sha256(dist.joinpath(main.group(1)).read_bytes()).hexdigest()
    try:
      p.evaluate(WITNESS)
      results["load"]=w.load(fixture,6)
      w.fit(top=True)
      print("loaded & top",results["load"]["revision"],flush=True)
      p.set_default_timeout(20000)
      w.issue("Gumball")
      expect(p.locator(".command-bar__log-text").filter(has_text="Gumball: OFF.").last).to_be_visible()
      def mouse(world,action="click"):
        pos=p.evaluate("v=>b4.world(v)",world)
        assert pos and all(n>0 for n in pos),pos
        getattr(p.mouse,action)(*pos)
        return pos
      def command_log(value):
        return p.locator(".command-bar__log-text").filter(has_text=value)
      def preview(mark,count=1):
        ev=w.wait("([m,n])=>b4.ghost().length===n && b4.calls.slice(m).some(q=>q.preview&&q.op==='read'&&q.ok) ? b4.ghost() : false",[mark,count])
        assert not p.evaluate("m=>b4.calls.slice(m).some(q=>q.op==='execute'&&!['preview','cancel_preview'].includes(q.command)&&q.ok)",mark)
        return ev
      def commit(mark,updated,removed=0,physical=False):
        if physical:p.keyboard.press("Enter")
        else:w.field.press("Enter")
        ex=w.wait("m=>b4.calls.slice(m).find(q=>q.op==='execute'&&q.command==='extra_surface_op')",mark)
        assert ex["ok"],ex
        rd=w.receipt(mark,"read",ex["revision"])
        assert rd["rows"]==updated and (rd.get("removedRows") or 0)==removed,rd
        expect(p.locator(".command-bar__options-name")).to_have_count(0,timeout=10000)
        return {"committed":ex["revision"],"outputs":rd["deltaIds"],"removed":removed}
      def undo_then_redo(name,record):
        versions=[]
        for key,verb in (("Control+z","undo"),("Control+y","redo")):
          mark=w.mark();p.keyboard.press(key);ev=w.receipt(mark,"execute");r=w.receipt(mark,"read",ev["revision"])
          assert ev["command"]==verb,ev
          versions.append(r["revision"])
        record["undoRedoVersions"]=versions;results[name]=record;print(name,record,flush=True)
      def begin(name,txt=None):
        w.issue("SelNone")
        mark=w.mark()
        w.issue(name)
        if txt:expect(p.locator(".command-bar").get_by_text(txt,exact=False).first).to_be_visible(timeout=15000)
        return mark
      mark=begin("MatchSrf Continuity=G2 Average=Yes")
      x1=mouse([2,1.5,0]);x2=mouse([2.34,1.5,0.2]);print("match physical edges",x1,x2,flush=True)
      expect(p.locator(".command-option-pill").filter(has_text="__selecting")).to_have_count(0)
      print("match preview",preview(mark,2),flush=True);row=commit(mark,2,physical=True)
      assert sorted(row["outputs"])==["match-a_1","match-b_1"],row
      undo_then_redo("MatchSrf",row)
      w.issue("SelNone")
      start=p.evaluate("v=>b4.world(v)",[-6.4,3.45,0]);end=p.evaluate("v=>b4.world(v)",[-1.6,-.45,0])
      p.mouse.move(*start);p.mouse.down();p.mouse.move(*end,steps=6);p.mouse.up()
      mark=w.mark();w.issue("MergeSrf Smooth=Yes");print("merge preview",preview(mark),flush=True)
      row=commit(mark,1,removed=2)
      undo_then_redo("MergeSrf",row)
      mark=begin("Rebuild UCount=6 VCount=5 UDegree=3 VDegree=3")
      mouse([1,1.5,0]);preview(mark)
      row=commit(mark,1,physical=True);assert row["outputs"]==["match-a_1"],row
      undo_then_redo("Rebuild",row)
      mark=begin("ChangeDegree UDegree=4 VDegree=4")
      mouse([1,1.5,0]);preview(mark)
      row=commit(mark,1,physical=True);assert row["outputs"]==["match-a_1"],row
      undo_then_redo("ChangeDegree",row)
      mark=begin("MoveFace _ToBoundary")
      mouse([-3,-3,2]);mouse([1,-3,4]);preview(mark)
      row=commit(mark,1,physical=True);assert row["outputs"]==["move-target"],row
      undo_then_redo("MoveFaceToBoundary",row)
      mark=begin("MoveFace _ToBoundary")
      mouse([-3,-3,4]);w.issue("Point=0,-3,3");preview(mark)
      row=commit(mark,1);assert row["outputs"]==["move-target"],row
      undo_then_redo("MoveFaceToPoint",row)
      mark=begin("Heightfield Height=1250mm UCount=5 VCount=6")
      mouse([2.6,-3.0,0]);mouse([4.6,-.9,0],"move");before=preview(mark)
      mouse([4.6,-.9,0]);preview(mark)
      row=commit(mark,1,physical=True);row["drawnPreview"]=before;undo_then_redo("Heightfield",row)
      mark=begin("CurvatureAnalysis")
      for label in ("Mean","Minimum","Maximum","Gaussian","Zebra","Off"):
        # Use the actual clickable option capsules, not direct calls.
        p.locator(".command-bar").get_by_role("button",name=label,exact=False).first.click()
        expect(command_log("Surface analysis: off." if label=="Off" else "Zebra surface analysis." if label=="Zebra" else "Curvature analysis: "+label.lower()+".").last).to_be_visible(timeout=15000)
      assert not p.evaluate("m=>b4.calls.slice(m).some(q=>q.op==='execute'&&!['preview','cancel_preview'].includes(q.command)&&q.ok)",mark)
      expect(p.locator(".vp-display-badge").first).to_have_text("Shaded",timeout=15000)
      results["analysisLiveOptions"]=["Mean","Minimum","Maximum","Gaussian","Zebra","Off"]
      assert not w.errors,w.errors
      results["chromium"]=w.browser.version
      if cold_reopen:
        saved=out/"pack2-wave5-edited.tomo3d.json"
        saved_info=w.save(saved)
        cold=Workbench(pw,url,chrome)
        try:
          revived=cold.load(saved,6)
          assert revived["revision"]==saved_info["revision"]==27,revived
          resaved=cold.save(out/"pack2-wave5-cold-resaved.tomo3d.json")
          assert saved_info["checkpointSha256"]==resaved["checkpointSha256"],resaved
          assert not cold.errors,cold.errors
          results["coldReopen"]={**revived,"checkpointSha256":resaved["checkpointSha256"]}
        finally:cold.close()
      print(json.dumps(results,indent=2),flush=True)
      (out/"result.json").write_text(json.dumps(results,indent=2))
    except Exception:
      print("workbench bottom",p.locator(".command-bar").inner_text()[-3500:],flush=True)
      print("worker tail",p.evaluate("b4.calls.slice(-16)"),flush=True)
      p.screenshot(path=str(out/"last.png"))
      raise
    finally:w.close()
if __name__=="__main__":
  parser=argparse.ArgumentParser(description=__doc__)
  parser.add_argument("url",help="Loopback URL serving the verified production dist")
  parser.add_argument("--chromium",default=os.getenv("CHROMIUM_PATH"))
  parser.add_argument("--out",type=Path)
  parser.add_argument("--cold-reopen",action="store_true",help="Also save and cold-reopen the edited native file")
  args=parser.parse_args()
  run(args.url,args.chromium,args.out or Path(tempfile.mkdtemp(prefix="tomo-pack2-wave5-")),args.cold_reopen)
