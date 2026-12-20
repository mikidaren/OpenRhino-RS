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
    const canvas=r.domElement;
    if (r.getRenderTarget() || !canvas.matches('canvas[data-model-viewport="true"]')) return render(scene,camera);
    // Observe GL during submission of a genuine construction-grid mesh as well
    // as after the framebuffer is restored. Never change pixels or driver state.
    const grid=scene.getObjectByName('grid-minor'), before=grid?.onBeforeRender;
    let gpu=null, scissorBox=null, scissorOn=false;
    if(grid)grid.onBeforeRender=function(...args){
      if(args[2]===camera&&!r.getRenderTarget()){
        const gl=r.getContext();
        gpu=Array.from(gl.getParameter(gl.VIEWPORT));
        scissorBox=Array.from(gl.getParameter(gl.SCISSOR_BOX));
        scissorOn=gl.isEnabled(gl.SCISSOR_TEST);
      }
      before?.apply(this,args);
    };
    let result;
    try {result=render(scene,camera);} finally {if(grid)grid.onBeforeRender=before;}

    const rect={copy(v){this.x=v.x;this.y=v.y;this.w=v.z;this.h=v.w;return this;}};
    r.getCurrentViewport(rect);
    frames.push({cam:camera.uuid, perspective:camera.isPerspectiveCamera===true,
      pose:camera.matrixWorld.elements.slice(12,15), aspect:camera.aspect,
      rect:[rect.x,rect.y,rect.w,rect.h], gpu, scissorBox, scissorOn, scissor:r.getScissorTest(), canvas:[canvas.width,canvas.height]});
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
            page=browser.new_page(viewport={"width":1280,"height":800},locale="en-US",
                device_scale_factor=float(os.getenv("VIEWPORT_DPR","1")))
            errors=[]; page.on("pageerror",lambda exc:errors.append(str(exc)))
            page.add_init_script(OBSERVE)
            page.goto(url,wait_until="domcontentloaded")
            page.wait_for_function("paneFrames.some(f=>f.perspective&&!f.scissor)",timeout=90000)
            page.locator(".vp-title-pill").click()
            page.get_by_role("menuitemcheckbox",name="4View",exact=False).click()
            expect(page.locator(".viewport3d [role=tab]")).to_have_count(4)
            if os.getenv("VIEWPORT_RECEIPT_ONLY"):
                receipt=page.wait_for_function("""()=>{const a=paneFrames.slice(-4);if(a.length===4&&a.every(f=>f.gpu&&f.scissorOn)&&new Set(a.map(f=>f.cam)).size===4)return a;}""").json_value()
                print(json.dumps([{"canvas":f["canvas"],"draw":f["gpu"],"scissor":f["scissorBox"],"restored":f["rect"]} for f in receipt]))
                return
            def complete_quad():
                return page.wait_for_function("""()=>{
                  const a=paneFrames.slice(-4);
                  if(a.length!==4||!a.every(f=>f.scissor)||new Set(a.map(f=>f.cam)).size!==4)return;
                  const [w,h]=a[0].canvas;
                  const area=a.reduce((sum,f)=>sum+f.rect[2]*f.rect[3],0);
                  const overlap=(p,q)=>p[0]<q[0]+q[2]&&q[0]<p[0]+p[2]&&p[1]<q[1]+q[3]&&q[1]<p[1]+p[3];
                  const tiles=a.map(f=>f.rect);
                  if(!tiles.every(([x,y,dx,dy],i)=>dx>0&&dy>0&&x>=0&&y>=0&&x+dx<=w&&y+dy<=h&&
                      !tiles.slice(i+1).some(other=>overlap(tiles[i],other))))return;
                  if(a.every(f=>f.scissorOn && f.gpu && f.rect.every((n,i)=>n===f.gpu[i]&&n===f.scissorBox[i]) && f.canvas[0]===w&&f.canvas[1]===h)&&area===w*h &&
                     new Set(a.map(f=>f.rect.slice(0,2).join(','))).size===4)return a;
                }""",timeout=45000).json_value()
            quad=complete_quad(); start=quad[0]["canvas"]
            page.set_viewport_size({"width":1120,"height":760})
            page.wait_for_function("([w,h])=>paneFrames.at(-1).canvas.some((n,i)=>n!==[w,h][i])",arg=start)
            resized=complete_quad()
            # Real docks may lay out the canvas host on a fractional CSS pixel.
            # The drawing buffer is still integer-sized. Exercise both spaces.
            page.add_style_tag(content=".viewport3d-canvas { right:1.25px; bottom:1.375px; }")
            css=page.locator(".viewport3d-canvas").evaluate("el=>{const r=el.getBoundingClientRect();return [r.width,r.height];}")
            assert all(not float(v).is_integer() for v in css), css
            page.wait_for_function("([w,h])=>paneFrames.at(-1).canvas.some((n,i)=>n!==[w,h][i])",arg=resized[0]["canvas"])
            fractional=complete_quad()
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
                "resizedCanvas":resized[0]["canvas"],"fractionalCss":css,"fractionalCanvas":fractional[0]["canvas"],
                "maximized":True,"orbitChangedCamera":True,"pageErrors":errors}))
        finally:
            browser.close()
if __name__ == "__main__": main()
