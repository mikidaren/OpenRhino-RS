"""Actual native Block instance selection never edits a previously selected light."""
import os,sys,runpy,json
from pathlib import Path
from playwright.sync_api import sync_playwright,expect
Live=runpy.run_path(str(Path(__file__).with_name("wave-m2-workbench.py")))["Live"]
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=["--enable-gpu","--use-angle=d3d11","--disable-software-rasterizer"])
 t=Live(b,sys.argv[1])
 assert t.p.evaluate("expected=>performance.getEntriesByType('resource').some(x=>x.name.endsWith(expected))",os.environ["LIGHT_PROOF_INDEX"])
 t.issue("Line From=0m,0m,0m To=0m,4m,0m");t.committed(0,"line");t.read(1)
 manager=t.p.get_by_role("region",name="Layer Manager")
 if not manager.is_visible():t.p.locator(".right-rail [data-panel=Layers]").click()
 manager.get_by_role("button",name="New Layer",exact=True).click();manager.get_by_role("button",name="Create layer",exact=True).click()
 t.issue("SelAll");m=t.mark();t.issue('ChangeLayer Layer="Layer 01"')
 t.wait("m=>proof.calls.slice(m).some(c=>c.request.op==='read'&&c.reply.result?.documentGraph?.objects?.length===1)",m)
 t.issue("SelAll");m=t.mark();t.issue("Block Name=SceneLightProofBlock")
 expect(t.p.locator(".command-bar__prompt-text")).to_contain_text("insertion base point")
 t.click([0,0,0])
 try:block=t.wait("m=>proof.calls.slice(m).find(c=>c.request.op==='read'&&c.reply.result?.documentGraph?.status==='ready'&&c.reply.result.documentGraph.instances.length===1)",m)
 except Exception:t.dump();raise
 graph=block["reply"]["result"]["documentGraph"];instance=graph["instances"][0]["id"]
 t.issue("PointLight Position=-6m,0m,3m Name=OccurrenceProofLight")
 t.p.evaluate("""()=>proof.lamp=()=>[...proof.frames].find(([,v])=>v.canvas.isConnected)?.[0].getObjectByName('sceneLights')?.children.map(x=>({id:x.userData.lightId,position:x.children.find(c=>c.isLight)?.position.toArray()}))""")
 light=t.wait("()=>proof.lamp()?.length===1&&proof.lamp()[0]")
 inspector=t.p.get_by_role("region",name="Light properties")
 def lamp_selected():
  t.issue("SelLight Name=OccurrenceProofLight");expect(inspector.get_by_role("textbox",name="Name")).to_have_value("OccurrenceProofLight")
 def scope():
  mark=t.mark();t.issue("Make2D View=Top Scale=1:100")
  row=t.wait("m=>proof.calls.slice(m).find(c=>c.request.op==='export_exact'&&c.request.export.format==='make2d'&&c.reply.ok)",mark)
  assert row["request"]["export"]["scope"]["ids"]==[instance],row["request"]["export"]
 def unchanged():
  assert t.p.evaluate("()=>proof.lamp()") == [light]
 lamp_selected()
 t.p.keyboard.down("Shift")
 try:t.click([0,2,0])
 finally:t.p.keyboard.up("Shift")
 expect(inspector).to_have_count(0);scope();unchanged()
 start=t.mark();t.issue("Delete");deleted=t.committed(start,"remove_batch")
 assert deleted["request"]["command"]["targets"]==[{"kind":"instance","id":instance}],deleted["request"]
 removed=t.read(deleted["reply"]["revision"]);assert not removed["documentGraph"]["instances"];unchanged()
 start=t.mark();t.canvas.focus();t.p.keyboard.press("Control+z");undo=t.committed(start,"undo")
 assert t.read(undo["reply"]["revision"])["documentGraph"]["instances"][0]["id"]==instance;unchanged()
 # Real drag marquee around only the rendered Block instance, not lamp.
 lamp_selected();p,q=t.xy([0,0,0]),t.xy([0,4,0]);a=[min(p[i],q[i])-12 for i in (0,1)];z=[max(p[i],q[i])+12 for i in (0,1)]
 t.p.keyboard.down("Shift")
 try:
  t.p.mouse.move(*a);t.p.mouse.down();t.p.mouse.move(*z,steps=12);t.p.mouse.up()
 finally:t.p.keyboard.up("Shift")
 expect(inspector).to_have_count(0);scope();unchanged()
 start=t.mark();t.issue("Move Delta=1m,0,0")
 moved=t.wait("m=>proof.calls.slice(m).find(c=>c.request.op==='execute'&&c.reply.ok)",start)
 assert moved["request"]["command"]["targets"]==[{"kind":"instance","id":instance}],moved["request"]
 assert t.read(moved["reply"]["revision"])["documentGraph"]["instances"][0]["id"]==instance;unchanged()
 assert not t.errors,t.errors
 print("PASS actual native occurrence-only Shift click+marquee, Make2D exact instance scope, Delete/Move leave lamp unchanged",instance,light["id"],flush=True)
 b.close()
