"""Physical Rhino keyboard, advanced drag and status layer proof on bundled Chromium."""
import math
import os
import runpy
import sys
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

url=sys.argv[1]
assert urlsplit(url).hostname in {"localhost","127.0.0.1","::1"}
root=Path(__file__).resolve().parent
observe=runpy.run_path(str(root/"exact-interactions.py"))["OBSERVE"]
extra=r"""
proof.panes={};proof.cameraFrame=0;
window.__THREE_DEVTOOLS__.addEventListener('observe',e=>{
  const renderer=e.detail;if(!renderer.isWebGLRenderer)return;
  const original=renderer.render.bind(renderer);
  renderer.render=(scene,camera)=>{
    const out=original(scene,camera);
    if(renderer.getRenderTarget()!==null||!scene.isScene||!camera.isCamera||!renderer.domElement.closest('.viewport3d'))return out;
    const r={copy(v){Object.assign(this,{x:v.x,y:v.y,w:v.z,h:v.w});return this;}};
    renderer.getCurrentViewport(r);
    const c=renderer.domElement;
    proof.panes[camera.uuid]={id:camera.uuid,ortho:!!camera.isOrthographicCamera,rect:[r.x/c.width,r.y/c.height,r.w/c.width,r.h/c.height],
      frame:++proof.cameraFrame,position:camera.position.toArray(),q:camera.quaternion.toArray(),up:camera.up.toArray(),
      fov:camera.fov??null,focal:camera.getFocalLength?.()??null,zoom:camera.zoom,projection:camera.projectionMatrix.toArray()};
    return out;
  };
});
proof.poseValues=p=>[...p.position,...p.q,...p.up,p.zoom,p.fov??0,...p.projection];
proof.changed=(a,b)=>a&&b&&proof.poseValues(a).some((v,i)=>Math.abs(v-proof.poseValues(b)[i])>1e-7);
"""
cases=set(sys.argv[2:]) or {"camera","status"}

def same(a,b,tolerance=1e-7):
    return all(abs(x-y)<=tolerance for x,y in zip(a,b))

def same_angle(a,b):
    return abs(sum(i*j for i,j in zip(a,b)))>1-1e-8

with sync_playwright() as pw:
    browser=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    page=browser.new_page(viewport={"width":1560,"height":950},locale="en-US")
    page.add_init_script(observe+extra)
    page.set_default_timeout(16000)
    errors=[];page.on("pageerror",lambda e:errors.append(str(e)))
    canvas=page.locator(".viewport3d canvas").first
    cmd=page.locator(".command-bar__input")
    status=page.get_by_test_id("rhino-status-layer")
    focal=page.get_by_test_id("rhino-focal-length")
    def wait(js,arg=None):return page.wait_for_function(js,arg=arg).json_value()
    def by_id(id):return page.evaluate("id=>proof.panes[id]",id)
    def motion(id,action):
        before=by_id(id);action()
        after=wait("([id,p])=>{const a=proof.panes[id];return a?.frame>p.frame&&proof.changed(a,p)&&a;}",[id,before])
        return before,after
    def key(key):page.keyboard.press(key)
    def point(x=.63,y=.63):
        rect=canvas.bounding_box()
        return (rect["x"]+x*rect["width"],rect["y"]+y*rect["height"])
    def right_drag(modifiers,x=.63,y=.63,dx=85,dy=-44):
        a=point(x,y)
        page.mouse.move(*a)
        for k in modifiers:page.keyboard.down(k)
        try:
            page.mouse.down(button="right");page.mouse.move(a[0]+dx,a[1]+dy,steps=9);page.mouse.up(button="right")
        finally:
            for k in reversed(modifiers):page.keyboard.up(k)
    page.goto(url,wait_until="domcontentloaded")
    canvas.wait_for()
    if "camera" in cases:
        cmd.fill("Box Width=6m Depth=4m Height=5m");cmd.press("Enter")
        wait("()=>proof.calls.some(c=>c.request.command?.type==='box'&&c.reply.ok)")
        initial=wait("()=>Object.values(proof.panes).find(p=>!p.ortho&&p.rect[2]>.99)")
        id=initial["id"];canvas.focus()
        a,b=motion(id,lambda:key("ArrowLeft"))
        assert not same(a["position"],b["position"]) and not same_angle(a["q"],b["q"])
        _,undo=motion(id,lambda:key("Home"));assert same(undo["position"],a["position"]) and same_angle(undo["q"],a["q"])
        _,redo=motion(id,lambda:key("End"));assert same(redo["position"],b["position"]) and same_angle(redo["q"],b["q"])
        for chord in ("Shift+ArrowUp","Control+ArrowRight","Control+PageUp","Control+PageDown"):
            a,b=motion(id,lambda:key(chord))
            assert not same(a["position"],b["position"]) and same_angle(a["q"],b["q"]),chord
        for chord in ("PageUp","PageDown"):
            a,b=motion(id,lambda:key(chord))
            assert not same(a["position"],b["position"]) or not same(a["projection"],b["projection"]),chord
        a,b=motion(id,lambda:key("Shift+PageUp"));assert b["focal"]>a["focal"] and same(a["position"],b["position"])
        expect(focal).to_contain_text("mm")
        _,b=motion(id,lambda:key("Shift+PageDown"));assert b["focal"]<a["focal"]*1.01
        for chord in ("Control+Shift+PageUp","Control+Shift+PageDown"):
            a,b=motion(id,lambda:key(chord))
            assert same(a["position"],b["position"]) and not same_angle(a["q"],b["q"]),chord
        for keys in (("Control","Alt"),("Shift","Alt")):
            a,b=motion(id,lambda:right_drag(keys))
            assert same(a["position"],b["position"]) and not same_angle(a["q"],b["q"]),keys
        a,b=motion(id,lambda:right_drag(("Control","Shift","Alt")))
        assert same(a["position"],b["position"]) and not math.isclose(a["focal"],b["focal"])
        expect(focal).to_contain_text("mm")
        camera_before=by_id(id);cmd.focus();key("ArrowLeft");key("PageUp")
        page.evaluate("new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(ok)))")
        assert same(camera_before["position"],by_id(id)["position"]) and same_angle(camera_before["q"],by_id(id)["q"])

        page.get_by_role("button",name="4View",exact=True).first.click()
        quad=wait("""()=>{const p=Object.values(proof.panes).filter(p=>p.rect[2]>.45&&p.rect[2]<.55);
          return p.length===4&&p;}""")
        front=next(p for p in quad if p["ortho"] and p["rect"][0]<.2 and p["rect"][1]<.2)
        page.mouse.click(*point(.28,.77))
        a,b=motion(front["id"],lambda:key("ArrowUp"))
        assert not same(a["position"],b["position"]) and same_angle(a["q"],b["q"])
        for p in quad:
            x,y,w,h=p["rect"];page.mouse.click(*point(x+w*.48,1-y-h*.47))
            motion(p["id"],lambda:key("PageUp"))
        before={p["id"]:by_id(p["id"]) for p in quad}
        key("Control+Alt+e")
        wait("states=>Object.values(states).every(p=>proof.panes[p.id].frame>p.frame&&proof.changed(p,proof.panes[p.id]))",before)
        a,b=motion(front["id"],lambda:right_drag(("Control","Shift"),.28,.77,70,30))
        assert not same_angle(a["q"],b["q"]) and not same(a["position"],b["position"])
        assert page.evaluate("()=>proof.calls.filter(c=>c.request.op==='execute').length")==1
        print("PASS physical Rhino keyboard, view history, four RMB chords, focused input guard, and Zoom All Extents in all four viewports",flush=True)

    if "status" in cases:
        expect(status).to_contain_text("Default")
        status.click()
        popup=page.get_by_role("menu",name="Switch current layer")
        expect(popup).to_be_visible()
        popup.get_by_role("menuitemradio",name="Layer 02",exact=True).click()
        expect(status).to_contain_text("Layer 02");expect(popup).to_have_count(0)
        status.click();expect(popup).to_be_visible();key("Escape");expect(popup).to_have_count(0)
        status.click(button="right")
        expect(page.get_by_role("region",name="Layer Manager")).to_be_visible()
        assert not page.evaluate("()=>proof.calls.some(c=>c.request.command?.type==='document_edit')")
        print("PASS physical status-bar active layer switch, Esc dismiss and right-click to open Layers",flush=True)
    assert not errors,errors
