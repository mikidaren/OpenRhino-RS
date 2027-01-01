"""Real native document, lights as first operation, host-vs-kernel Undo, and cold reopen."""
import os,sys,runpy,json,math
from pathlib import Path
from playwright.sync_api import sync_playwright,expect
Live=runpy.run_path(str(Path(__file__).with_name("wave-m2-workbench.py")))["Live"]
with sync_playwright() as pw:
 b=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=["--enable-gpu","--use-angle=d3d11","--disable-software-rasterizer"])
 t=Live(b,sys.argv[1])
 def attach(t):
  t.p.evaluate("""()=>proof.lightRows=()=>{const scene=[...proof.frames].find(([,v])=>v.canvas.isConnected)?.[0];return scene?.getObjectByName('sceneLights')?.children.map(h=>{const l=h.children.find(x=>x.isLight);return {id:h.userData.lightId,kind:h.userData.lightKind,position:l.position.toArray(),visible:l.visible,intensity:l.intensity,pickable:h.userData.lightPickable};})??[];}""")
 def rows(n):return t.wait("n=>proof.lightRows().length===n&&proof.lightRows()||n===0&&proof.lightRows().length===0&&[]",n)
 def no_execute(start):
  assert not t.p.evaluate("m=>proof.calls.slice(m).some(c=>c.request.op==='execute'&&c.reply.ok)",start)
 def native_box(command,rev):
  m=t.mark();t.issue(command);ack=t.wait("m=>proof.calls.slice(m).find(c=>c.request.op==='execute'&&['box','box_mm'].includes(c.request.command?.type)&&c.reply.ok)",m)
  assert ack["reply"]["revision"]==rev;return t.read(rev)
 def save(name):
  with t.p.expect_download(timeout=60000) as dl:t.issue("Save File="+name)
  return Path(dl.value.path()).read_bytes()
 def lights_saved(name):
  payload=json.loads(save(name));return payload
 def host_undo(n):
  m=t.mark();t.canvas.focus();t.p.keyboard.press("Control+z");r=rows(n);no_execute(m);return r
 def host_redo(n):
  m=t.mark();t.canvas.focus();t.p.keyboard.press("Control+y");r=rows(n);no_execute(m);return r
 def close(a,b):assert math.dist(a,b)<1e-6,(a,b)
 attach(t)
 assert t.p.evaluate("expected=>performance.getEntriesByType('resource').some(x=>x.name.endsWith(expected))",os.environ["LIGHT_PROOF_INDEX"])
 # No object before the first light. A real blank native owner must be opened.
 m=t.mark();t.issue('PointLight Position=-5m,0m,3m Name=FirstLamp Intensity=3 Enabled=Yes')
 r=rows(1);first_id=r[0]["id"];close(r[0]["position"],[-5,0,3]);no_execute(m)
 view0=t.read(0);assert view0["undoDepth"]==0 and not view0["views"]
 box1=native_box('Box Width=3m Depth=3m Height=2m',1)
 assert box1["undoDepth"]==1 and len(box1["views"])==1
 t.issue('Spotlight Position=5m,1m,4m Target=1m,1m,0m Name=SecondLamp Intensity=4')
 rs=rows(2);second_id=rs[1]["id"]
 # Mixed-selection protection: physical light source click after native SelAll.
 t.issue('SelAll')
 t.p.locator('[data-osnap-mode=disable]').check()
 t.click([-5,0,3])
 panel=t.p.get_by_role("region",name="Light properties")
 expect(panel.get_by_role("textbox",name="Name")).to_have_value("FirstLamp")
 m=t.mark();t.issue('Move Delta=1m,2m,3m');t.wait("id=>proof.lightRows().find(l=>l.id===id)?.position.join(',')==='-4,2,6'",first_id);no_execute(m)
 # Actual property editor commits one host change, no native transaction.
 intensity=panel.get_by_role("textbox",name="Intensity")
 m=t.mark();intensity.fill("9");intensity.press("Enter");t.wait("id=>proof.lightRows().find(l=>l.id===id)?.intensity===9",first_id);no_execute(m)
 m=t.mark();t.issue("Delete");rows(1);no_execute(m)
 assert t.read(1)["views"]==box1["views"]
 host_undo(2);restored=[r for r in rows(2) if r["id"]==first_id][0];close(restored["position"],[-4,2,6]);assert restored["intensity"]==9
 # Property and move are separate host undo steps.
 m=t.mark();t.canvas.focus();t.p.keyboard.press("Control+z");t.wait("id=>proof.lightRows().find(l=>l.id===id)?.intensity===3",first_id);no_execute(m)
 m=t.mark();t.canvas.focus();t.p.keyboard.press("Control+z");t.wait("id=>proof.lightRows().find(l=>l.id===id)?.position.join(',')==='-5,0,3'",first_id);no_execute(m)
 # Undo second lamp, then native Box, then first pre-Box light.
 host_undo(1)
 m=t.mark();t.canvas.focus();t.p.keyboard.press("Control+z");assert t.committed(m,"undo")["reply"]["revision"]==2
 assert t.read(2)["undoDepth"]==0;rows(1)
 host_undo(0)
 # Redo first host lamp, native Box, second host lamp.
 host_redo(1)
 m=t.mark();t.canvas.focus();t.p.keyboard.press("Control+y");assert t.committed(m,"redo")["reply"]["revision"]==3
 assert t.read(3)["undoDepth"]==1;host_redo(2)
 print("PASS first light native revision0 -> Box -> second light; physical light vs native SelAll, move/property/delete and ordered native/host Undo/Redo",flush=True)
 # Save actual native model with lights, independently cold-open it.
 raw=save("light-authority-proof.tomo3d.json")
 archive=Path(os.environ["LIGHT_PROOF_OUT"])/"light-authority-proof.tomo3d.json";archive.write_bytes(raw)
 doc=json.loads(raw);assert doc["kernelRevision"]==3 and doc["kernelCheckpoint"]
 lights=doc["projectMetadata"]["lights"];assert len(lights)==2 and lights[0]["id"]==first_id and lights[1]["id"]==second_id
 t.p.close()
 t=Live(b,sys.argv[1]);attach(t)
 t.p.locator('input[type=file][accept*=".3dm"]').set_input_files({"name":"light-authority-proof.tomo3d.json","mimeType":"application/json","buffer":raw})
 t.wait("()=>proof.calls.some(c=>c.request.op==='stage_open'&&c.reply.ok)")
 restored=rows(2);assert [l["id"] for l in restored]==[first_id,second_id];close(restored[0]["position"],[-5,0,3])
 read=t.wait("()=>proof.calls.find(c=>c.request.op==='stage_open'&&c.reply.ok)").get("reply")
 rev=read["revision"];live=t.read(rev);assert live["undoDepth"]==1 and len(live["views"])==1
 assert live["views"]==box1["views"]
 resaved=json.loads(save("reopened-light-proof.tomo3d.json"));assert resaved["kernelCheckpoint"]==doc["kernelCheckpoint"];assert resaved["projectMetadata"]["lights"]==lights
 m=t.mark();t.issue("SelLight Name=FirstLamp");expect(t.p.get_by_role("region",name="Light properties").get_by_role("textbox",name="Name")).to_have_value("FirstLamp");t.issue("Delete");rows(1);no_execute(m);assert t.read(rev)["views"]==live["views"]
 print("PASS actual native save/cold open preserved both light IDs and one BRep; post-reopen light delete only",flush=True)
 # Light layer is an actual layer mask, not a geometry ID or phantom mesh.
 def layer_panel():
  manager=t.p.get_by_role("region",name="Layer Manager")
  if not manager.is_visible():t.p.locator(".right-rail [data-panel=Layers]").click()
  return manager
 manager=layer_panel()
 manager.get_by_role("button",name="Set current layer: Layer 01").click()
 t.issue('PointLight Position=-3m,1m,4m Name=LayerLamp');r=rows(2);layer_id=r[-1]["id"]
 t.issue("SelNone");manager=layer_panel()
 manager.get_by_role("button",name="Hide layer Layer 01").click();rows(1)
 manager.get_by_role("button",name="Show layer Layer 01").click();rows(2)
 manager.get_by_role("button",name="Lock layer Layer 01").click()
 t.wait("id=>proof.lightRows().find(l=>l.id===id)?.pickable===false",layer_id)
 t.issue("SelLight Name=LayerLamp");expect(t.log).to_contain_text("no matching editable light")
 manager=layer_panel();manager.get_by_role("button",name="Unlock layer Layer 01").click()
 t.wait("id=>proof.lightRows().find(l=>l.id===id)?.pickable===true",layer_id)
 t.issue("SelLight Name=LayerLamp");expect(t.p.get_by_role("region",name="Light properties").get_by_role("textbox",name="Name")).to_have_value("LayerLamp")
 print("PASS actual layer hide/show and lock/unlock masks for a real authored scene light",flush=True)
 # An object's own hide/lock can be reversed without changing layer masks.
 m=t.mark();t.issue("Hide");rows(1);no_execute(m)
 t.issue("Lights");expect(t.log).to_contain_text("ShowLights/UnlockLights")
 t.issue("ShowLights Name=LayerLamp");rows(2);no_execute(m)
 host_undo(1);host_redo(2)
 t.issue("SelLight Name=LayerLamp");t.issue("Lock")
 t.wait("id=>proof.lightRows().find(l=>l.id===id)?.pickable===false",layer_id)
 t.issue("UnlockLights Name=LayerLamp")
 t.wait("id=>proof.lightRows().find(l=>l.id===id)?.pickable===true",layer_id)
 t.canvas.focus();t.p.keyboard.press("Control+z");t.wait("id=>proof.lightRows().find(l=>l.id===id)?.pickable===false",layer_id)
 t.canvas.focus();t.p.keyboard.press("Control+y");t.wait("id=>proof.lightRows().find(l=>l.id===id)?.pickable===true",layer_id)
 t.issue("SelLight Name=LayerLamp");t.issue("Move Delta=0,0,1m");t.wait("id=>proof.lightRows().find(l=>l.id===id)?.position.join(',')==='-3,1,5'",layer_id)
 t.issue("Delete");rows(1);no_execute(m)
 print("PASS direct light Hide/ShowLights, Lock/UnlockLights, Undo/Redo and restored edit/delete",flush=True)

 # A different truly native project with no light metadata must not inherit lights.
 other=Live(b,sys.argv[1]);mark=other.mark();other.issue("Box Width=2m Depth=2m Height=2m");other.committed(mark,"box");other.read(1)
 with other.p.expect_download() as download:other.issue("Save File=no-lights-native.tomo3d.json")
 blank_lights=Path(download.value.path()).read_bytes();assert not json.loads(blank_lights)["projectMetadata"].get("lights")
 other.p.close()
 t.p.on("dialog",lambda d:d.accept() if d.type=="confirm" else d.dismiss())
 t.issue("New");rows(0)
 mark=t.mark();t.p.locator('input[type=file][accept*=".3dm"]').set_input_files({"name":"no-lights-native.tomo3d.json","mimeType":"application/json","buffer":blank_lights})
 t.wait("m=>proof.calls.slice(m).some(c=>c.request.op==='stage_open'&&c.reply.ok)",mark);rows(0)
 assert len(t.read(1)["views"])==1
 assert not json.loads(save("new-project-no-lights.tomo3d.json"))["projectMetadata"].get("lights")
 print("PASS different no-light native project does not inherit old lights",flush=True)
 assert not t.errors,t.errors
 b.close()
