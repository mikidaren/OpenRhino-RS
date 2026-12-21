"""Measure Three.js resident identity in production, through real CAD commands."""
import os
import runpy
import sys
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

url = sys.argv[1]
assert urlsplit(url).hostname in {"localhost", "127.0.0.1", "::1"}
observe = runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
capture = """
proof.residents = () => {
  for(const [scene, {canvas,camera,vp}] of proof.frames) {
    if(!canvas.isConnected)continue;
    let body, curve, click;
    const project=(x,y,z)=>{
      const p=camera.position.clone().set(x,y,z).project(camera),r=canvas.getBoundingClientRect();
      return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,
              r.bottom-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height];
    };
    scene.traverseVisible(o=>{
      if(o.isMesh&&o.parent?.matrixAutoUpdate===false&&o.geometry.index?.count===36&&
         o.parent.children.some(c=>c.isLineSegments)){
        const m=o.parent.matrixWorld.elements;
        body=[o.uuid,o.geometry.uuid,[m[12],m[13],m[14]]];
      }
      const a=o.geometry?.getAttribute('position');
      if(o.isLineSegments&&a?.count===2&&o.position.x===12&&o.position.y===0&&a.getX(1)===2) {
        curve=[o.uuid,o.geometry.uuid];click=project(13,0,0);
        if(proof.watchCurve!==o){
          proof.watchCurve=o;
          o.geometry.addEventListener('dispose',()=>{proof.curveDisposals=(proof.curveDisposals??0)+1;});
        }
      }
    });
    return {body,curve,click,disposals:proof.curveDisposals??0};
  }
};
"""
with sync_playwright() as p:
    browser = p.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],
        args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    page = browser.new_page(viewport={"width": 1550, "height": 930}, locale="en-US")
    page.add_init_script(observe + capture)
    page.set_default_timeout(15000)
    errors = []
    page.on("pageerror", lambda e: errors.append(str(e)))
    field = page.locator(".command-bar__input")
    page.goto(url, wait_until="domcontentloaded")
    page.locator(".viewport3d canvas").first.wait_for()
    def until(js, arg=None):
        return page.wait_for_function(js, arg=arg).json_value()
    def mark():
        return page.evaluate("proof.calls.length")
    def run(command):
        if field.evaluate("el=>el.readOnly"):
            field.focus()
            field.evaluate("""(el,t)=>{el.select();const d=new DataTransfer();d.setData('text/plain',t);
              el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""", command)
            expect(field).to_have_value(command)
        else:
            field.fill(command)
        field.press("Enter")
    def committed(start, rev=None):
        return until("""([m,r])=>proof.calls.slice(m).find(c=>c.request.op==='read'&&
          !c.request.entityId&&!c.request.previewLease&&c.reply.ok&&(r===null||c.reply.revision===r))""",[start,rev])
    run("Box Width=12m Depth=9m Height=6m")
    before = until("()=>{const s=proof.residents();return s?.body?s:false;}")
    start=mark()
    run("Line From=12m,0m,0m To=14m,0m,0m")
    created=until("m=>proof.calls.slice(m).find(c=>c.request.command?.type==='line'&&c.reply.ok)",start)
    committed(start,created["reply"]["revision"])
    with_line=until("()=>{const s=proof.residents();return s?.curve?s:false;}")
    assert with_line["body"]==before["body"],("static box reallocated on line creation",before,with_line)
    # Reselect from the current projection; face/edge maps and ray proof must bind its new revision.
    page.mouse.click(*page.evaluate("proof.geom().hit"))
    until("()=>proof.geom()?.color===0xffd43b")
    start=mark()
    run("Move Delta=3,0,0")
    moved=until("m=>proof.calls.slice(m).find(c=>c.request.command?.type==='move'&&c.reply.ok)",start)
    committed(start,moved["reply"]["revision"])
    after=until("""origin=>{const s=proof.residents();return s?.body&&s.body[2][0]!==origin?s:false;}""",with_line["body"][2][0])
    assert after["curve"]==with_line["curve"] and after["disposals"]==0,(with_line,after)
    assert after["body"][:2]==before["body"][:2],("placement-only change rebuilt body",before,after)
    page.mouse.click(*after["click"])
    page.wait_for_function("""()=>[...proof.frames.keys()].some(s=>{let picked=false;s.traverseVisible(o=>{
      if(o.isLineSegments&&o.position.x===12&&o.material?.color?.getHex()===0x11bde8)picked=true;
    });return picked;})""")
    start=mark()
    page.keyboard.press("Delete")
    deleted=until("m=>proof.calls.slice(m).find(c=>c.request.command?.type==='remove'&&c.reply.ok)",start)
    assert deleted["request"]["command"]["entity"]==created["request"]["command"]["id"],deleted
    committed(start,deleted["reply"]["revision"])
    final=until("()=>{const s=proof.residents();return s&&!s.curve&&s.disposals?s:false;}")
    assert final["body"]==after["body"] and final["disposals"]==1,(after,final)
    assert not errors,errors
    print("PASS production Chromium: static Box survives line add; Box Move reuses geometry and untouched line; fresh ray picks and deletes exactly one resident")
