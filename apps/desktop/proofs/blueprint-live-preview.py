#!/usr/bin/env python3
"""Verify real Rust Worker → left viewport → Blueprint node without baking."""
import io
import json
import os
import re
import sys
from pathlib import Path
from PIL import Image
from playwright.sync_api import expect, sync_playwright

OBSERVE = """() => {
  const NativeWorker = window.Worker;
  window.blueprintRequests = [];
  window.blueprintWorkerSpawns = 0;
  window.blueprintResults = [];
  window.Worker = class extends NativeWorker {
    constructor(url, options) {
      super(url, options);
      if (String(url).includes("evaluation.worker")) {
        blueprintWorkerSpawns += 1;
        this.addEventListener("message", e => { if (e.data.result) blueprintResults.push(e.data.result); });
      }
    }
    postMessage(value, ...rest) {
      if (value?.nodes && value?.wires) blueprintRequests.push(value);
      return super.postMessage(value, ...rest);
    }
  };
}"""

def issue(page, command):
    entry = page.locator(".command-bar__input")
    entry.fill(command)
    entry.press("Enter")

def save(page):
    with page.expect_download() as d:
        issue(page, "Save")
    return json.loads(Path(d.value.path()).read_bytes())

def colored_point(canvas, hue):
    im = Image.open(io.BytesIO(canvas.screenshot())).convert("RGB")
    w, h = im.size
    # Read-only previews are blended with the renderer's documented gray lock tint.
    # A face still differs by 30+ channel levels from neutral grid/background pixels.
    good = lambda rgb: rgb[hue] > 90 and rgb[hue] - max(rgb[i] for i in range(3) if i != hue) >= 23
    px = im.load()
    matches = [(x, y) for y in range(12, h-12, 4) for x in range(12,w-12,4)
               if all(good(px[x+dx,y+dy]) for dx,dy in ((0,0),(4,0),(-4,0),(0,-4),(0,4)))]
    assert len(matches) > 28, ("No rendered Blueprint face", hue, len(matches), im.size)
    mx=sum(p[0] for p in matches)/len(matches); my=sum(p[1] for p in matches)/len(matches)
    x,y=min(matches,key=lambda p:(p[0]-mx)**2+(p[1]-my)**2)
    return x * canvas.bounding_box()["width"] / w, y * canvas.bounding_box()["height"] / h

with sync_playwright() as pw:
    chrome = pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
    url=sys.argv[1]
    fresh=chrome.new_page(viewport={"width":1550,"height":1000},locale="en-US")
    fresh.goto(url)
    expect(fresh.locator(".pane--viewport")).to_be_visible()
    expect(fresh.locator(".pane--blueprint")).to_have_count(0)
    document=save(fresh)
    fresh.close()

    page=chrome.new_page(viewport={"width":1550,"height":1000},locale="en-US")
    errors=[]
    page.on("pageerror",lambda error:errors.append(str(error)))
    page.add_init_script("""if (!sessionStorage.u5FixtureBoot) {
      sessionStorage.u5FixtureBoot = "1"; localStorage.setItem("tomo.workbench.layout.v1","blueprint");
    }""")
    page.add_init_script(f"({OBSERVE})()")
    page.goto(url)
    expect(page.locator(".pane--blueprint")).to_be_visible()
    expect(page.locator(".pane--viewport")).to_have_count(0)
    graph={"version":"1","name":"Live box fixture","description":"","nodes":[
        {"id":"slider","kind":"input.float_slider","label":"Proof width","position":[60,60],
         "params":{"value":{"kind":"Float","value":6},"min":{"kind":"Float","value":0},"max":{"kind":"Float","value":25}}},
        {"id":"box","kind":"solid.box","label":"Proof box","position":[310,70],
         "params":{"depth":{"kind":"Float","value":4},"height":{"kind":"Float","value":3}}}],
        "wires":[{"id":"width-wire","from_node":"slider","from_pin":"value","to_node":"box","to_pin":"width"}]}
    document["blueprint"]=graph
    page.get_by_label("Open TOMO3D project").set_input_files({"name":"live-box.tomo3d.json","mimeType":"application/json","buffer":json.dumps(document).encode()})
    page.wait_for_function("""() => blueprintResults.some(r=>r.exactBlueprint?.visuals?.some(v=>v.node==="box"))""",timeout=35000)
    toggle=page.get_by_role("button",name="Live 3D preview",exact=True)
    if toggle.get_attribute("aria-pressed") == "false":
        toggle.click()
    expect(toggle).to_have_attribute("aria-pressed","true")
    canvas=page.locator(".pane--viewport .viewport3d canvas").first
    expect(canvas).to_be_visible()
    assert canvas.bounding_box()["x"] < page.locator(".pane--blueprint").bounding_box()["x"]
    expect(page.locator(".viewport3d canvas")).to_have_count(1)
    issue(page,"ZoomExtents")
    def x_extent(width):
        return page.wait_for_function("""(width) => {
          const r=blueprintResults.at(-1), xs=r?.meshes?.[0]?.positions?.map(p=>p[0]);
          return xs?.length && Math.abs(Math.max(...xs)-Math.min(...xs)-width)<1e-7;
        }""",arg=width,timeout=20000)
    x_extent(6)
    slider=page.get_by_role("textbox",name="Proof width value",exact=True)
    slider.fill("11")
    slider.press("Enter")
    x_extent(11)
    slider_node=page.locator('[data-bp-id="slider"]')
    box_node=page.locator('[data-bp-id="box"]')
    slider_node.locator(".bp-node__header").click()
    expect(slider_node).to_have_class(re.compile("is-selected"))
    x,y=colored_point(canvas,0)
    canvas.click(position={"x":x,"y":y})
    expect(box_node).to_have_class(re.compile("is-selected"))
    colored_point(canvas,1)
    assert page.evaluate("blueprintWorkerSpawns") == 1
    untouched=save(page)
    assert untouched["meshes"] == document["meshes"] and untouched["curves"] == document["curves"]
    assert untouched.get("canonicalBodies",[]) == document.get("canonicalBodies",[])
    toggle.click()
    expect(page.locator(".pane--viewport")).to_have_count(0)
    assert page.evaluate("localStorage.getItem('tomo.workbench.layout.v1')") == "blueprint"
    page.reload()
    expect(page.locator(".pane--blueprint")).to_be_visible()
    expect(page.locator(".pane--viewport")).to_have_count(0)
    assert not errors, errors
    print("PASS: one actual Rust Blueprint Worker updates the left 3D scene, physical output selects its node, no bake, default and explicit layout preserved")
    chrome.close()
