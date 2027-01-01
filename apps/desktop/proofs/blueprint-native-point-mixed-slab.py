#!/usr/bin/env python3
"""Real Chromium acceptance for a closed native point-list floorplate with circular/polygonal holes."""

import argparse
import json
import math
import os
import runpy
from pathlib import Path
from urllib.parse import urlsplit
from playwright.sync_api import expect, sync_playwright

base = runpy.run_path(str(Path(__file__).with_name("blueprint-native-curve-edit-surfaces.py")))
Workbench = base["Workbench"]
bounds = base["bounds"]
same_points = base["same_points"]
meshes_for = base["meshes_for"]
project_bodies = base["project_bodies"]
FIXTURE = Path(__file__).with_name("fixtures") / "native-point-mixed-slab.orbp"
EXPECTED_AREA = 48.0 - 1.96 - math.pi * 0.64


def run(browser, args, zh):
    graph = json.loads(FIXTURE.read_text(encoding="utf-8"))
    wires = graph.pop("wires")
    graph["wires"] = []
    out = Path(args.evidence) / ("zh" if zh else "en")
    out.mkdir(parents=True, exist_ok=True)
    w = Workbench(browser, args.url, graph, zh, out)
    try:
        handle = w.page.locator(".split-handle")
        if handle.is_visible():
            box = handle.bounding_box()
            x, y = box["x"] + box["width"] / 2, box["y"] + box["height"] / 2
            w.page.mouse.move(x, y)
            w.page.mouse.down()
            w.page.mouse.move(x - 400, y, steps=8)
            w.page.mouse.up()
            w.page.get_by_role("button", name=w.t("Fit View", "全图缩放"), exact=True).click()
        w.hover_help("plate", ".bp-node__title", w.t("polygonal", "多边形"), w.t("negative thickness", "负厚度"))
        for wire in wires:
            w.wire(wire["from_node"], wire["from_pin"], wire["to_node"], wire["to_pin"])

        def preview(thickness):
            reply = w.build(1, [])
            (mesh,) = meshes_for(reply, "plate")
            actual = bounds(mesh["positions"])
            expected = [[0.15, 0.23, 0.75 - max(thickness, 0)], [8.15, 6.23, 0.75 - min(thickness, 0)]]
            same_points(actual, expected, tol=2e-6)
            (out / f"receipt-{thickness}.json").write_text(json.dumps(reply))
            return reply

        preview(0)
        w.preview_only_save()
        field = w.node("thickness").locator(".bp-num-input--slider")
        for thickness in [-0.25, 0.25]:
            field.fill(str(thickness))
            field.press("Enter")
            preview(thickness)
        w.eye("plate", False)
        w.build(0, [])
        w.eye("plate", True)
        preview(0.25)
        w.bake_and_reopen(1, EXPECTED_AREA * 0.25, [("plate", -1)])
        archive = json.loads((out / "redo-native-before-cold.tomo3d.json").read_text())
        (raw,) = project_bodies(archive)
        body = json.loads(raw)
        assert body["shells"][0]["kind"] == "outer"
        assert sum(len(face["inner_loops"]) == 2 for face in body["faces"]) == 2
        (out / "all-native-receipts.json").write_text(json.dumps(w.page.evaluate("nativeCalls")))
        print(json.dumps(dict(locale="zh" if zh else "en", expectedAreaM2=EXPECTED_AREA,
                              measuredVolumeCheckedM3=EXPECTED_AREA * .25, signedThickness=[0, -.25, .25],
                              nativeBodyCount=1, nativeTwoInnerLoopCaps=2)), flush=True)
    except Exception:
        w.page.screenshot(path=str(out / "actual-failure.png"))
        (out / "actual-failure-native-receipts.json").write_text(json.dumps(w.page.evaluate("nativeCalls")))
        raise
    finally:
        w.page.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url")
    parser.add_argument("--evidence", required=True)
    parser.add_argument("--chromium", default=os.getenv("CHROMIUM_PATH", "/tmp/chromium"))
    parser.add_argument("--locale", choices=["zh", "en", "both"], default="both")
    args = parser.parse_args()
    assert urlsplit(args.url).hostname in {"127.0.0.1", "localhost", "::1"}
    expect.set_options(timeout=120000)
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=args.chromium, headless=True, args=[
            "--no-sandbox", "--disable-dev-shm-usage", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        try:
            for zh in [True, False]:
                if args.locale in ("both", "zh" if zh else "en"):
                    run(browser, args, zh)
        finally:
            browser.close()
