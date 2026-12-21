"""Chromium witness for real WASM block definition, linked inserts and shared exact-line edits."""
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
proof.lines=()=>{
  const graph=proof.space()[0].getObjectByName('Exact native block instances');
  return graph?.children.map(block=>{
    let end; block.traverseVisible(o=>{
      if(o.isLine && !o.isLineSegments) {
        const p=o.geometry.getAttribute('position');
        const v=o.position.clone().fromBufferAttribute(p,p.count-1);
        end=o.localToWorld(v).toArray().map(v=>Math.round(v*1e6)/1e6);
      }
    }); return end;
  }).filter(Boolean).sort((a,b)=>a[1]-b[1]) ?? [];
};
"""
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
 def issue(text): field.fill(text);field.press("Enter")
 def mark(): return page.evaluate("proof.calls.length")
 def click(p): page.mouse.click(*page.evaluate("p=>proof.xy(p)",p))
 def edit(start,name):
    return wait("""([m,n])=>proof.calls.slice(m).find(c=>c.request.command?.type==='document_edit'&&
      c.request.command.edit.kind==='block'&&c.request.command.edit.edit.operation===n&&c.reply.ok)""",[start,name])
 def endpoints(values):
    return wait("(v)=>JSON.stringify(proof.lines())===JSON.stringify(v) && proof.lines()",values)
 page.goto(url,wait_until="domcontentloaded");canvas.wait_for();wait("()=>!!proof.space()")
 start=mark();issue("Line From=-8m,-5m,0m To=-3m,-5m,0m")
 wait("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='line'&&c.reply.ok)",start)
 if "mixed" in sys.argv[2:]:
    start=mark();issue("Box Width=2m Depth=2m Height=2m")
    wait("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='box'&&c.reply.ok)",start)
 disable=page.locator("[data-osnap-dock]").get_by_role("checkbox",name="Disable",exact=True)
 if disable.is_visible():disable.check()
 issue("SnapSize Size=1")
 grid=page.locator(".rhino-aid-toggle").filter(has_text=re.compile(r"^Grid Snap(?:\s|$)")).first
 if grid.get_attribute("aria-pressed")!="true":grid.click()
 if "mixed" in sys.argv[2:]:
    corners=page.evaluate("pts=>pts.map(p=>proof.xy(p))",[
      [x,y,z] for x in (-9,2) for y in (-6,2) for z in (-2,2)
    ])
    a=[min(p[0] for p in corners)-12,min(p[1] for p in corners)-12]
    b=[max(p[0] for p in corners)+12,max(p[1] for p in corners)+12]
    page.mouse.move(*a);page.mouse.down();page.mouse.move(*b,steps=10);page.mouse.up()
 else:click([-5,-5,0])
 start=mark();issue("Block")
 expect(prompt).to_contain_text("world origin")
 click([0,0,0]);expect(prompt).to_contain_text("block name")
 assert not page.evaluate("m=>proof.calls.slice(m).some(c=>c.request.command?.edit?.kind==='block')",start)
 issue("Entry")
 definition=edit(start,"define")["request"]["command"]["edit"]["edit"]["definition"]
 assert len(definition["members"])==(2 if "mixed" in sys.argv[2:] else 1),definition
 first=edit(start,"insert")["request"]["command"]["edit"]["edit"]["instance"]
 assert first["definition"]==definition["id"]
 endpoints([[-3,-5,0]])
 for y in (8,16):
    start=mark();issue("Insert");expect(prompt).to_contain_text("existing definition");issue("Entry")
    expect(prompt).to_contain_text("insertion point");issue(f"0m,{y}m,0m")
    expect(prompt).to_contain_text("scale");issue("1");expect(prompt).to_contain_text("rotation");issue("0")
    occurrence=edit(start,"insert")["request"]["command"]["edit"]["edit"]["instance"]
    assert occurrence["definition"]==definition["id"] and occurrence["metre_transform"][1][3]==y
 endpoints([[-3,-5,0],[-3,3,0],[-3,11,0]])
 start=mark()
 if "doubleclick" in sys.argv[2:]:
    page.mouse.dblclick(*page.evaluate("p=>proof.xy(p)",[-5,3,0]),delay=50)
    expect(prompt).to_contain_text("replacement line start in the selected instance")
    issue("-8m,3m,0m");issue("-1m,3m,0m")
 else:
    issue("BlockEdit");expect(prompt).to_contain_text("existing definition");issue("Entry")
    expect(prompt).to_contain_text("replacement line start")
    issue("-8m,-5m,0m");issue("-1m,-5m,0m")
 changed=edit(start,"edit_geometry")
 replacement=changed["request"]["command"]["edit"]["edit"]["replacement"]
 assert replacement["kind"]=="line" and replacement["end"]==[-1,-5,0]
 endpoints([[-1,-5,0],[-1,3,0],[-1,11,0]])
 start=mark();canvas.focus();page.keyboard.press("Control+z")
 wait("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='undo'&&c.reply.ok)",start)
 endpoints([[-3,-5,0],[-3,3,0],[-3,11,0]])
 assert not errors,errors
 print("PASS native Block + initial linked Insert, two further Insert occurrences, shared BlockEdit and atomic line Undo",flush=True)
