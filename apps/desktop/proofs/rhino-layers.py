#!/usr/bin/env python3
"""Run the live Rhino Layers / document-state lifecycle on a loopback dist."""

import argparse
import json
import os
from pathlib import Path
from urllib.parse import urlsplit

from playwright.sync_api import expect, sync_playwright

GLOBAL_KEY = "tomo3d.layerStates.v1"
SEED = [{
    "name": "Unrelated Legacy Project", "createdAt": 1,
    "layers": [{"name": "Default", "visible": True, "locked": False, "color": "#ffffff"}],
}]
TEMPLATE = ["Default", "Layer 01", "Layer 02", "Layer 03", "Layer 04", "Layer 05"]
REORDERED = ["Default", "Layer 01", "Layer 03", "Layer 02", "Layer 04", "Layer 05"]


def run(page, url):
    errors = []
    page.set_default_timeout(8000)
    page.on("pageerror", lambda e: errors.append(str(e)))
    page.on("dialog", lambda d: d.accept() if d.type == "confirm" else d.dismiss())
    page.add_init_script(f"""localStorage.setItem({json.dumps(GLOBAL_KEY)}, {json.dumps(json.dumps(SEED))})""")
    page.goto(url, wait_until="domcontentloaded")
    box = page.get_by_role("region", name="Layer Manager")
    rail = page.locator(".right-rail")
    command = page.locator(".command-bar__input")
    canvas = page.locator(".viewport3d canvas").first
    expect(canvas).to_be_visible(timeout=30000)

    def issue(line):
        command.fill(line)
        command.press("Enter")

    def layers():
        if not box.is_visible():
            rail.locator("[data-panel=Layers]").click()
        return box.get_by_role("table", name="Layers")

    def names():
        return layers().get_by_role("row").evaluate_all(
            "rows => rows.map(row => row.querySelector('button:nth-child(2)').textContent.trim())"
        )

    def open_states():
        issue("LayerStateManager")
        panel = page.get_by_role("region", name="Layer States")
        expect(panel).to_be_visible()
        expect(panel.get_by_text(SEED[0]["name"], exact=True)).to_have_count(0)
        return panel

    table = layers()
    expect(table.get_by_role("row")).to_have_count(6)
    assert names() == TEMPLATE, names()
    expect(table.get_by_role("button", name="Current layer: Default")).to_have_attribute("aria-pressed", "true")
    expect(box.get_by_text("6 layers · 0 selected", exact=True)).to_be_visible()
    expect(box.get_by_text("Layer DXF", exact=True)).to_have_count(0)
    expect(box.get_by_text("Layer States", exact=True)).to_have_count(0)
    controls = box.get_by_role("group", name="Layer controls").get_by_role("button")
    expect(controls).to_have_count(7)
    sizes = controls.evaluate_all("""buttons => buttons.map(b => {
        const r = b.getBoundingClientRect(), icon = b.querySelector('svg').getBoundingClientRect();
        return [r.width, r.height, icon.width, icon.height, r.y];
    })""")
    assert all(abs(k - v) < .15 for row in sizes for k, v in zip(row, [32, 32, 18, 18])), sizes
    assert len({r[-1] for r in sizes}) == 1, sizes
    expect(box.get_by_role("button", name="New Sublayer")).to_be_disabled()
    box.get_by_role("button", name="Filter Layers").click()
    search = box.get_by_role("textbox", name="Search layers")
    expect(search).to_be_focused()
    search.fill("Layer 03")
    expect(table.get_by_role("row")).to_have_count(1)
    search.press("Escape")
    expect(table.get_by_role("row")).to_have_count(6)
    table.get_by_role("row").filter(has=page.get_by_role("button", name="Layer 03", exact=True)).press("Space")
    expect(box.get_by_text("6 layers · 1 selected", exact=True)).to_be_visible()
    box.get_by_role("button", name="Move Layer Up").click()
    assert names() == REORDERED, names()
    expect(table.get_by_role("button", name="Current layer: Default")).to_have_attribute("aria-pressed", "true")

    manager = open_states()
    expect(manager.get_by_text("No saved states", exact=True)).to_be_visible()
    manager.get_by_role("textbox", name="Layer state name").fill("Sheet setup")
    manager.get_by_role("button", name="Save State").click()
    expect(manager.get_by_role("button", name="Restore layer state Sheet setup")).to_be_visible()

    with page.expect_download() as download:
        issue("Save")
    saved = Path(download.value.path()).read_bytes()
    saved_document = json.loads(saved)
    assert [layer["name"] for layer in saved_document["layers"]] == REORDERED
    assert [state["name"] for state in saved_document["layerStates"]] == ["Sheet setup"]
    assert saved_document["activeLayer"] == "Default"
    assert page.evaluate("(key) => JSON.parse(localStorage.getItem(key))", GLOBAL_KEY) == SEED

    issue("New")
    expect(manager.get_by_text("No saved states", exact=True)).to_be_visible()
    assert names() == TEMPLATE, names()
    assert page.evaluate("(key) => JSON.parse(localStorage.getItem(key))", GLOBAL_KEY) == SEED

    ingress = page.get_by_label("Open TOMO3D project")
    ingress.set_input_files({"name": "layer-proof.tomo3d.json", "mimeType": "application/json", "buffer": saved})
    page.wait_for_function("""order => {
      const table = document.querySelector('[role=table][aria-label=Layers]');
      return table && Array.from(table.querySelectorAll('[role=row]')).map(row=>
        row.querySelector('button:nth-child(2)').textContent.trim()).join()===order.join();
    }""", arg=REORDERED)
    manager = open_states()
    expect(manager.get_by_role("button", name="Restore layer state Sheet setup")).to_be_visible()

    other = dict(saved_document)
    other["name"] = "Independent project"
    other["layers"] = [{"name": "Default", "color": [40, 70, 100]}, {"name": "Site", "color": [35, 110, 200]}]
    other.pop("layerStates")
    ingress.set_input_files({"name": "independent.tomo3d.json", "mimeType": "application/json",
                             "buffer": json.dumps(other).encode()})
    expect(manager.get_by_text("No saved states", exact=True)).to_be_visible()
    assert names() == ["Default", "Site"], names()
    assert page.evaluate("(key) => JSON.parse(localStorage.getItem(key))", GLOBAL_KEY) == SEED
    assert not errors, errors
    print("PASS: seven 32/18px controls, Rhino defaults, persisted order, and isolated Layer States across Save/New/Open")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("--chromium", default=os.environ.get("CHROMIUM_PATH"))
    args = parser.parse_args()
    if urlsplit(args.url).hostname not in {"localhost", "127.0.0.1", "::1"}:
        parser.error("Use a loopback URL.")
    with sync_playwright() as p:
        browser = p.chromium.launch(
            executable_path=args.chromium, args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
        )
        page = browser.new_page(viewport={"width": 1640, "height": 960}, device_scale_factor=1)
        try:
            run(page, args.url)
        finally:
            browser.close()
