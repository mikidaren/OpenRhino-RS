#!/usr/bin/env python3
"""Live Chromium witness: keyboard scope, selection zoom and native boundaries."""
import argparse
import json
import os
import re
import runpy
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

OBSERVE = runpy.run_path(str(Path(__file__).with_name("exact-interactions.py")))["OBSERVE"]
OBSERVE += r"""
proof.cameraPose = () => {
  for (const {canvas,camera} of proof.frames.values()) if (canvas.isConnected) {
    return [...camera.position.toArray(),...camera.quaternion.toArray(),...camera.projectionMatrix.elements];
  }
  return null;
};
proof.builds = []; proof.graphResults = [];
const workerPost = Worker.prototype.postMessage, graphWorkers = new WeakSet();
Worker.prototype.postMessage = function(msg,...rest) {
  if (Array.isArray(msg?.nodes) && Array.isArray(msg?.wires) &&
      msg.nodes.some(n => n.id === 'keyboard-box')) {
    proof.builds.push(msg);
    if (!graphWorkers.has(this)) {
      graphWorkers.add(this);
      this.addEventListener('message', ({data}) => { if (data?.result) proof.graphResults.push(data.result); });
    }
  }
  return workerPost.call(this,msg,...rest);
};
"""

def issue(page, value):
    entry = page.locator(".command-bar__input")
    if entry.evaluate("el=>el.readOnly"):
        entry.focus()
        entry.evaluate("""(el,text)=>{el.select();const d=new DataTransfer();d.setData('text/plain',text);
          el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}));}""", value)
        expect(entry).to_have_value(value)
    else:
        entry.fill(value)
    entry.press("Enter")

def project(curves=(),nodes=()):
    return {
        "schemaVersion":2, "app":"TOMO3D", "name":"Keyboard witness", "savedAt":"", "meshes":[],
        "layers":[{"name":"Default","color":[150,160,175]}], "activeLayer":"Default",
        "curves":list(curves), "blueprint":{"version":"1","name":"Keyboard evidence",
                                           "description":"","nodes":list(nodes),"wires":[]},
    }

def open_project(page,data):
    page.get_by_label("Open TOMO3D project").set_input_files({
        "name":"keyboard-witness.tomo3d.json",
        "mimeType":"application/json",
        "buffer":json.dumps(data).encode(),
    })

def logs(page):
    return page.locator(".command-bar__log-text").all_text_contents()

def safe_event(page,key,code=None,**flags):
    return page.evaluate("""([key,code,flags])=>{
      const e=new KeyboardEvent('keydown',{key,code,bubbles:true,cancelable:true,...flags});
      document.activeElement.dispatchEvent(e);
      return e.defaultPrevented;
    }""", [key,code or key,flags])

def test_model(page,url):
    page.goto(url)
    canvas=page.locator(".pane--viewport canvas[data-model-viewport=true]").first
    expect(canvas).to_be_visible(timeout=30000)
    model=project(curves=[
        {"id":"line-a","name":"Line A","layer":"Default","kind":"Line","closed":False,
         "points":[{"x":-3,"y":-2,"z":0},{"x":3,"y":2,"z":0}]},
        {"id":"line-b","name":"Line B","layer":"Default","kind":"Line","closed":False,
         "points":[{"x":-2,"y":2,"z":0},{"x":2,"y":-2,"z":0}]},
    ])
    open_project(page,model)
    status=page.locator(".command-bar__log-text")
    expect(status.filter(has_text=re.compile("opened|loaded",re.IGNORECASE)).last).to_be_visible(timeout=30000)
    issue(page,"SelAll")
    canvas.focus()
    before=page.wait_for_function("()=>proof.cameraPose()").json_value()
    n=len(logs(page))
    page.keyboard.press("Control+Shift+s")
    splitter=status.filter(has_text=re.compile(r"\bSplit\b.*(?:not supported|unavailable|unsupported|needs|requires|not yet|selection|refus)",re.I))
    expect(splitter.last).to_be_visible(timeout=10000)
    assert not any("ZoomSelected" in line for line in logs(page)[n:]), logs(page)[n:]
    assert page.evaluate("proof.cameraPose()") == before, "Split changed the camera"

    for alias in ("ZS","ZSA"):
        box=canvas.bounding_box()
        page.mouse.move(box["x"]+box["width"]/2,box["y"]+box["height"]/2)
        pose=page.evaluate("proof.cameraPose()")
        page.mouse.wheel(0,568)
        moved=page.wait_for_function("p=>{const q=proof.cameraPose();return q?.some((v,i)=>Math.abs(v-p[i])>1e-5)?q:null}",arg=pose).json_value()
        issue(page,alias)
        expect(status.last).to_contain_text("ZoomSelected: fitting the selection")
        page.wait_for_function("p=>proof.cameraPose()?.some((v,i)=>Math.abs(v-p[i])>1e-5)",arg=moved)

    field=page.locator(".command-bar__input")
    field.fill("owned text")
    mark=logs(page)
    field.press("Control+b")
    expect(field).to_have_value("owned text")
    assert logs(page)==mark
    field.fill("")

    canvas.focus()
    n=len(logs(page))
    for key in ("F1","F5","F11","F12"):
        assert not safe_event(page,key),key
    for letter in ("T","W","N"):
        assert not safe_event(page,letter.lower(),"Key"+letter,ctrlKey=True),letter
    assert not safe_event(page,"b","KeyB",ctrlKey=True,isComposing=True)
    assert logs(page)[n:]==[]
    issue(page,"Options")
    modal=page.get_by_role("dialog",name="Rhino Options")
    expect(modal).to_be_visible()
    mark=logs(page)
    page.keyboard.press("Control+b")
    assert not safe_event(page,"s","KeyS",ctrlKey=True,shiftKey=True)
    assert logs(page)==mark
    modal.get_by_role("button",name="Close options").click()
    expect(modal).not_to_be_visible()

    issue(page,"SelAll")
    canvas.focus()
    mark=len(logs(page))
    page.keyboard.press("Control+b")
    prompt=page.locator(".command-bar__prompt-text")
    expect(prompt).to_contain_text(re.compile("Select objects for Block",re.I))
    page.keyboard.press("Enter")
    expect(prompt).to_contain_text(re.compile("block insertion base point",re.I))
    expect(prompt).not_to_contain_text(re.compile("Select objects for Block",re.I))
    box=canvas.bounding_box()
    page.mouse.click(box["x"]+box["width"]*.52,box["y"]+box["height"]*.49)
    expect(prompt).to_contain_text(re.compile("block name",re.I))
    issue(page,"KeyboardBlock")
    expect(status.filter(has_text=re.compile("KeyboardBlock")).last).to_be_visible()
    with page.expect_download() as download:
        issue(page,"Save")
    durable=json.loads(Path(download.value.path()).read_bytes())
    assert [block["name"] for block in durable["blocks"]]==["KeyboardBlock"],durable.get("blocks")
    assert len(durable["blockInstances"])==1 and durable["blockInstances"][0]["blockName"]=="KeyboardBlock"
    members=durable["blockInstances"][0].get("objectIds",durable["blockInstances"][0].get("memberIds"))
    assert sorted(members)==["line-a","line-b"]
    assert not any("Build" in line for line in logs(page)[mark:])

def test_graph(page,url):
    page.goto(url)
    layout=page.get_by_role("group",name="Layout mode")
    layout.get_by_role("button",name="Split",exact=True).click()
    canvas=page.locator(".pane--blueprint .bp-canvas")
    expect(canvas).to_be_visible(timeout=30000)
    graph=project(nodes=[{"id":"keyboard-box","kind":"solid.box","label":"Keyboard Box",
                          "position":[100,100],"params":{
                              "width":{"kind":"Float","value":6},
                              "depth":{"kind":"Float","value":4},
                              "height":{"kind":"Float","value":3},
                          }}])
    open_project(page,graph)
    page.wait_for_function("()=>proof.graphResults.some(r=>r.exactBlueprint?.visuals?.some(v=>v.node==='keyboard-box'))",
                           timeout=35000)
    node=page.locator('[data-bp-id="keyboard-box"] .bp-node__header')
    node.click()
    expect(canvas).to_be_focused()
    counts=page.evaluate("()=>[proof.builds.length,proof.graphResults.length]")
    page.keyboard.press("Control+b")
    page.wait_for_function("old=>proof.graphResults.length>old",arg=counts[1],timeout=35000)
    assert page.evaluate("()=>proof.builds.length")==counts[0]+1
    assert page.evaluate("()=>proof.graphResults.at(-1).exactBlueprint.visuals.some(v=>v.node==='keyboard-box')")
    assert not any("Block" in line for line in logs(page))

if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("--chromium",default=os.environ.get("CHROMIUM_PATH"))
    parser.add_argument("--case",choices=("model","graph","all"),default="all")
    args=parser.parse_args()
    if urlsplit(args.url).hostname not in {"localhost","127.0.0.1","::1"}:parser.error("Use a loopback URL.")
    with sync_playwright() as p:
        browser=p.chromium.launch(executable_path=args.chromium,args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        try:
            cases={"model":(test_model,),"graph":(test_graph,),"all":(test_model,test_graph)}
            for test in cases[args.case]:
                page=browser.new_page(viewport={"width":1640,"height":960},locale="en-US")
                page.add_init_script(OBSERVE)
                errors=[];page.on("pageerror",lambda e:errors.append(str(e)))
                test(page,args.url)
                assert not errors,errors
                page.close()
                print("PASS:",test.__name__,flush=True)
        finally:
            browser.close()
