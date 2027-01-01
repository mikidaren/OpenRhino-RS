"""Real loopback Chromium witness for native graph routing in the Rhino dock."""
import os
import runpy
import sys
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

url = sys.argv[1]
assert urlsplit(url).hostname in {"localhost", "127.0.0.1", "::1"}
shared = runpy.run_path(str(Path(__file__).with_name("rhino-protected-picker.py")))
observe = shared["OBSERVE"]
with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"], args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    page = browser.new_page(viewport={"width": 1600, "height": 950}, locale="en-US")
    page.add_init_script(observe + "\nlocalStorage.setItem('tomo3d.viewportInteraction.v1','rhino');")
    page.set_default_timeout(25000)
    page.on("dialog", lambda d: d.accept() if d.type == "confirm" else d.dismiss())
    page.goto(url, wait_until="domcontentloaded")
    expect(page.locator(".viewport3d canvas").first).to_be_visible(timeout=90000)
    cmd = page.locator(".command-bar__input")
    layers = page.get_by_role("region", name="Layer Manager")
    disclosure = page.locator('details[aria-label="Native Rhino document"]')
    walls = page.get_by_text("Native parameter links", exact=False)
    def issue(text):
        shared["issue"](page, text)
    def mark():
        return page.evaluate("proof.calls.length")
    def graph(start, predicate):
        return page.wait_for_function("""([start, kind]) => proof.calls.slice(start).findLast(c=>{
          const g=c.reply.result?.documentGraph;
          return c.request.op==='read' && g?.status==='ready' && (kind==='group' ? g.groups.length===1&&g.instances.length===0 : kind==='block' ? g.instances.length===1 : g.layers.length>=7);
        })?.reply.result.documentGraph""", arg=[start, predicate]).json_value()
    def panel(name):
        page.locator(f"[data-panel={name}]").click()
    def assert_layers():
        if not layers.is_visible(): panel("Layers")
        expect(layers).to_be_visible()
        expect(layers.get_by_role("group", name="Layer controls")).to_be_visible()
        expect(disclosure).to_have_count(0)
        expect(walls).to_have_count(0)
    assert_layers()
    print("Fresh layers clean",flush=True)
    expect(layers.get_by_role("table", name="Layers").get_by_role("row")).to_have_count(6)
    for x in (0, 3):
        start=mark()
        issue(f"Line From={x}m,0m,0m To={x}m,4m,0m")
        page.wait_for_function("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='line'&&c.reply.ok)",arg=start)
    print("Native lines created",flush=True)
    layers.get_by_role("button", name="New Layer", exact=True).click()
    layers.get_by_role("button", name="Create layer", exact=True).click()
    try:
        expect(layers.get_by_role("table", name="Layers").get_by_role("row")).to_have_count(7,timeout=15000)
    except Exception:
        print(repr(page.locator("body").inner_text()[:3000]), flush=True)
        print(page.evaluate("proof.calls.slice(-6)"),flush=True)
        raise
    assert_layers()
    issue("SelAll")
    start=mark(); issue("Group Name=Study")
    grouped=graph(start,"group")
    print("Native group created",flush=True)
    assert grouped["groups"][0]["name"]=="Study"
    assert_layers()
    panel("Properties")
    expect(disclosure).to_contain_text("Native Rhino document \u00b7 0 instances")
    expect(layers).to_have_count(0)
    panel("Layers"); assert_layers()
    # Start an independent document so group selection semantics cannot interfere with the block witness.
    issue("New")
    expect(layers.get_by_role("table", name="Layers").get_by_role("row")).to_have_count(6)
    start=mark(); issue("Line From=0m,0m,0m To=0m,4m,0m")
    page.wait_for_function("m=>proof.calls.slice(m).some(c=>c.request.command?.type==='line'&&c.reply.ok)",arg=start)
    layers.get_by_role("button", name="New Layer", exact=True).click()
    layers.get_by_role("button", name="Create layer", exact=True).click()
    expect(layers.get_by_role("table", name="Layers").get_by_role("row")).to_have_count(7)
    issue("SelAll")
    start=mark(); issue('ChangeLayer Layer="Layer 01"')
    page.wait_for_function("m=>proof.calls.slice(m).some(c=>c.request.op==='read'&&c.reply.result?.documentGraph?.objects?.length===1)",arg=start)
    issue("SelAll")
    start=mark(); issue("Block Name=StudyBlock")
    expect(page.locator(".command-bar__prompt-text")).to_contain_text("insertion base point")
    xy=page.evaluate("""() => { const {canvas,camera,vp}=[...proof.frames.values()].find(f=>f.canvas.isConnected);
      const r=canvas.getBoundingClientRect(),p=camera.position.clone().set(0,0,0).project(camera);
      return [r.left+(vp.x+(p.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(p.y+1)*vp.h/2)*r.height/canvas.height]; }""")
    page.mouse.click(*xy)
    try:
        blocked=graph(start,"block")
    except Exception:
        print(page.locator(".command-bar__log-text").all_text_contents()[-10:],flush=True)
        print(page.evaluate("proof.calls.slice(-10).map(c=>({op:c.request.op,command:c.request.command?.type,edit:c.request.command?.edit?.kind,ok:c.reply.ok,error:c.reply.error,rev:c.reply.revision,instances:c.reply.result?.documentGraph?.instances?.length}))"),flush=True)
        raise
    print("Native block created",flush=True)
    assert len(blocked["instances"])==1 and blocked["definitions"][0]["name"]=="StudyBlock"
    assert_layers()
    panel("Properties")
    expect(disclosure).to_contain_text("1 instances")
    expect(walls).to_be_visible()
    panel("Layers"); assert_layers()
    with page.expect_download() as saved:
        issue("Save")
    data=Path(saved.value.path()).read_bytes()
    page.reload(wait_until="domcontentloaded")
    expect(page.locator(".viewport3d canvas").first).to_be_visible(timeout=90000)
    start=mark()
    page.get_by_label("Open TOMO3D project").set_input_files({"name":"layer-routing.tomo3d.json","mimeType":"application/json","buffer":data})
    graph(start,"block")
    assert_layers()
    panel("Properties")
    expect(disclosure).to_contain_text("1 instances")
    panel("Layers"); assert_layers()
    expect(layers.get_by_role("table", name="Layers").get_by_role("row")).to_have_count(7)
    print("PASS live Rhino: fresh, new layer, 0-instance group, block, property inspection, cold reopen; no native disclosures on Layers",flush=True)
    page.close()
    sketch = browser.new_page(viewport={"width":1600,"height":950},locale="en-US")
    sketch.add_init_script(observe + "\nlocalStorage.setItem('tomo3d.viewportInteraction.v1','sketchup');")
    sketch.on("dialog",lambda d:d.accept() if d.type=="confirm" else d.dismiss())
    sketch.goto(url,wait_until="domcontentloaded")
    tray=sketch.locator(".tomo-su-tray")
    expect(tray).to_be_visible(timeout=90000)
    sketch.get_by_label("Open TOMO3D project").set_input_files({"name":"layer-routing.tomo3d.json","mimeType":"application/json","buffer":data})
    sketch.wait_for_function("()=>proof.calls.some(c=>c.request.op==='read'&&c.reply.result?.documentGraph?.instances?.length===1)",timeout=60000)
    expect(tray).to_contain_text("Layer 06")
    expect(tray.locator('details[aria-label="Native Rhino document"]')).to_have_count(0)
    expect(tray.get_by_text("Native parameter links",exact=False)).to_have_count(0)
    print("PASS SketchUp tray: cold-open actual block and layer list without native diagnostics",flush=True)
    browser.close()
