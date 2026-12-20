"""Probe actual single, 4View, resize and orbit composites of a running workbench.
CHROMIUM_PATH=/usr/bin/chromium python proofs/viewport-scene.py http://127.0.0.1:1420/
The DevTools observer sees ordinary screen draws only; no app fixture or React injection.
"""
import json
import os
import sys
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright, expect

OBSERVE = """
const events = window.__THREE_DEVTOOLS__ = new EventTarget();
const frames = window.paneFrames = [];
events.addEventListener('observe', ({detail:r}) => {
  if (!r.isWebGLRenderer) return;
  const render = r.render.bind(r);
  r.render = (scene,camera) => {
    const result = render(scene,camera);
    const canvas=r.domElement;
    if (r.getRenderTarget() || !canvas.matches('canvas[data-model-viewport="true"]')) return result;
    const rect={copy(v){this.x=v.x;this.y=v.y;this.w=v.z;this.h=v.w;return this;}};
    r.getCurrentViewport(rect);
    frames.push({cam:camera.uuid, perspective:camera.isPerspectiveCamera===true,
      pose:camera.matrixWorld.elements.slice(12,15), aspect:camera.aspect,
      rect:[rect.x,rect.y,rect.w,rect.h], scissor:r.getScissorTest(), canvas:[canvas.width,canvas.height]});
    if(frames.length>64)frames.shift();
    return result;
  };
});
"""

def main():
    url = sys.argv[1] if len(sys.argv)>1 else "http://127.0.0.1:1420/"
    if urlsplit(url).hostname not in ("localhost", "127.0.0.1", "::1"):
        raise SystemExit("Serve the workbench on loopback.")
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
            args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        try:
            page=browser.new_page(viewport={"width":1280,"height":800},locale="en-US")
            errors=[]; page.on("pageerror",lambda exc:errors.append(str(exc)))
            page.add_init_script(OBSERVE)
            page.goto(url,wait_until="domcontentloaded")
            page.wait_for_function("paneFrames.some(f=>f.perspective&&!f.scissor)",timeout=90000)
            page.locator(".vp-title-pill").click()
            page.get_by_role("menuitemcheckbox",name="4View",exact=False).click()
            expect(page.locator(".viewport3d [role=tab]")).to_have_count(4)
            def complete_quad():
                return page.wait_for_function("""()=>{
                  const a=paneFrames.slice(-4);
                  if(a.length!==4||!a.every(f=>f.scissor)||new Set(a.map(f=>f.cam)).size!==4)return;
                  const [w,h]=a[0].canvas;
                  const area=a.reduce((sum,f)=>sum+f.rect[2]*f.rect[3],0);
                  if(a.every(f=>f.canvas[0]===w&&f.canvas[1]===h)&&area===w*h &&
                     new Set(a.map(f=>f.rect.slice(0,2).join(','))).size===4)return a;
                }""",timeout=45000).json_value()
            quad=complete_quad(); start=quad[0]["canvas"]
            page.set_viewport_size({"width":1120,"height":760})
            page.wait_for_function("([w,h])=>paneFrames.at(-1).canvas.some((n,i)=>n!==[w,h][i])",arg=start)
            resized=complete_quad()
            page.locator('.viewport3d [role=tab][title^=Perspective]').dblclick()
            expect(page.locator(".viewport3d [role=tab]")).to_have_count(0)
            final=page.wait_for_function("""()=>{const f=paneFrames.at(-1);
              if(f.perspective&&!f.scissor&&f.rect.slice(2).every((v,i)=>v===f.canvas[i]))return f;}""").json_value()
            canvas=page.locator("canvas[data-model-viewport=true]")
            box=canvas.bounding_box(); x,y=box["x"]+box["width"]*.65,box["y"]+box["height"]*.6
            page.mouse.move(x,y); page.mouse.down(button="right")
            try: page.mouse.move(x+40,y+18,steps=5)
            finally: page.mouse.up(button="right")
            page.wait_for_function("p=>paneFrames.at(-1).pose.some((n,i)=>Math.abs(n-p[i])>.001)",arg=final["pose"])
            if errors: raise RuntimeError(errors)
            print(json.dumps({"singleCamera":True,"distinctQuadCameras":4,"quadCanvas":start,
                "resizedCanvas":resized[0]["canvas"],"maximized":True,"orbitChangedCamera":True,"pageErrors":errors}))
        finally:
            browser.close()
if __name__ == "__main__": main()
