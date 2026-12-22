"""Native-receipt Chromium witness for mixed exact viewport editing."""
import json
import os
import re
import runpy
import sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

url=sys.argv[1]
assert urlsplit(url).hostname in {"localhost","127.0.0.1","::1"}
root=Path(os.environ.get("TOMO_PROOFS",str(Path(__file__).resolve().parent)))
observe=runpy.run_path(str(root/"exact-interactions.py"))["OBSERVE"]
extra="""
proof.space=()=>[...proof.frames.entries()].find(([,x])=>x.canvas.isConnected);
proof.xy=xyz=>{
  const [, {canvas,camera,vp}]=proof.space();
  const r=canvas.getBoundingClientRect(),p=camera.position.clone().set(...xyz).project(camera);
  return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height];
};
proof.ghosts=()=>{
  const [scene]=proof.space();
  const out=[];
  scene.traverseVisible(o=>{if(/^(preview_(mesh|curve|guide)_)/.test(o.name))out.push(o.name);});
  return out;
};
proof.gizmo=()=>{
 const [scene]=proof.space();
 const ball=scene.getObjectByName('RhinoGumball');
 if(!ball?.visible)return;
 let handle;
 ball.traverseVisible(o=>{if(o.userData?.rhinoHandle?.kind==='move'&&o.userData.rhinoHandle.axisIndex===0)handle=o;});
 if(!handle)return;
 const xyz=o=>o.getWorldPosition(o.position.clone()).toArray();
 return {tip:proof.xy(xyz(handle)),origin:proof.xy(xyz(ball)),pivot:xyz(ball)};
};
proof.selected=()=>{
 const [scene]=proof.space(),out={curve:0,body:0};
 scene.traverseVisible(o=>{
   const c=o.material?.color?.getHex();
   if(o.isLine&&c===0x11bde8)out.curve++;
   if(o.isMesh&&c===0xffd43b)out.body++;
 });
 return out;
};
"""
cases=set(sys.argv[2:]) or {"remove","gumball","transform","array","selection-keys"}
with sync_playwright() as pw:
 browser=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
 page=browser.new_page(viewport={"width":1600,"height":950},locale="en-US")
 page.add_init_script(observe+extra)
 page.set_default_timeout(17000)
 errors=[]
 page.on("pageerror",lambda e:errors.append(str(e)))
 field=page.locator(".command-bar__input")
 canvas=page.locator(".viewport3d canvas").first
 prompt=page.locator(".command-bar__prompt-text")
 def wait(fn,p=None): return page.wait_for_function(fn,arg=p).json_value()
 def mark(): return page.evaluate("proof.calls.length")
 def issue(v):
    if field.evaluate("el=>el.readOnly"):
      field.focus();field.evaluate("""(el,t)=>{el.select();const d=new DataTransfer();d.setData('text/plain',t);
        el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""",v)
      expect(field).to_have_value(v)
    else: field.fill(v)
    field.press("Enter")
 def xy(x,y,z=0): return page.evaluate("p=>proof.xy(p)",[x,y,z])
 def click(p): page.mouse.click(*xy(*p))
 def hover(p): page.mouse.move(*xy(*p))
 def event(start,name):
    return wait("([m,n])=>proof.calls.slice(m).find(c=>c.request.command?.type===n&&c.reply.ok)",[start,name])
 def model(rev):
    return wait("""r=>{
      const snapshots=new Map();
      for(const c of proof.calls){
        const {request:q,reply:p}=c;
        if(q.op!=='read'||q.previewLease||q.entityId||q.entityIds||!p.ok)continue;
        const {baseRevision,removedEntityIds,views}=p.result;
        if(baseRevision!==undefined&&!snapshots.has(baseRevision))throw Error('missing committed display base');
        const rows=new Map(baseRevision===undefined?[]:snapshots.get(baseRevision));
        for(const id of removedEntityIds??[])rows.delete(id);
        for(const row of views)rows.set(row.entityId,row.display);
        snapshots.set(p.revision,rows);
      }
      return snapshots.has(r)?Object.fromEntries(snapshots.get(r)):null;
    }""",rev)
 def undo(before_rev, before):
    start=mark();canvas.focus();page.keyboard.press("Control+z")
    rev=event(start,"undo")["reply"]["revision"]
    assert rev==before_rev+1,(rev,before_rev)
    assert model(rev)==before
    return rev
 def scene():
    page.goto(url,wait_until="domcontentloaded");canvas.wait_for();wait("()=>!!proof.space()")
    p=mark();issue("Box Width=4m Depth=4m Height=4m")
    box=event(p,"box")["request"]["command"]["id"]
    p=mark();issue("Line From=-8m,-5m,0m To=-3m,-5m,0m")
    first=event(p,"line")["request"]["command"]["id"]
    p=mark();issue("Line From=4m,4m,0m To=9m,4m,0m")
    second=event(p,"line")["request"]["command"]["id"]
    p=mark()
    page.locator('[data-slot-id="surface-creation"] .rhino-left-palette__corner').click()
    action=page.locator('[data-flyout-group="surface-creation"] [data-row="2"][data-column="2"] .rhino-left-palette__action')
    expect(action).to_be_enabled();action.click()
    expect(page.locator(".command-bar__log-text").last).to_contain_text("Start of plane edge")
    for point in ("-8m,1m,0m","-4m,1m,0m","-4m,4m,0m"):issue(point)
    sheet=wait("m=>proof.calls.slice(m).find(c=>c.request.op==='planar_srf'&&c.reply.ok)",p)
    views=model(sheet["reply"]["revision"])
    assert set(views)>={box,first,second} and len(views)==4,views.keys()
    disable=page.locator("[data-osnap-dock]").get_by_role("checkbox",name="Disable",exact=True)
    if disable.is_visible():disable.check()
    issue("SnapSize Size=1")
    grid=page.locator(".rhino-aid-toggle").filter(has_text=re.compile(r"^Grid Snap(?:\s|$)")).first
    if grid.get_attribute("aria-pressed")!="true":grid.click()
    expect(grid).to_have_attribute("aria-pressed","true")
    return sheet["reply"]["revision"],views,first
 def marquee():
    pts=[xy(x,y,z) for x in (-9,10) for y in (-6,6) for z in (-2,2)]
    a=[min(p[0] for p in pts)-13,min(p[1] for p in pts)-13]
    b=[max(p[0] for p in pts)+13,max(p[1] for p in pts)+13]
    page.mouse.move(*a);page.mouse.down();page.mouse.move(*b,steps=10);page.mouse.up()
    wait("()=>{const x=proof.selected();return x.curve===2&&x.body===2;}")
 def verify_edit(start, typ, rev, before, key="targets"):
    ack=event(start,typ);cmd=ack["request"]["command"]
    ids=[(r["source"] if key=="copies" else r)["id"] for r in cmd[key]]
    assert sorted(ids)==sorted(before),cmd
    assert ack["reply"]["revision"]==rev+1,ack
    return ack,model(rev+1)
 if "remove" in cases:
    rev,before,_=scene();marquee()
    start=mark();page.keyboard.press("Delete")
    ack,after=verify_edit(start,"remove_batch",rev,before)
    assert after=={}
    undo(rev+1,before)
    print("PASS native RemoveBatch: 2 curves + 1 open sheet + 1 solid removed/restored in one Ctrl+Z",flush=True)
 if "gumball" in cases:
    rev,before,first=scene()
    for copy in (False,True):
      click([-5,-5,0]); giz=wait("()=>{const g=proof.gizmo();return g&&Math.abs(g.pivot[0]+5.5)<.02&&Math.abs(g.pivot[1]+5)<.02?g:false;}")
      assert abs(giz["pivot"][0]+5.5)<.02 and abs(giz["pivot"][1]+5)<.02,giz
      c,h=giz["origin"],giz["tip"]
      v=[h[0]-c[0],h[1]-c[1]]
      a=[c[0]+1.22*v[0],c[1]+1.22*v[1]]
      b=[a[0]+1.65*v[0],a[1]+1.65*v[1]]
      start=mark()
      page.mouse.move(*a)
      if copy:page.keyboard.down("Alt")
      page.mouse.down()
      assert page.evaluate("()=>[...document.querySelectorAll('.viewport3d,.viewport3d *')].some(e=>e.style.cursor==='grabbing')")
      page.mouse.move(*b,steps=10)
      page.mouse.up()
      if copy:page.keyboard.up("Alt")
      ack=event(start,"copy_batch" if copy else "transform_batch")
      cmd=ack["request"]["command"]; targets=[r["source"] for r in cmd["copies"]] if copy else cmd["targets"]
      assert targets==[{"kind":"entity","id":first}],cmd
      assert ack["reply"]["revision"]==rev+1,ack
      after=model(rev+1)
      assert len(after)==len(before)+(1 if copy else 0),after.keys()
      assert (after[first]==before[first])==copy
      rev=undo(rev+1,before)
    print("PASS single-curve Gumball shows correct center; physical drag and Alt copy commit native batches, one undo each",flush=True)
 if "selection-keys" in cases:
    rev,before,first=scene()
    def selected(curves,bodies):
      wait("([c,b])=>{const s=proof.selected();return s.curve===c&&s.body===b;}",[curves,bodies])
    def held(key,operation):
      page.keyboard.down(key)
      try:operation()
      finally:page.keyboard.up(key)
    def box_around(a,b):
      pts=[xy(*a),xy(*b)]
      p=[min(v[i] for v in pts)-12 for i in (0,1)]
      q=[max(v[i] for v in pts)+12 for i in (0,1)]
      page.mouse.move(*p);page.mouse.down();page.mouse.move(*q,steps=8);page.mouse.up()
    a,b,sheet=[-5,-5,0],[7,4,0],[-6,2.5,0]
    page.keyboard.press("Escape");selected(0,0)
    click(a);selected(1,0)
    held("Shift",lambda:click(b));selected(2,0)
    held("Shift",lambda:click(sheet));selected(2,1)
    held("Control",lambda:click(a));selected(1,1)
    held("Control",lambda:click(sheet));selected(1,0)
    held("Control",lambda:click(sheet));selected(1,0)
    page.keyboard.press("Escape");selected(0,0)
    click(a);selected(1,0)
    held("Shift",lambda:box_around([4,4,0],[9,4,0]));selected(2,0)
    held("Control",lambda:box_around([-8,-5,0],[-3,-5,0]));selected(1,0)
    page.keyboard.press("Escape");selected(0,0)
    held("Control",lambda:held("Shift",lambda:click(sheet)))
    wait("()=>!!proof.space()[0].getObjectByName('exact-selected-face')")
    selected(0,0)
    assert model(rev)==before
    page.keyboard.press("Escape");selected(0,0)
    start=mark();issue("Move")
    click(a);selected(1,0)
    held("Shift",lambda:click(sheet));selected(1,1)
    held("Control",lambda:click(sheet));selected(1,0)
    page.keyboard.press("Enter")
    click([0,0,0]);hover([0,7,0]);wait("()=>proof.ghosts().length>0")
    click([0,7,0])
    move=event(start,"transform_batch")
    assert move["request"]["command"]["targets"]==[{"kind":"entity","id":first}],move
    undo(rev+1,before)
    print("PASS physical Shift adds, Ctrl subtracts via clicks and marquee, including Move postselect; Ctrl+Shift isolates a face",flush=True)
 if "transform" in cases:
    rev,before,_=scene()
    for name,next_points,typ in (
      ("Move",[[0,0,0],[0,7,0]],"transform_batch"),
      ("Copy",[[0,0,0],[0,9,0]],"copy_batch"),
      ("Scale1D",[[0,0,0],[4,0,0],[8,0,0]],"transform_batch"),
    ):
      marquee();start=mark();issue(name)
      for q in next_points[:-1]:click(q)
      hover(next_points[-1]);wait("()=>proof.ghosts().length>0")
      assert not page.evaluate("""([m,t])=>proof.calls.slice(m).some(c=>c.request.command?.type===t&&c.reply.ok)""",[start,typ])
      click(next_points[-1])
      if name=="Copy":page.keyboard.press("Enter")
      ack,after=verify_edit(start,typ,rev,before,"copies" if name=="Copy" else "targets")
      assert len(after)==len(before)*(2 if name=="Copy" else 1)
      if name=="Scale1D":
        spec=ack["request"]["command"]["transform"]
        assert spec["kind"] in ("scale","scale_reference"),spec
        assert spec.get("factors",{"x":spec.get("target_length",16)/spec.get("reference_length",8)})["x"]==2,spec
      rev=undo(rev+1,before)
    print("PASS mixed physical Move, Copy, three-point Scale1D with ghost and atomic Undo",flush=True)
 if "array" in cases:
    rev,before,_=scene();marquee();start=mark();issue("ArrayLinear");issue("3");click([0,0,0]);hover([0,8,0])
    wait("()=>proof.ghosts().length>0")
    assert not page.evaluate("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='array_batch')",start)
    click([0,8,0])
    preview=event(start,"preview")
    cmd=preview["request"]["command"]["edit"]
    assert cmd["type"]=="array_batch" and sorted(t["id"] for t in cmd["targets"])==sorted(before),cmd
    assert cmd["pattern"]=={"kind":"linear","copies":2,"world_step":{"x":0,"y":8,"z":0}},cmd
    output_ids=[d["entity_id"] for d in cmd["outputs"]]
    painted=wait("m=>proof.calls.slice(m).find(c=>c.request.entityIds&&c.request.previewLease&&c.reply.ok)",start)
    assert painted["request"]["entityIds"]==output_ids
    assert sorted(v["entityId"] for v in painted["reply"]["result"]["views"])==sorted(output_ids)
    page.keyboard.press("Enter"); page.mouse.wheel(0,400)
    ack=event(start,"commit_preview")
    assert ack["reply"]["revision"]==rev+1
    assert sorted(ack["reply"]["result"]["reply"]["output"]["change"]["upserted"])==sorted(output_ids)
    after=model(rev+1)
    assert len(after)==12,after.keys()
    undo(rev+1,before)
    print("PASS mixed ArrayLinear two-point vector, real preview, eight copies, one undo",flush=True)
 assert not errors,errors
