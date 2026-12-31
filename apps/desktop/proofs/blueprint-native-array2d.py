#!/usr/bin/env python3
"""Exercise Array2D's true production WASM outputs, both sinks and one native Bake.

Serve the matching production bundle at loopback. This proof instruments real
worker receipts, not substitutes; it also checks native saved history + cold
reopen. SwiftShader validates UI correctness, not hardware frame-time SLA.
"""
import argparse
import io
import json
import math
import os
import re
from pathlib import Path
from urllib.parse import urlsplit

from PIL import Image
from playwright.sync_api import expect, sync_playwright

OBSERVE = """
window.arrayReceipts=[]; window.nativeMutations=[];
const BaseWorker=window.Worker;
window.Worker=class extends BaseWorker {
  constructor(url,opts){
    super(url,opts);
    if(String(url).includes("evaluation.worker"))
      this.addEventListener("message",e=>{if(e.data.result)window.arrayReceipts.push(e.data.result);});
    if(String(url).includes("kernelSessionV2.worker")){
      const requests=new Map();const old=this.postMessage.bind(this);
      this.postMessage=(message,...rest)=>{
        if(typeof message?.input==="string"){
          const request=JSON.parse(message.input);
          if(["bake_blueprint_exact","execute"].includes(request.op))requests.set(message.id,request);
        }
        return old(message,...rest);
      };
      this.addEventListener("message",e=>{
        const request=requests.get(e.data.id);
        if(request&&typeof e.data.output==="string"){
          requests.delete(e.data.id);
          window.nativeMutations.push({request,reply:JSON.parse(e.data.output)});
        }
      });
    }
  }
};
"""


def integer(v):
    return {"kind": "Int", "value": v}


def f(v):
    return {"kind": "Float", "value": v}


def p(x, y, z):
    return {"kind": "Vec3", "value": {"x": x, "y": y, "z": z}}


def node(id, kind, pos, params=None, **extra):
    return dict(id=id, kind=kind, position=pos, params=params or {}, **extra)


def wire(a, ap, b, bp):
    return dict(id=f"{a}.{ap}/{b}.{bp}", from_node=a, from_pin=ap, to_node=b, to_pin=bp)


def fixture(merge):
    return {"version": "1.0", "name": "Native Array2D two sinks", "description": "Synthetic decimal construction grid",
        "nodes": [
            node("columns", "input.int_slider", [10, 0], {"value": integer(2), "min": integer(0), "max": integer(8)}, label="Array columns"),
            node("rows", "input.int_slider", [10, 165], {"value": integer(1), "min": integer(0), "max": integer(6)}, label="Array rows"),
            node("toggle", "input.bool_toggle", [10, 315], {"value": {"kind": "Bool", "value": merge}}, label="Evaluated merge"),
            node("source", "solid.box", [10, 455], {"width": f(2), "depth": f(1), "height": f(3), "center": p(0.15, 0.23, 0.75)}, preview=False),
            node("array", "list.array_2d", [340, 140], {"count_x": integer(2), "count_y": integer(1), "step_x": f(3.6),
                "step_y": f(0.15), "step_z": f(3.2), "merge": {"kind": "Bool", "value": not merge}}, preview=True),
            node("g", "output.viewport", [685, 140], {"name": {"kind": "String", "value": "Geometry sink"}}, label="Geometry sink"),
            node("l", "output.viewport", [685, 310], {"name": {"kind": "String", "value": "List sink"}}, label="List sink"),
            node("line", "curve.line", [685, 485], {"start": p(-4, -2, 0), "end": p(-2, -2, 0)}, preview=True),
        ], "wires": [
            wire("columns", "value", "array", "count_x"), wire("rows", "value", "array", "count_y"),
            wire("toggle", "value", "array", "merge"), wire("source", "geometry", "array", "geometry"),
            wire("array", "geometry", "g", "geometry"), wire("array", "list", "l", "geometry"),
        ]}


def issue(page, command):
    cmd = page.locator(".command-bar__input")
    cmd.fill(command)
    cmd.press("Enter")


def saved(page):
    with page.expect_download() as download:
        issue(page, "Save")
    return json.loads(Path(download.value.path()).read_bytes())


def status_count(page, count):
    expect(page.locator(".rhino-status-bar__selection-total")).to_have_text(re.compile(r"/\s*" + str(count) + r"\s+objects"), timeout=120000)


def pixels(canvas):
    image = Image.open(io.BytesIO(canvas.screenshot())).convert("RGB")
    return sum(r > 100 and r - max(g, b) > 25 for r, g, b in image.getdata())


def wait_pixels(page, canvas, reference, sign):
    samples = []
    for _ in range(25):
        count = pixels(canvas)
        samples.append(count)
        if sign * (count - reference) > 25:
            return count
        page.wait_for_timeout(200)
    raise AssertionError(f"Visible Array2D bodies did not change: {samples} vs {reference}")


def receipt(page, nx, ny, merge, after=-1):
    count = nx * ny
    page.wait_for_function("""([n,prior,merge])=>{
      let r=arrayReceipts.at(-1);let pin=r?.exactBlueprint?.pins?.[0];
      return arrayReceipts.length>prior && r?.exactBlueprint?.complete===true &&
        r.diagnostics.length===0 && r.meshes.length===n && r.curves.length===0 &&
        r.blueprintVisuals?.some(v=>v.node==="line"&&v.kind==="curve") &&
        r.exactBlueprint.pins.length===1 && pin.node==="array"&&pin.port==="list"&&pin.memberCount===n&&
        (merge ? pin.aliases?.includes("geometry")&&pin.aliases?.includes("list") : !pin.aliases?.length);
    }""", arg=[count, after, merge], timeout=120000)
    r = page.evaluate("arrayReceipts.at(-1)")
    assert len({m["id"] for m in r["meshes"]}) == count
    for i, mesh in enumerate(r["meshes"]):
        coords = mesh["positions"]
        center = [(min(q[k] for q in coords) + max(q[k] for q in coords)) / 2 for k in range(3)]
        expected = [0.15 + (i % nx) * 3.6, 0.23 + (i // nx) * 0.15, 0.75 + (i // nx) * 3.2]
        assert all(math.isclose(a, b, abs_tol=1e-7) for a, b in zip(center, expected)), (i, center, expected)
    assert next(v for v in r["blueprintVisuals"] if v["node"] == "line")["positions"] == [[0, 0, 0], [2, 0, 0]]
    return r


def current_bodies(project):
    assert project["schemaVersion"] == "tomo3d.project.kernel-session/2", project.keys()
    history = json.loads(project["kernelCheckpoint"])
    assert history["revision"] == project["kernelRevision"]
    rows = [history["snapshots"][idx] for idx in history["current"]]
    assert all(row["kind"] == "body" for row in rows), rows
    assert project["projectMetadata"]["meshes"] == [] and project["projectMetadata"]["curves"] == []
    return sorted(row["archive"] for row in rows)


def page_for(browser):
    page = browser.new_page(locale="en-US", viewport={"width": 1840, "height": 1100}, accept_downloads=True)
    page.set_default_timeout(120000)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.add_init_script(OBSERVE)
    return page, errors


def run(browser, args, merge):
    page, errors = page_for(browser)
    page.goto(args.url, wait_until="domcontentloaded")
    graph = fixture(merge)
    page.get_by_label("Open TOMO3D project").set_input_files({
        "name": "native-array2d.orbp", "mimeType": "application/json", "buffer": json.dumps(graph).encode()})
    expect(page.locator(".command-bar__log-text").filter(has_text="native-array2d.orbp").last).to_be_visible(timeout=120000)
    if not page.locator(".bp-root").is_visible():
        issue(page, "Grasshopper")
    expect(page.get_by_test_id("gh-component-ribbon").get_by_role("tabpanel")).to_have_attribute("aria-busy", "false")
    page.get_by_role("button", name="Fit View", exact=True).click()
    toggle = page.get_by_role("button", name="Live 3D preview", exact=True)
    if toggle.get_attribute("aria-pressed") == "false":
        toggle.click()
    canvas = page.locator(".pane--viewport .viewport3d canvas").first
    expect(canvas).to_be_visible(timeout=120000)
    status_count(page, 0)
    receipt(page, 2, 1, merge)
    nx, ny = 2, 1
    if merge:
        def set_slider(label, value):
            prior = page.evaluate("arrayReceipts.length")
            slider = page.get_by_role("textbox", name=label+" value", exact=True)
            slider.fill(str(value))
            slider.press("Enter")
            return prior
        prior = set_slider("Array columns", 6)
        receipt(page, 6, 1, True, prior)
        prior = set_slider("Array rows", 2)
        receipt(page, 6, 2, True, prior)
        prior = set_slider("Array rows", 4)
        nx, ny = 6, 4
        receipt(page, nx, ny, True, prior)
    count = nx * ny
    issue(page, "ZoomExtents")
    page.wait_for_timeout(500)
    on = pixels(canvas)
    eye = page.locator('[data-bp-id="array"]')
    eye.get_by_role("button", name="Hide viewport preview", exact=True).click()
    page.wait_for_function('''()=>{let r=arrayReceipts.at(-1);return r?.exactBlueprint?.complete===true&&
      r.meshes.length===0&&r.exactBlueprint.pins.length===0&&r.blueprintVisuals?.some(v=>v.node==="line");}''')
    off = wait_pixels(page, canvas, on, -1)
    eye.get_by_role("button", name="Show viewport preview", exact=True).click()
    receipt(page, nx, ny, merge)
    restored = wait_pixels(page, canvas, off, 1)
    blank = saved(page)
    metadata = blank.get("projectMetadata", blank)
    assert metadata["meshes"] == [] and metadata["curves"] == [] and not metadata.get("canonicalBodies")
    if "kernelCheckpoint" in blank:
        assert current_bodies(blank) == []
    assert not page.evaluate("nativeMutations.some(c=>c.request.op==='bake_blueprint_exact')")
    log = page.locator(".command-bar__log-text")
    geom_sink = page.locator('[data-bp-id="g"]')
    list_sink = page.locator('[data-bp-id="l"]')
    geom_sink.locator(".bp-node__header").click()
    if not merge:
        page.get_by_test_id("bp-bake-btn").click()
        expect(log.filter(has_text="Bake: no unambiguous current exact outputs for this selection.").last).to_be_visible()
        assert not page.evaluate("nativeMutations.some(c=>c.request.op==='bake_blueprint_exact')")
        list_sink.locator(".bp-node__header").click()
    else:
        list_sink.locator(".bp-node__header").click(modifiers=["Shift"])
        expect(geom_sink).to_have_class(re.compile("is-selected"))
        expect(list_sink).to_have_class(re.compile("is-selected"))
    page.get_by_test_id("bp-bake-btn").click()
    expect(log.filter(has_text=f"Bake: {count} exact B-Rep bodies in one Rust edit.").last).to_be_visible(timeout=120000)
    status_count(page, count)
    writes = page.evaluate("nativeMutations.filter(c=>c.request.op==='bake_blueprint_exact')")
    assert len(writes) == 1 and writes[0]["reply"]["ok"], writes
    call = writes[0]
    outputs = call["request"]["blueprint"]["outputs"]
    assert len(outputs) == count
    assert len({row["body"] for row in outputs}) == count
    assert [(row["node"],row["port"],row["item"]) for row in outputs] == [("array","list",i) for i in range(count)]
    assert call["reply"]["revision"] == call["request"]["expectedRevision"] + 1
    before = saved(page)
    bodies = current_bodies(before)
    assert len(bodies) == count and len(set(bodies)) == count
    issue(page, "Undo")
    status_count(page, 0)
    undone = saved(page)
    assert undone["kernelRevision"] == before["kernelRevision"] + 1 and current_bodies(undone) == []
    issue(page, "Redo")
    status_count(page, count)
    redone = saved(page)
    assert redone["kernelRevision"] == undone["kernelRevision"] + 1 and current_bodies(redone) == bodies
    fresh, cold_errors = page_for(browser)
    fresh.goto(args.url, wait_until="domcontentloaded")
    fresh.get_by_label("Open TOMO3D project").set_input_files({
        "name":"native-array2d-cold.tomo3d.json","mimeType":"application/json","buffer":json.dumps(redone).encode()})
    status_count(fresh, count)
    cold = saved(fresh)
    assert current_bodies(cold) == bodies and cold["kernelRevision"] == redone["kernelRevision"]
    assert not errors and not cold_errors, (errors, cold_errors)
    print(json.dumps({"merge":merge,"rows":ny,"columns":nx,"native_baked_bodies":count,
        "bake_requests":len(writes),"undo_redo_cold_reopen":True,"pixels":[on,off,restored],
        "independent_curve_preview":True,"native_revision":cold["kernelRevision"]}), flush=True)
    if args.evidence:
        folder=Path(args.evidence)
        folder.mkdir(parents=True,exist_ok=True)
        (folder/f"array-merge-{merge}.tomo3d.json").write_text(json.dumps(cold),encoding="utf-8")
        fresh.screenshot(path=str(folder/f"array-merge-{merge}.png"))
    fresh.close()
    page.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("--chromium", default=os.getenv("CHROMIUM_PATH", "/tmp/chromium"))
    parser.add_argument("--evidence")
    args = parser.parse_args()
    if urlsplit(args.url).hostname not in {"127.0.0.1", "localhost", "::1"}:
        parser.error("Use a loopback production URL.")
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=args.chromium, headless=True, args=[
            "--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        try:
            for merge in (False, True):
                run(browser, args, merge)
        finally:
            browser.close()
