#!/usr/bin/env python3
"""Physical Rhino ShowSelected/UnlockSelected witness on production Chromium."""
import argparse
import json
import os
import re
import runpy
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import sync_playwright, expect

root=Path(__file__).resolve().parent
shared=runpy.run_path(str(root/"rhino-shortcut-routing.py"))
OBSERVE=shared["OBSERVE"]+r"""
proof.protected=() => {
  for (const [scene,{canvas,camera,vp}] of proof.frames) {
    if (!canvas.isConnected) continue;
    const r=canvas.getBoundingClientRect(),out={};
    scene.traverseVisible(o=>{
      const receipt=o.userData?.protectedObject;
      if(!receipt)return;
      const a=o.geometry.attributes.position,
        p=camera.position.clone().fromBufferAttribute(a,0).lerp(camera.position.clone().fromBufferAttribute(a,1),.5);
      const v=o.localToWorld(p).project(camera);
      out[receipt.id]={xy:[r.left+(vp.x+(v.x+1)*vp.w/2)*r.width/canvas.width,
        r.top+r.height-(vp.y+(v.y+1)*vp.h/2)*r.height/canvas.height],color:o.material.color.getHex()};
    });
    return out;
  }
  return {};
};
"""
issue,project,open_project=(shared[x] for x in ("issue","project","open_project"))

def line(name,y):
    return {"id":name,"name":name,"layer":"Default","kind":"Line","closed":False,
        "points":[{"x":-6,"y":y,"z":0},{"x":6,"y":y,"z":0}]}

def proof(page,url):
    page.goto(url)
    canvas=page.locator(".pane--viewport canvas[data-model-viewport=true]").first
    expect(canvas).to_be_visible(timeout=30000)
    data=project(curves=[line("hidden-one",-4),line("hidden-two",0),line("layer-hidden",4),
                         line("locked-one",-2),line("locked-two",2),line("layer-locked",6),line("reference",-6)])
    data["hiddenCurveIds"]=["hidden-one","hidden-two","layer-hidden"]
    data["lockedCurveIds"]=["locked-one","locked-two","layer-locked"]
    data["layers"][0]["layerHidden"]={"meshIds":[],"curveIds":["layer-hidden"]}
    data["layers"][0]["layerLocked"]={"meshIds":[],"curveIds":["layer-locked"]}
    open_project(page,data)
    status=page.locator(".command-bar__log-text")
    expect(status.filter(has_text=re.compile("opened|loaded",re.I)).last).to_be_visible(timeout=30000)
    prompt=page.locator(".command-bar__prompt-text")

    def save():
        with page.expect_download() as download:
            issue(page,"Save")
        return json.loads(Path(download.value.path()).read_bytes())
    def snapshots(saved):
        return (saved.get("hiddenCurveIds"),saved.get("lockedCurveIds"),
                saved["layers"][0].get("layerHidden"),saved["layers"][0].get("layerLocked"))
    def activate(accel,name,ids):
        canvas.focus()
        page.keyboard.press(accel)
        expect(prompt).to_contain_text(name+": click")
        page.wait_for_function("n=>Object.keys(proof.protected()).length===n",arg=len(ids))
        assert set(page.evaluate("proof.protected()"))==set(ids),page.evaluate("proof.protected()")
    def click(name,modifier=None):
        coords=page.evaluate("(id)=>proof.protected()[id].xy",name)
        if modifier:page.keyboard.down(modifier)
        page.mouse.click(*coords)
        if modifier:page.keyboard.up(modifier)

    baseline=snapshots(save())
    assert baseline[:2]==(data["hiddenCurveIds"],data["lockedCurveIds"]),baseline
    issue(page,"ClippingPlane")
    expect(status.filter(has_text="ClippingPlane: ON").last).to_be_visible()
    canvas.focus(); page.keyboard.press("Control+Shift+h")
    expect(status.filter(has_text="ShowSelected: finish the active command first. No state changed.").last).to_be_visible()
    expect(prompt).to_have_count(0)
    assert not page.evaluate("Object.keys(proof.protected()).length")
    assert snapshots(save())==baseline
    issue(page,"ClippingPlane")
    expect(status.filter(has_text="ClippingPlane: OFF").last).to_be_visible()

    activate("Control+Shift+h","ShowSelected",["hidden-one","hidden-two"])
    click("hidden-one")
    expect(prompt).to_contain_text("Selected: 1")
    page.keyboard.press("Escape")
    page.wait_for_function("()=>!Object.keys(proof.protected()).length")
    assert snapshots(save())==baseline

    activate("Control+Shift+h","ShowSelected",["hidden-one","hidden-two"])
    click("hidden-one")
    expect(prompt).to_contain_text("Selected: 1")
    click("hidden-two","Shift")
    expect(prompt).to_contain_text("Selected: 2")
    click("hidden-one","Control")
    expect(prompt).to_contain_text("Selected: 1")
    page.keyboard.press("Enter")
    expect(status.filter(has_text="ShowSelected: 1 object(s) shown.").last).to_be_visible()
    shown=save()
    assert shown["hiddenCurveIds"]==["hidden-one","layer-hidden"]
    assert snapshots(shown)[1:]==baseline[1:]
    canvas.focus();page.keyboard.press("Control+z")
    assert snapshots(save())==baseline

    activate("Control+Shift+l","UnlockSelected",["locked-one","locked-two"])
    click("locked-two")
    expect(prompt).to_contain_text("Selected: 1")
    page.keyboard.press("Enter")
    expect(status.filter(has_text="UnlockSelected: 1 object(s) unlocked.").last).to_be_visible()
    unlocked=save()
    assert unlocked["lockedCurveIds"]==["locked-one","layer-locked"]
    assert snapshots(unlocked)[0]==baseline[0] and snapshots(unlocked)[2:]==baseline[2:]
    canvas.focus();page.keyboard.press("Control+z")
    assert snapshots(save())==baseline
    canvas.focus();page.keyboard.press("Control+Alt+l")
    expect(status.filter(has_text="Unlock: 2 object-level lock(s) released.").last).to_be_visible()
    unlock_all=snapshots(save())
    assert unlock_all[1]==["layer-locked"] and unlock_all[0]==baseline[0] and unlock_all[2:]==baseline[2:]
    canvas.focus();page.keyboard.press("Control+z")
    assert snapshots(save())==baseline
    assert not page.evaluate("proof.calls.some(o=>o.request.op==='execute')"),"unexpected exact writes"

if __name__=="__main__":
    ap=argparse.ArgumentParser(description=__doc__); ap.add_argument("url"); ap.add_argument("--chromium",default=os.environ.get("CHROMIUM_PATH"))
    ap.add_argument("--expected-index",default="index-CWyhwHSo.js")
    ap.add_argument("--expected-wasm",default="prism_bg-CtY_ujXq.wasm")
    args=ap.parse_args()
    if urlsplit(args.url).hostname not in ("localhost","127.0.0.1","::1"):ap.error("expected isolated loopback")
    with sync_playwright() as browser_provider:
        browser=browser_provider.chromium.launch(executable_path=args.chromium,args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        page=browser.new_page(viewport={"width":1640,"height":960},locale="en-US",accept_downloads=True)
        page.add_init_script(OBSERVE)
        errors=[]; assets=set()
        page.on("pageerror", lambda error:errors.append(str(error)))
        page.on("response", lambda response:assets.add(Path(urlsplit(response.url).path).name) if response.ok else None)
        proof(page,args.url)
        assert not errors,errors
        assert {args.expected_index,args.expected_wasm} <= assets, sorted(assets)
        browser.close()
        print("PASS: real isolated hidden/locked viewport picks; Shift/Ctrl, Esc, Enter, single Undo, and layer masks.")
