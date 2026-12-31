#!/usr/bin/env python3
"""Open, tune, preview, and cold-reopen the Nest .orbp through the real Web workbench."""
import argparse
import hashlib
import io
import json
import time
from pathlib import Path
from urllib.parse import urlsplit

from PIL import Image
from playwright.sync_api import sync_playwright

FIXTURE = Path(__file__).with_name("fixtures") / "parametric-nest.orbp"
RELAXED_FIXTURE = FIXTURE.with_name("parametric-nest-relaxed.orbp")
# Read-only observation. No bridge results, geometries or commands are replaced.
OBSERVE = """
window.nestBuilds=[];
const RuntimeWorker=window.Worker;
window.Worker=class extends RuntimeWorker {
  constructor(url,options) {
    super(url,options);
    if (String(url).includes("evaluation.worker")) {
      this.addEventListener("message",({data})=>{
        if (data.result) window.nestBuilds.push(data.result);
      });
    }
  }
};
"""
CHROMIUM_FLAGS = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"]


def setup(browser, url):
    page = browser.new_page(viewport={"width": 1600, "height": 960}, locale="en-US")
    page.set_default_timeout(120_000)
    page.add_init_script(OBSERVE)
    page_errors = []
    page.on("pageerror", lambda error: page_errors.append(str(error)))
    page.goto(url, wait_until="commit")
    view = page.locator(".pane--viewport .viewport3d canvas").first
    view.wait_for(state="visible")
    page.get_by_role("group", name="Layout mode").get_by_role("button", name="Split", exact=True).click()
    page.locator(".bp-canvas").wait_for(state="visible")
    return page, view, page_errors


def open_graph(page, filename, data):
    page.get_by_label("Open TOMO3D project").set_input_files({
        "name": filename, "mimeType": "application/json", "buffer": data,
    })
    page.locator('[data-bp-id="semi-major"]').wait_for(state="visible")


def receipt(page, sectors, long_axis, after=0, loaded=False):
    expected_count = sectors * 13  # Four levels, six visible groups.
    counts = [sectors * 4, sectors * 3, sectors * 3, sectors, sectors, sectors]
    data = page.wait_for_function("""
      ({after, expectedCount, longAxis, counts, loaded}) => window.nestBuilds.slice(after).map(r=>{
        const ready=r.exactBlueprint?.pins??[];
        if (!r.exactBlueprint?.complete || ready.length !== 6 || r.diagnostics.length ||
            r.meshes.length !== expectedCount ||
            ready.map(p=>p.memberCount).sort((a,b)=>a-b).join()!==counts.join()) return null;
        const bounds=[Infinity,Infinity,Infinity,-Infinity,-Infinity,-Infinity];
        const rim = new Set(r.exactBlueprint.visuals.filter(v=>v.node==="inner-rim").map(v=>v.entityId));
        let rimLowest=Infinity;
        for (const mesh of r.meshes) {
          if(mesh.indices.length!==36 || mesh.positions.length===0) return null;
          for (const p of mesh.positions) {
            if (rim.has(mesh.id)) rimLowest=Math.min(rimLowest,p[2]);
            for (let i=0;i<3;i++) {
              if(!Number.isFinite(p[i])) return null;
              bounds[i]=Math.min(bounds[i],p[i]);
              bounds[i+3]=Math.max(bounds[i+3],p[i]);
            }
          }
        }
        if (Math.abs(bounds[3]-bounds[0]-2*longAxis)>2) return null;
        if (!Number.isFinite(rimLowest) || (loaded ? rimLowest>28 : rimLowest<30)) return null;
        return {bounds,rimLowest,count:r.meshes.length,groups:ready.length,
          visuals:r.exactBlueprint.visuals.length,workerElapsedMs:r.total_duration_ms,
          serializedGeometry:JSON.stringify(r.meshes.map(m=>[m.id,m.positions,m.indices,m.edges]))};
      }).find(Boolean)
    """, arg={"after": after, "expectedCount": expected_count, "longAxis": long_axis,
              "counts": sorted(counts), "loaded": loaded}, timeout=120_000).json_value()
    data["geometrySha256"] = hashlib.sha256(data.pop("serializedGeometry").encode()).hexdigest()
    assert data["visuals"] == expected_count, data
    assert abs(data["bounds"][5] - 31.0) < 1.0, data
    return data


def edit_slider(page, label, value):
    slider = page.get_by_role("textbox", name=label + " value", exact=True)
    slider.fill(str(value))
    slider.press("Enter")


def screenshot_scene(page, canvas, path):
    # Fit the actual viewport, then look for the visible coloured B-Rep preview.
    command = page.locator(".command-bar__input")
    command.fill("ZoomExtents")
    command.press("Enter")
    for _ in range(15):
        frame = canvas.screenshot()
        image = Image.open(io.BytesIO(frame)).convert("RGB")
        # Exact Blueprint preview uses the viewport's red presentation tint.
        # Neutral background/grid pixels do not count as rendered rods.
        visible = sum(r > 90 and r - max(g, b) >= 23 for r, g, b in image.getdata())
        if visible > 1_200:
            path.write_bytes(frame)
            return visible
        time.sleep(0.2)
    raise AssertionError(f"No substantially rendered Nest preview: {visible} colored pixels")


def export_graph(page):
    page.get_by_title("Arrange actions", exact=True).click()
    with page.expect_download() as result:
        page.get_by_role("menu").get_by_title("Download graph as .orbp JSON", exact=True).click()
    return Path(result.value.path()).read_bytes()


def verify_no_scene_write(page):
    command = page.locator(".command-bar__input")
    with page.expect_download() as result:
        command.fill("Save")
        command.press("Enter")
    scene = json.loads(Path(result.value.path()).read_bytes())
    assert scene["meshes"] == [] and scene["curves"] == [], "the preview wrote to model geometry"
    assert not scene.get("canonicalBodies"), "the preview authored bodies without Bake"


def slider_value(saved, node):
    return next(row for row in saved["nodes"] if row["id"] == node)["params"]["value"]["value"]


def run(args):
    fixture = RELAXED_FIXTURE if args.physics else FIXTURE
    original = fixture.read_bytes()
    out = args.evidence
    out.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=args.chromium, args=CHROMIUM_FLAGS)
        try:
            page, canvas, errors = setup(browser, args.url)
            open_graph(page, fixture.name, original)
            baseline = receipt(page, sectors=16, long_axis=76)
            count = page.evaluate("window.nestBuilds.length")
            page.get_by_role("button", name="Fit View", exact=True).click()
            if args.physics:
                edit_slider(page, "内环向下荷载（形找）", -0.25)
                sectors, axis = 16, 76
            else:
                edit_slider(page, "长半轴 (m)", 88)
                edit_slider(page, "周向分格数", 18)
                sectors, axis = 18, 88
            tuned = receipt(page, sectors=sectors, long_axis=axis, after=count, loaded=args.physics)
            assert tuned["geometrySha256"] != baseline["geometrySha256"]

            count = page.evaluate("window.nestBuilds.length")
            tuned_pixels = screenshot_scene(page, canvas, out / "nest-tuned.png")
            page.screenshot(path=str(out / "nest-workbench.png"))
            verify_no_scene_write(page)
            saved_bytes = export_graph(page)
            saved = json.loads(saved_bytes)
            original_graph = json.loads(original)
            assert slider_value(saved, "semi-major") == axis
            assert slider_value(saved, "sector-count") == sectors
            if args.physics:
                assert slider_value(saved, "inner-ring-load") == -0.25
            assert len(saved["nodes"]) == len(original_graph["nodes"])
            assert saved["wires"] == original_graph["wires"]
            assert saved["commentGroups"] == original_graph["commentGroups"]
            assert page.evaluate("window.nestBuilds.length") >= count
            assert not errors, errors
            (out / "nest-tuned.orbp").write_bytes(saved_bytes)
        finally:
            browser.close()

        # A fresh Chromium process, workbench and Rust Worker, not a reload
        # that can accidentally reuse the previous in-memory Blueprint.
        fresh = pw.chromium.launch(executable_path=args.chromium, args=CHROMIUM_FLAGS)
        try:
            page, canvas, errors = setup(fresh, args.url)
            open_graph(page, "nest-tuned.orbp", saved_bytes)
            cold = receipt(page, sectors=sectors, long_axis=axis, loaded=args.physics)
            assert cold["count"] == tuned["count"]
            assert cold["bounds"] == tuned["bounds"], (cold, tuned)
            assert cold["rimLowest"] == tuned["rimLowest"], (cold, tuned)
            assert cold["geometrySha256"] == tuned["geometrySha256"], (cold, tuned)
            cold_pixels = screenshot_scene(page, canvas, out / "nest-cold.png")
            assert not errors, errors
        finally:
            fresh.close()

    report = {"baseline": baseline, "tuned": tuned, "cold": cold,
              "coloredPixels": [tuned_pixels, cold_pixels]}
    (out / "nest-witness.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(report, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url", help="Local TOMO3D HTTP workbench URL")
    parser.add_argument("--chromium", required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    parser.add_argument("--physics", action="store_true", help="Preview and tune the solver-driven inner-ring variant")
    args = parser.parse_args()
    if urlsplit(args.url).hostname not in {"localhost", "127.0.0.1", "::1"}:
        parser.error("Supply a loopback workbench URL.")
    run(args)


if __name__ == "__main__":
    main()
