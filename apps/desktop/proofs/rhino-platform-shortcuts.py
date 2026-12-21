"""Real Chromium keys against a production build. Does not simulate a Tauri host."""
import json
import os
import re
import runpy
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright, expect

OBSERVE = runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
CAMERA_OBSERVE = """
const draw = window.cameraDraws = [];
const old = new WeakSet();
window.__THREE_DEVTOOLS__.addEventListener('observe', ({detail:r})=>{
  if(!r.isWebGLRenderer)return;
  const render=r.render;
  r.render=function(s,c){
    const g=s.getObjectByName?.('rhino_camera_guide');
    if(g&&!old.has(g)){
      old.add(g);
      g.onAfterRender=(rr,_s,camera)=>{
        if(rr.getRenderTarget()===null)draw.push({perspective:camera.isPerspectiveCamera===true,
            pose:g.matrix.elements.slice(12,15)});
      };
    }
    return render.call(this,s,c);
  };
});
"""

with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
        args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    page = browser.new_page(viewport={"width": 1650, "height": 940}, locale="en-US")
    page.add_init_script(OBSERVE + "\n" + CAMERA_OBSERVE)
    errors = []
    page.on("pageerror", lambda e:errors.append(str(e)))
    page.goto(sys.argv[1],wait_until="domcontentloaded")
    pane=page.locator(".viewport3d canvas").first
    pane.wait_for()
    # Registered after React's application listeners. These are real keyboard
    # events, never used to infer whether an external host reserves the key.
    page.evaluate("""()=>{sessionStorage.removeItem('shortcutProofKeys');window.addEventListener('keydown',e=>{
      const keys=JSON.parse(sessionStorage.getItem('shortcutProofKeys')??'[]');
      keys.push({key:e.key,prevented:e.defaultPrevented,repeat:e.repeat});
      sessionStorage.setItem('shortcutProofKeys',JSON.stringify(keys));
    });}""")
    pane.focus()
    history=page.locator(".command-bar__expand-btn")
    expect(history).to_have_attribute("aria-expanded","false")
    page.keyboard.down("F2")
    page.keyboard.down("F2")
    page.keyboard.up("F2")
    expect(history).to_have_attribute("aria-expanded","true")
    expect(page.locator(".command-bar__history")).to_have_class("command-bar__history is-expanded")
    history.click()
    expect(history).to_have_attribute("aria-expanded","false")
    pane.focus()
    page.keyboard.press("F3")
    expect(page.locator('[data-panel="Properties"]')).to_have_attribute("aria-pressed","true")
    grid=page.get_by_role("button",name="Grid",exact=True)
    snap=page.get_by_role("button",name=re.compile(r"^Grid Snap(?:\s|$)"))
    ortho=page.get_by_role("button",name="Ortho",exact=True)
    before_grid=grid.get_attribute("aria-pressed")
    before_snap=snap.get_attribute("aria-pressed")
    before_ortho=ortho.get_attribute("aria-pressed")
    opposite=lambda actual:"false" if actual=="true" else "true"
    page.keyboard.press("F9")
    expect(snap).to_have_attribute("aria-pressed",opposite(before_snap))
    expect(grid).to_have_attribute("aria-pressed",before_grid)
    page.keyboard.press("F8")
    expect(ortho).to_have_attribute("aria-pressed",opposite(before_ortho))
    page.keyboard.press("F7")
    expect(grid).to_have_attribute("aria-pressed",opposite(before_grid))
    expect(snap).to_have_attribute("aria-pressed",opposite(before_snap))
    field=page.locator(".command-bar__input")
    field.fill("4View")
    field.press("Enter")
    pane.focus()
    page.wait_for_function("()=>[...proof.frames.values()].some(v=>v.canvas.isConnected&&v.vp.w<v.canvas.width)")
    page.keyboard.press("F6")
    page.wait_for_function("()=>cameraDraws.length>=3")
    assert page.evaluate("()=>cameraDraws.every(f=>!f.perspective && f.pose.some(x=>x!==0))")
    page.keyboard.press("F6")
    hit_count=page.evaluate("()=>cameraDraws.length")
    # Wake the real render path with a grid toggle; a hidden guide must no
    # longer submit to any pane even on a forced redraw.
    page.keyboard.press("F7")
    expect(grid).to_have_attribute("aria-pressed",before_grid)
    page.wait_for_timeout(250)
    assert page.evaluate("()=>cameraDraws.length")==hit_count
    page.keyboard.press("F10")
    for key in ("F11","F12","Control+w","Control+t","Control+n","Control+Tab","F5"):
        page.keyboard.press(key)
    keys=page.evaluate("()=>JSON.parse(sessionStorage.getItem('shortcutProofKeys'))")
    for key in ("F2","F3","F6","F7","F8","F9","F10"):
        assert any(k["key"]==key and not k["repeat"] and k["prevented"] for k in keys),keys
    for key in ("F5","F11","F12","w","t","n","Tab"):
        assert any(k["key"]==key and not k["prevented"] for k in keys),keys
    assert not errors,errors
    print("PASS: Web F2/F3/F6/F7/F8/F9 and safe F10 interception; F5/F11/F12/browser chords never canceled")

    # Exercise both the no-selection refusal and actual eligible control grips
    # through normal project Save/Open and one physical viewport pick.
    page.goto(sys.argv[1],wait_until="domcontentloaded")
    pane.wait_for()
    field.fill("Save")
    with page.expect_download() as receipt:
        field.press("Enter")
    imported=json.loads(Path(receipt.value.path()).read_bytes())
    imported["name"]="Rhino Shortcuts Hand-Drawn Curve"
    imported["curves"]=[{"id":"f10-curve","kind":"Line","closed":False,"layer":"Default",
        "points":[{"x":0,"y":0,"z":0},{"x":3,"y":0,"z":0}]}]
    ingress=page.get_by_label("Open TOMO3D project")
    ingress.set_input_files({"name":"f10.tomo3d.json","mimeType":"application/json",
        "buffer":json.dumps(imported).encode()})
    log=page.locator(".command-bar__log-text").last
    expect(log).to_contain_text("Opened")
    field.fill("ZoomExtents")
    field.press("Enter")
    expect(log).to_contain_text("fitting")
    pane.focus()
    page.keyboard.press("F10")
    expect(log).to_contain_text("first select an editable")
    assert page.evaluate("()=>[...proof.frames.keys()].every(s=>!s.getObjectByName('RhinoPointsOnOverlay'))")
    # Use the actual published projection and choose the interior point.
    xy=page.wait_for_function("""()=>{
      for(const {canvas,camera,vp} of proof.frames.values()){
        if(!canvas.isConnected)continue;
        const p=camera.position.clone().set(1.5,0,0).project(camera);
        if(Math.abs(p.x)>0.75||Math.abs(p.y)>0.75)continue;
        const r=canvas.getBoundingClientRect();
        return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,
                r.bottom-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height];
      }
    }""").json_value()
    page.mouse.click(*xy)
    page.keyboard.press("F10")
    expect(log).to_contain_text("2 control point(s) visible")
    page.wait_for_function("""()=>[...proof.frames.keys()].some(s=>
        s.getObjectByName('RhinoPointsOnOverlay')?.children.filter(x=>x.isMesh).length===2)""")
    assert not errors,errors
    print("PASS: F10 refuses an unselected ordinary curve and displays its real grips after a physical pick")
