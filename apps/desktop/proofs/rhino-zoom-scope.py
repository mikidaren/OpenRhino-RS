"""Check the four Rhino Zoom aliases on a packaged app with real WASM and Three cameras.
Usage: CHROMIUM_PATH=/usr/bin/chromium python proofs/rhino-zoom-scope.py http://127.0.0.1:1420/
All input is through the command line or mouse. Observers only read rendered camera poses and worker receipts.
"""
import json
import os
from pathlib import Path
import runpy
import sys
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright

OBSERVER = runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
CAMERAS = r"""
const cameras = new Map();
__THREE_DEVTOOLS__.addEventListener('observe', e => {
  const renderer=e.detail;
  if (!renderer.isWebGLRenderer) return;
  const render=renderer.render.bind(renderer);
  renderer.render=(scene,camera)=>{
    const result=render(scene,camera);
    if(!proof.frames.has(scene)||!renderer.domElement.isConnected||renderer.getRenderTarget())return result;
    const v={copy(t){Object.assign(this,{x:t.x,y:t.y,w:t.z,h:t.w});return this;}};
    renderer.getCurrentViewport(v);
    const canvas=renderer.domElement;
    if(v.w<canvas.width*0.4 || v.w>canvas.width*0.6 ||
       v.h<canvas.height*0.4 || v.h>canvas.height*0.6)return result;
    const key=v.y>0?(v.x>0?'perspective':'top'):(v.x>0?'right':'front');
    cameras.set(key,{camera,canvas,v});return result;
  };
});
proof.poses=()=>Object.fromEntries([...cameras].map(([key,{camera}])=>[key,[
  ...camera.matrixWorld.elements,...camera.projectionMatrix.elements].map(x=>Number(x.toFixed(7)))]));
proof.pixel=(key,p)=>{
  const {camera,canvas,v}=cameras.get(key),r=canvas.getBoundingClientRect();
  const q=camera.position.clone().set(...p).project(camera);
  return [r.left+(v.x+(q.x+1)*v.w/2)*r.width/canvas.width,
    r.bottom-(v.y+(q.y+1)*v.h/2)*r.height/canvas.height];
};
proof.centerNdc=(key,p)=>cameras.get(key).camera.position.clone().set(...p)
  .project(cameras.get(key).camera).toArray().slice(0,2);
"""

def main(url):
    target=urlsplit(url)
    if target.scheme!="http" or target.hostname not in {"localhost","127.0.0.1","::1"} or target.username or target.password:
        raise ValueError("Use a local loopback test server.")
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),args=[
            "--no-sandbox","--disable-dev-shm-usage","--enable-unsafe-swiftshader","--use-angle=swiftshader"])
        page=browser.new_page(viewport={"width":1440,"height":900},locale="en-US")
        page.set_default_timeout(45000)
        errors=[]
        page.on("pageerror",lambda err:errors.append(str(err)))
        page.add_init_script(OBSERVER+CAMERAS)
        page.goto(url)
        try:
            page.wait_for_function("()=>proof.frames.size>0")
            field=page.locator(".command-bar__input")
            def command(s):
                field.fill(s)
                field.press("Enter")
            def zoom(s, expected):
                command(s)
                page.wait_for_function("""([token,result])=>{
                  const log=Array.from(document.querySelectorAll('.command-bar__log-text'),el=>el.textContent.trim());
                  return log.at(-2)===token && log.at(-1)===result;
                }""",arg=[s,expected])
                page.evaluate("()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))")
                return page.evaluate("proof.poses()")
            def changed(a,b):
                return sorted(k for k in a if a[k]!=b[k])
            for i,cmd in enumerate(["Line From=3m,8m,0m To=13m,8m,0m","Line From=31m,20m,0m To=41m,20m,0m"],1):
                command(cmd)
                page.wait_for_function("i=>proof.calls.filter(c=>c.request.command?.type==='line'&&c.reply.ok).length===i",arg=i)
            page.wait_for_function("()=>proof.committedRead()?.views?.length===2")
            command("4View")
            page.wait_for_function("()=>Object.keys(proof.poses()).length===4")
            rect=page.locator(".viewport3d canvas").first.bounding_box()
            # Physically activate Top away from geometry.
            page.mouse.click(rect["x"]+rect["width"]*.12,rect["y"]+rect["height"]*.31)
            a=page.evaluate("proof.poses()")
            b=zoom("ZE","ZoomExtents: fitting all objects in the active viewport.")
            assert changed(a,b)==["top"],changed(a,b)
            c=zoom("ZEA","ZoomExtents: fitting all objects in all viewports.")
            assert changed(b,c)==["front","perspective","right"],changed(b,c)
            p=[8,8,0]
            page.mouse.click(*page.evaluate("p=>proof.pixel('top',p)",p))
            d=zoom("ZS","ZoomSelected: fitting the selection in the active viewport.")
            assert changed(c,d)==["top"],changed(c,d)
            e=zoom("ZSA","ZoomSelected: fitting the selection in all viewports.")
            assert changed(d,e)==["front","perspective","right"],changed(d,e)
            for pane in e:
                ndc=page.evaluate("([k,p])=>proof.centerNdc(k,p)",[pane,p])
                assert max(map(abs,ndc))<1e-6,(pane,ndc)
            # Blank click clears exact picks. Both aliases must leave all matrices untouched.
            page.mouse.click(rect["x"]+rect["width"]*.13,rect["y"]+rect["height"]*.16)
            for token in ["ZS","ZSA"]:
                empty=zoom(token,"ZoomSelected: no eligible bounds or viewport busy.")
                assert empty==e,changed(empty,e)
            writes=page.evaluate("proof.calls.filter(c=>c.request.op==='execute').map(c=>c.request.command.type)")
            assert writes==["line","line"],writes
            assert not errors,errors
            print(json.dumps({"browser":browser.version,"ZE":changed(a,b),"ZEA":changed(b,c),"ZS":changed(c,d),
                "ZSA":changed(d,e),"centered_world":p,"empty_scope_changes":0,"native_writes":writes}))
        except Exception:
            print("Diagnostics:",page.locator(".command-bar__log-text").all_text_contents()[-12:],
                  page.evaluate("proof.calls.filter(c=>c.request.op==='execute').map(c=>[c.request.command?.type,c.reply.error])"),
                  errors,file=sys.stderr)
            raise
        finally:
            browser.close()

if __name__=="__main__":
    main(sys.argv[1])
