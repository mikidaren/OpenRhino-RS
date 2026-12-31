#!/usr/bin/env python3
"""Actual graph-local native topology preview, linked features, edits and no CAD writes."""
import io
import json
import math
import os
import sys
from pathlib import Path

from PIL import Image
from playwright.sync_api import expect, sync_playwright


def issue(page, text):
    entry = page.locator(".command-bar__input")
    entry.fill(text)
    entry.press("Enter")


def save(page):
    with page.expect_download() as download:
        issue(page, "Save")
    return json.loads(Path(download.value.path()).read_bytes())


def red_pixels(canvas):
    image = Image.open(io.BytesIO(canvas.screenshot())).convert("RGB")
    return sum(1 for r, g, b in image.getdata() if r > 120 and r - max(g, b) > 40)


def scalar(v):
    return {"kind": "Float", "value": v}


def vec(x, y, z):
    return {"kind": "Vec3", "value": {"x": x, "y": y, "z": z}}


def node(id, kind, pos, params=None, visible=True, label=None):
    return dict(id=id, kind=kind, position=pos, params=params or {}, preview=visible,
                **({"label": label} if label else {}))


def wire(a, ap, b, bp):
    return dict(id=f"{a}.{ap}/{b}.{bp}", from_node=a, from_pin=ap, to_node=b, to_pin=bp)


with sync_playwright() as pw:
    browser = pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
        args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
    url = sys.argv[1]
    fresh = browser.new_page(viewport={"width": 1550, "height": 1000}, locale="en-US")
    fresh.goto(url, wait_until="domcontentloaded")
    expect(fresh.locator(".pane--viewport .viewport3d canvas").first).to_be_visible(timeout=120000)
    document = save(fresh)
    fresh.close()
    page = browser.new_page(viewport={"width": 1550, "height": 1000}, locale="en-US")
    page.set_default_timeout(120000)
    errors = []
    page.on("pageerror", lambda error: errors.append(str(error)))
    page.add_init_script('localStorage.setItem("tomo.workbench.layout.v1","blueprint");')
    # Observe actual worker replies, never intercept or replace evaluation.
    page.add_init_script('''window.bpRefReplies=[];const WorkerImpl=window.Worker;
      window.Worker=class extends WorkerImpl{constructor(url,opts){super(url,opts);
      if(String(url).includes("evaluation.worker"))this.addEventListener("message",e=>{
        if(e.data.result)window.bpRefReplies.push(e.data.result);
      });}};''')
    page.goto(url, wait_until="domcontentloaded")
    graph = {"version": "1", "name": "Source-qualified topology", "description": "", "nodes": [
        node("height", "input.float_slider", [15, 10], {"value": scalar(2), "min": scalar(1), "max": scalar(6)}, label="Native height"),
        node("box", "solid.box", [40, 150], {"width": scalar(4), "depth": scalar(3), "center": vec(0.15, 0.23, 0.75)}, False),
        node("rot", "transform.rotate_z", [320, 150], {"angle_deg": scalar(30)}, False),
        node("parts", "brep.deconstruct_topology", [580, 150], visible=False),
        node("edge", "brep.select_edges", [860, 150], {"direction": vec(0, 0, 1)}, label="Native edges"),
        node("face", "brep.select_faces", [860, 430], {"direction": vec(0, 0, 1)}, label="Native face"),
        node("edit", "solid.fillet_edges_exact", [1140, 150], {"radius": scalar(0.2)}, False),
    ], "wires": [
        wire("height", "value", "box", "height"), wire("box", "geometry", "rot", "geometry"),
        wire("rot", "geometry", "parts", "geometry"), wire("parts", "edges", "edge", "edges"),
        wire("parts", "faces", "face", "faces"), wire("rot", "geometry", "edit", "geometry"),
        wire("edge", "edges", "edit", "edges"),
    ]}
    document["blueprint"] = graph
    page.get_by_label("Open TOMO3D project").set_input_files({
        "name":"topology-preview.tomo3d.json", "mimeType":"application/json", "buffer":json.dumps(document).encode(),
    })
    def refs_count(count):
        page.wait_for_function('''n=>{let r=bpRefReplies.at(-1);
          return r?.exactBlueprint?.complete===true&&(r.blueprintVisuals?.length??0)===n;}''', arg=count)
    refs_count(2)
    toggle = page.get_by_role("button", name="Live 3D preview", exact=True)
    if toggle.get_attribute("aria-pressed") == "false":
        toggle.click()
    canvas = page.locator(".pane--viewport .viewport3d canvas").first
    expect(canvas).to_be_visible(timeout=120000)
    def check_native(height):
        result = page.evaluate("bpRefReplies.at(-1)")
        assert not result["diagnostics"], result["diagnostics"]
        assert result["meshes"] == [] and result["curves"] == [] and result["exactBlueprint"]["pins"] == []
        v = next(row for row in result["blueprintVisuals"] if row["node"] == "edge")
        assert v["topologyKind"] == "edge" and v["port"] == "edges"
        member = v["members"][0]
        assert (member["sourceNode"], member["sourcePort"], member["item"]) == ("rot", "geometry", 0)
        assert len(member["items"]) == 4
        for e in member["items"]:
            assert len(e["positions"]) == 2 and abs(math.dist(*e["positions"]) - height) < 1e-9
        f = next(row for row in result["blueprintVisuals"] if row["node"] == "face")
        assert f["topologyKind"] == "face" and len(f["members"][0]["items"]) == 1
        assert len(f["members"][0]["items"][0]["indices"]) == 6
        return [e["topologyId"] for e in member["items"]]
    edges_before = check_native(2)
    issue(page, "ZE")
    page.wait_for_timeout(500)
    pixels_on = red_pixels(canvas)
    slider = page.get_by_role("textbox", name="Native height value", exact=True)
    slider.fill("5")
    slider.press("Enter")
    page.wait_for_function('''()=>{let v=bpRefReplies.at(-1)?.blueprintVisuals?.find(x=>x.node==="edge");
      return v?.members[0]?.items.every(e=>Math.abs(e.positions[0][2]-e.positions[1][2])===5);}''')
    edges_after = check_native(5)
    assert edges_before == edges_after
    def eye(id, show):
        page.locator(f'[data-bp-id="{id}"]').get_by_role("button",
          name=("Show viewport preview" if show else "Hide viewport preview"), exact=True).click()
    eye("edge", False)
    eye("face", False)
    refs_count(0)
    page.wait_for_timeout(500)
    pixels_off = red_pixels(canvas)
    assert pixels_off < pixels_on, (pixels_on, pixels_off)
    eye("face", True)
    refs_count(1)
    page.wait_for_timeout(500)
    face_pixels = red_pixels(canvas)
    assert face_pixels > pixels_off, (pixels_off, face_pixels)
    eye("face", False)
    eye("parts", True)
    refs_count(1)
    vertex = page.evaluate("bpRefReplies.at(-1).blueprintVisuals[0]")
    assert vertex["node"] == "parts" and vertex["topologyKind"] == "vertex"
    assert len(vertex["members"][0]["items"]) == 8
    page.get_by_test_id("bp-bake-all-btn").click()
    expect(page.locator(".command-bar__log-text").filter(has_text="Bake: compile a current supported exact Blueprint output first.").last).to_be_visible(timeout=20000)
    saved = save(page)
    assert saved["meshes"] == document["meshes"] and saved["curves"] == document["curves"]
    assert saved.get("canonicalBodies", []) == document.get("canonicalBodies", [])
    assert not errors, errors
    print(json.dumps({"edge_ids":edges_after,"edge_length_before":2,"edge_length_after":5,
        "face_triangle_indices":6,"vertices":8,"pixels_on":pixels_on,"pixels_hidden":pixels_off,
        "face_pixels_restored":face_pixels,"native_cad_writes":0}))
    browser.close()
