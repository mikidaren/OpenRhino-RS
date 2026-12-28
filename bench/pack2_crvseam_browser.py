#!/usr/bin/env python3
"""Replay CrvSeam through the default production viewport and native Worker.

  CHROMIUM_PATH=/path/to/chromium python bench/pack2_crvseam_browser.py       http://127.0.0.1:4173 --out /tmp/crvseam-proof

Use npm run build, then npm exec vite preview from apps/desktop. The
observer cannot supply or alter native replies, picks, or command input.
"""
from __future__ import annotations

import argparse
import json
import math
import os
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

from pack1_cad_browser import OBSERVE, VIEWPORT, issue
from pack1_native_cad_browser import OBSERVE_NATIVE

SEAM = r"""
window.seamRow=()=>cadNative.reads.findLast(r=>r.rows.some(row=>row.display?.representation==="conic_polyline"));
window.cadBench.seam=()=>{
  const {scene, camera}=cadBench.frame;
  const root=scene.getObjectByName("exact-native-batch-preview");
  const marker=root?.children.find(o=>o.name.startsWith("preview-seam:"));
  if(!marker)return null;
  const p=camera.position.clone().fromBufferAttribute(marker.geometry.attributes.position,0);
  return marker.localToWorld(p).toArray();
};
"""


def run(url: str, out: Path | None) -> dict:
    if out:
        out.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as pw:
        browser = pw.chromium.launch(
            executable_path=os.getenv("CHROMIUM_PATH"),
            args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
        )
        page = browser.new_page(viewport=VIEWPORT, locale="en-US")
        page.add_init_script(OBSERVE + OBSERVE_NATIVE + SEAM)
        errors = []
        page.on("pageerror", lambda error: errors.append(str(error)))
        try:
            page.goto(url, wait_until="domcontentloaded")
            expect(page.locator(".viewport3d canvas").first).to_be_visible(timeout=50_000)
            issue(page, "Circle Center=0m,0m,3m Radius=2m")
            page.wait_for_function("!!seamRow()", timeout=20_000)
            initial = page.evaluate("seamRow()")
            before = next(row for row in initial["rows"] if row["display"]["representation"] == "conic_polyline")
            identity = before["entityId"]
            origin = before["display"]["placement"]["origin"]
            start = [origin["x"], origin["y"], origin["z"]]
            radius = math.dist(start, [0, 0, 3])
            assert abs(radius - 2) < 0.001, (start, radius)
            assert page.evaluate("cadBench.seam()") is None

            # Verb/noun: select the visible elevated curve, then hover and pick
            # the 90-degree station in the real viewport.
            station = [0, radius, 3]
            p0 = page.evaluate("(p)=>cadBench.project(p)", start)
            p1 = page.evaluate("(p)=>cadBench.project(p)", station)
            issue(page, "CrvSeam")
            page.get_by_text("CrvSeam: select a closed curve", exact=False).first.wait_for(timeout=10_000)
            page.mouse.click(*p0)
            page.get_by_text("pick a new seam on the curve", exact=False).first.wait_for(timeout=10_000)
            page.mouse.move(*p1)
            witness = "([x,y,z,tol])=>{const p=cadBench.seam();return p&&Math.hypot(p[0]-x,p[1]-y,p[2]-z)<tol}"
            page.wait_for_function(witness, arg=[*station, 0.04], timeout=15_000)
            preview = page.evaluate("cadBench.seam()")
            assert page.evaluate("seamRow().revision") == initial["revision"]
            if out:
                page.screenshot(path=str(out / "crvseam-preview.png"))
            page.mouse.click(*p1)
            page.mouse.move(p1[0] + 55, p1[1] + 40)
            page.keyboard.press("Enter")
            page.wait_for_function("r=>seamRow().revision>r", arg=initial["revision"], timeout=15_000)
            committed = page.evaluate("seamRow()")
            assert committed["revision"] == initial["revision"] + 1
            after = next(row for row in committed["rows"] if row["entityId"] == identity)
            assert after["display"]["representation"] == "conic_polyline", after
            assert after["display"]["positions"][0] == [0, 0, 0], after
            new_origin = after["display"]["placement"]["origin"]
            assert math.dist((new_origin["x"], new_origin["y"], new_origin["z"]), station) < 0.04, new_origin

            page.keyboard.press("Control+z")
            page.wait_for_function("r=>seamRow().revision>r", arg=committed["revision"], timeout=15_000)
            undo = page.evaluate("seamRow()")
            undone = next(row for row in undo["rows"] if row["entityId"] == identity)
            assert undone["display"] == before["display"], undo

            # Noun/verb: start preselected, type a normalized fraction, and
            # escape. The actual sample must move, but history must not.
            page.mouse.click(*p0)
            issue(page, "CrvSeam")
            page.get_by_text("pick a new seam on the curve", exact=False).first.wait_for(timeout=10_000)
            issue(page, "0.5")
            page.wait_for_function(witness, arg=[-radius, 0, 3, 0.01], timeout=15_000)
            numeric = page.evaluate("cadBench.seam()")
            page.keyboard.press("Escape")
            page.wait_for_function("!cadBench.seam()", timeout=10_000)
            escape_revision = page.evaluate("seamRow().revision")
            assert escape_revision == undo["revision"]
            assert not errors, errors
            return {
                "chromium": browser.version, "entityId": identity,
                "initialWorldSeam": start, "viewportPreviewWorldSeam": preview,
                "committedWorldSeam": new_origin, "numericPreviewWorldSeam": numeric,
                "initialRevision": initial["revision"], "committedRevision": committed["revision"],
                "undoRevision": undo["revision"], "escapeRevision": escape_revision,
            }
        except Exception:
            print(page.locator(".command-bar").all_text_contents())
            print(page.evaluate("cadNative.errors"), errors)
            if out:
                page.screenshot(path=str(out / "crvseam-failure.png"))
            raise
        finally:
            browser.close()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("url", help="URL of the default production Vite preview")
    parser.add_argument("--out", type=Path, help="Save the rendered seam and JSON evidence")
    args = parser.parse_args()
    evidence = json.dumps(run(args.url, args.out), ensure_ascii=False, indent=2) + "\n"
    print(evidence, end="")
    if args.out:
        (args.out / "crvseam-proof.json").write_text(evidence)


if __name__ == "__main__":
    main()
