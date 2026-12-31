"""Actual pointer wires and production WASM receipts for Curve -> Transform -> Extrude.

Run against the matching Wave 4 production build, not a mocked worker. The
closed-profile and open-line cases inspect real world preview bounds; only the
Rust native_curve_flow tests certify shell topology/volume.
"""
import argparse
import io
import json
import math
import os
from pathlib import Path
from PIL import Image
from playwright.sync_api import expect, sync_playwright


def vec(x, y, z):
    return {"kind": "Vec3", "value": {"x": x, "y": y, "z": z}}


def val(value):
    return {"kind": "Float", "value": value}


def fixture(closed):
    profile = {"center": vec(1, 2, 3), "width": val(6), "depth": val(4)} if closed else {
        "start": vec(1, 2, 3), "end": vec(7, 2, 3)}
    def node(id, kind, pos, params, **extra):
        return dict(id=id, kind=kind, position=pos, params=params, **extra)
    return {"version": "1.0", "name": "Native curve flow closed" if closed else "Native curve flow open",
            "description": "Independent synthetic architectural proof",
            "nodes": [
                node("source", "curve.rectangle" if closed else "curve.line", [35, 65], profile),
                node("move", "transform.move", [350, 65], {"offset": vec(10, -5, 2)}),
                node("scale", "transform.scale_xyz", [665, 65], {"sx": val(2), "sy": val(1), "sz": val(1), "center": vec(0, 0, 0)}),
                node("mirror", "transform.mirror", [665, 430], {"origin": vec(0, 0, 0), "normal": vec(1, 0, 0)}),
                node("extrude", "solid.extrude", [350, 430], {"direction": vec(0, 0, 7), "cap": {"kind": "Bool", "value": closed}}, preview=False),
            ], "wires": []}


def issue(page, cmd):
    command = page.locator(".command-bar__input")
    command.fill(cmd)
    command.press("Enter")


def save_graph(page):
    page.get_by_title("Arrange actions", exact=True).click()
    with page.expect_download() as download:
        page.get_by_title("Download graph as .orbp JSON", exact=True).click()
    return json.loads(Path(download.value.path()).read_bytes())


def save_project(page):
    with page.expect_download() as download:
        issue(page, "Save")
    return json.loads(Path(download.value.path()).read_bytes())


def bounds(points):
    assert points and all(all(math.isfinite(x) for x in p) for p in points)
    return [[min(p[k] for p in points) for k in range(3)], [max(p[k] for p in points) for k in range(3)]]


def near(actual, expected):
    assert all(abs(a-b)<1e-6 for p,q in zip(actual, expected) for a,b in zip(p,q)), (actual, expected)


def run(browser, url, closed):
    page = browser.new_page(locale="en-US", viewport={"width": 1840, "height": 1100}, accept_downloads=True)
    page.set_default_timeout(90000)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.add_init_script('''window.bpCurveReceipts=[];const BaseWorker=window.Worker;
    window.Worker=class extends BaseWorker{constructor(url,opts){super(url,opts);
    if(String(url).includes("evaluation.worker"))this.addEventListener("message",e=>{
      if(e.data.result)window.bpCurveReceipts.push(e.data.result);
    });}};''')
    page.goto(url, wait_until="domcontentloaded")
    graph = fixture(closed)
    page.get_by_label("Open TOMO3D project").set_input_files({
        "name":"native-curve-flow.orbp", "mimeType":"application/json", "buffer":json.dumps(graph).encode()})
    expect(page.locator(".command-bar__log-text").filter(has_text="native-curve-flow.orbp").last).to_be_visible(timeout=60000)
    if not page.locator(".bp-root").is_visible():
        issue(page, "Grasshopper")
    expect(page.get_by_test_id("gh-component-ribbon").get_by_role("tabpanel")).to_have_attribute("aria-busy", "false")
    page.get_by_role("button", name="Fit View", exact=True).click()
    auto=page.locator(".bp-toolbar").get_by_role("switch",name="Auto-Eval",exact=True)
    if auto.get_attribute("aria-checked")=="true": auto.click()

    def wire(a, out, b, inp):
        source=page.locator(f'[data-bp-id="{a}"] [data-bp-pin][data-pin-dir="Output"][data-pin-id="{out}"]')
        dest=page.locator(f'[data-bp-id="{b}"] [data-bp-pin][data-pin-dir="Input"][data-pin-id="{inp}"]')
        expect(source).to_be_visible();expect(dest).to_be_visible()
        source.drag_to(dest)
        expect(dest).to_have_attribute("data-bp-help-connected","true")

    wire("source","curve","move","geometry")
    wire("move","geometry","scale","geometry")
    wire("scale","geometry","mirror","geometry")
    count=page.evaluate("bpCurveReceipts.length")
    issue(page,"Build")
    page.wait_for_function('''prior=>{let r=bpCurveReceipts.at(-1);
      return bpCurveReceipts.length>prior && r?.exactBlueprint?.complete===true &&
      r.diagnostics.length===0 && r.meshes.length===0 &&
      r.blueprintVisuals?.some(v=>v.node==="mirror"&&v.port==="geometry"&&v.kind==="curve");}''',arg=count)
    result=page.evaluate("bpCurveReceipts.at(-1)")
    preview=next(v for v in result["blueprintVisuals"] if v["node"]=="mirror")
    o=preview["origin"]
    curve_bounds=bounds([[p[0]+o["x"],p[1]+o["y"],p[2]+o["z"]] for p in preview["positions"]])
    expected=[[-28,-5,5],[-16,-1,5]] if closed else [[-34,-3,5],[-22,-3,5]]
    near(curve_bounds,expected)
    assert result["exactBlueprint"]["pins"]==[], "Read-only transformed curve is not a bakeable body"

    wire("mirror","geometry","extrude","curve")
    eye=page.locator('[data-bp-id="extrude"]').get_by_role("button",name="Show viewport preview",exact=True)
    eye.click()
    count=page.evaluate("bpCurveReceipts.length")
    issue(page,"Build")
    page.wait_for_function('''prior=>{let r=bpCurveReceipts.at(-1);
      return bpCurveReceipts.length>prior&&r?.exactBlueprint?.complete===true&&
      r.diagnostics.length===0&&r.meshes.length===1&&r.exactBlueprint.pins.some(p=>p.node==="extrude"&&p.status==="ready");}''',arg=count)
    result=page.evaluate("bpCurveReceipts.at(-1)")
    body_bounds=bounds(result["meshes"][0]["positions"])
    near(body_bounds,[expected[0],[expected[1][0],expected[1][1],12]])
    assert len(result["exactBlueprint"]["pins"])==1
    issue(page,"ZoomExtents")
    canvas=page.locator(".pane--viewport .viewport3d canvas").first
    expect(canvas).to_be_visible()
    visible=0
    for _ in range(15):
        im=Image.open(io.BytesIO(canvas.screenshot())).convert("RGB")
        visible=sum(r>90 and r-max(g,b)>23 for r,g,b in im.getdata())
        if visible>25: break
        page.wait_for_timeout(200)
    assert visible>25, "Native extrusion preview did not appear in the viewport"

    archive=save_graph(page)
    assert [(w["from_node"],w["from_pin"],w["to_node"],w["to_pin"]) for w in archive["wires"]]==[
        ("source","curve","move","geometry"),("move","geometry","scale","geometry"),
        ("scale","geometry","mirror","geometry"),("mirror","geometry","extrude","curve")]
    scene=save_project(page)
    assert scene["meshes"]==[] and scene["curves"]==[] and not scene.get("canonicalBodies")
    page.get_by_test_id("bp-bake-all-btn").click()
    expect(page.locator(".command-bar__log-text").filter(has_text="Bake: 1 exact B-Rep bodies in one Rust edit.").last).to_be_visible()
    assert not errors, errors
    print(json.dumps({"profile":"closed rectangle" if closed else "open line",
        "curve_bounds_m":curve_bounds,"extrusion_bounds_m":body_bounds,"real_pointer_wires":4,
        "render_pixels":visible,"baked_native_bodies":1,"preview_wrote_scene":False}),flush=True)
    page.close()


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("url")
    parser.add_argument("--chromium",default=os.environ.get("CHROMIUM_PATH",os.environ.get("CHROMIUM_EXECUTABLE","/tmp/chromium")))
    args=parser.parse_args()
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=args.chromium,headless=True,args=[
            "--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        try:
            for closed in (True,False): run(browser,args.url,closed)
        finally:
            browser.close()
