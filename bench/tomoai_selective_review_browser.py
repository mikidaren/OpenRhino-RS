#!/usr/bin/env python3
"""Real Chromium React/Three smoke of isolated, synthetic P2 review receipts.

No Tauri process, TOMOAI provider, native command, source CAD file, or saved
project is used. The native kernel/desktop transaction tests are separate.
The fixture entries are copied temporarily into the desktop Vite workspace;
pre-existing files are never overwritten and all created entries are removed.
"""
import argparse
import json
import os
from pathlib import Path
import socket
import subprocess
import time
import urllib.request

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / "apps/desktop"


def selective(page, out):
    preview = page.get_by_role("button", name="Preview", exact=True)
    apply = page.get_by_role("button", name="Apply", exact=True)
    expect(preview).to_be_enabled(timeout=15000)
    expect(apply).to_be_disabled()
    preview.click()
    expect(page.get_by_text("Native viewport preview drawn")).to_be_visible(timeout=10000)
    expect(apply).to_be_enabled()

    column = page.get_by_role("checkbox", name="Column · Object")
    wall = page.get_by_role("checkbox", name="Wall · Object")
    column.uncheck()
    expect(column).not_to_be_checked()
    expect(apply).to_be_enabled(timeout=10000)
    page.get_by_role("button", name="Pick in preview").click()
    # Fixture orthographic pane x=-1..4 and y=-1..2; click actual wall triangle.
    canvas = page.locator("canvas").bounding_box()
    page.mouse.click(canvas["x"] + 120, canvas["y"] + 180)
    expect(wall).not_to_be_checked(timeout=10000)
    expect(apply).to_be_disabled()
    column.check()
    expect(apply).to_be_enabled(timeout=10000)
    apply.click()
    expect(page.get_by_role("status").filter(has_text="Fixture applied")).to_be_visible(timeout=10000)

    trace = page.evaluate("reviewLog")
    assert trace == [
        "stage:fixture-1:root-wall,root-column", "paint:fixture-1",
        "stage:fixture-2:root-wall", "paint:fixture-2",
        "stage:fixture-3:",
        "stage:fixture-4:root-column", "paint:fixture-4",
        "apply:root-column",
    ], trace
    page.screenshot(path=out / "selective-fixture.png")
    return {"trace": trace, "initialRoots": 2, "renderAckCount": 3,
            "emptySelectionDisabledApply": True, "appliedFixtureRootIds": ["root-column"]}


def evidence(page, out):
    page.wait_for_function("window.inspectFixture && inspectFixture().markers.length === 2", timeout=15000)
    initial = page.evaluate("inspectFixture()")
    assert initial["markers"] == ["0:0:current", "0:0:accepted"]
    page.get_by_text("Source evidence and conflict details", exact=True).click()
    page.get_by_role("button", name="Locate nominal evidence · current · L2").click()
    located = page.evaluate("inspectFixture()")
    assert all(abs(a-b) < 1e-9 for a,b in zip(located["target"], [2.5, 1.5, 3.5]))
    assert located["selected"] == ["existing-sentinel"]
    page.wait_for_function("inspectFixture().painted.length === 2", timeout=15000)
    painted = page.evaluate("inspectFixture().painted")
    assert set(painted) == {"0:0:current", "0:0:accepted"}
    page.screenshot(path=out / "conflict-evidence-fixture.png")

    page.get_by_role("button", name="Switch revision").click()
    page.wait_for_function("inspectFixture().markers.length===0")
    page.get_by_role("button", name="Locate nominal evidence · accepted · L2").click()
    assert page.evaluate("inspectFixture().target") == located["target"]

    for name in ["Architect layer", "Services layer"]:
        panel = page.get_by_role("region", name=name)
        panel.get_by_role("button", name="Prepare source linework underlay (not measured)").click()
        panel.get_by_text("Bind this plan to a floor", exact=True).click()
        panel.get_by_label("Floor label").fill("L2")
        panel.get_by_label("Floor elevation (m)").fill("3")
        values = [("Source A X", "0"), ("Source A Y", "0"), ("Source B X", "1"), ("Source B Y", "0"),
                  ("World A X", "10"), ("World A Y", "20"), ("World B X", "11"), ("World B Y", "20")]
        for field, value in values:
            panel.get_by_label(field, exact=True).fill(value)
        panel.get_by_role("button", name="Confirm floor underlay").click()
        expect(panel.get_by_text("Bound as a locked floor underlay. No model geometry changed.")).to_be_visible(timeout=15000)

    combined = page.evaluate("inspectFixture()")
    assert len(combined["rows"]) == 2
    assert all(r["visible"] and not r["verified"] and r["origin"] == {"x": 15, "y": 25, "z": 3}
               for r in combined["rows"])
    assert combined["target"] == located["target"]
    assert combined["rows"][0]["sheet"] != combined["rows"][1]["sheet"]
    page.get_by_role("checkbox").nth(0).uncheck()
    page.locator("input[type=range]").nth(1).fill("0.25")
    changed = page.evaluate("inspectFixture()")
    assert not changed["rows"][0]["visible"] and changed["rows"][1]["visible"]
    assert changed["rows"][1]["opacity"] == 0.25 and changed["target"] == located["target"]
    page.get_by_role("button", name="Focus floor underlay").nth(1).click()
    focused = page.evaluate("inspectFixture()")
    assert focused["target"] != located["target"]
    assert not focused["rows"][0]["visible"] and focused["rows"][1]["visible"]
    assert focused["selected"] == ["existing-sentinel"]
    page.screenshot(path=out / "underlay-fixture.png")
    return {"initial": initial, "located": located, "paintedMarkers": painted,
            "staleLocateRefused": True, "bound": combined, "changed": changed, "focused": focused}


def scope_stability(page, out):
    """Exercise the actual frontend host hook against a strict synthetic IPC pin."""
    page.wait_for_function("window.scopeQa?.ready", timeout=15000)
    def start(scope):
        run = page.evaluate("scope=>scopeQa.start(scope)", scope)
        page.wait_for_function("id=>scopeQa.current().run===id", arg=run)
        return run
    def preview(run, roots=None):
        token = page.evaluate("([id,roots])=>scopeQa.preview(id,roots??undefined)", [run,roots])
        page.wait_for_function("scopeQa.current().result?.applyAvailable===true", timeout=15000)
        return token
    def pick(x, expected):
        rect = page.locator("canvas").bounding_box()
        page.mouse.click(rect["x"]+x,rect["y"]+180)
        page.wait_for_function("body=>scopeQa.current().picks===body", arg=expected)
    subset={"rootObjectIds":["new-a"],"rootInstanceIds":[]}
    whole=start("project")
    preview(whole)
    token=preview(whole,subset)
    pinned=page.evaluate("scopeQa.current().messages.filter(r=>r.command==='tomoai_desktop_start').at(-1).args.request.source")
    assert pinned=={"documentId":"scope-doc","revision":4,"selectionIds":[]},pinned
    before=page.evaluate("scopeQa.current()")
    pick(120,"existing-a")
    page.get_by_role("button",name="Change workplane").click()
    page.get_by_role("button",name="Inspect camera").click()
    pick(320,"existing-b")
    after=page.evaluate("scopeQa.current()")
    assert after["pickVersion"]>before["pickVersion"] and after["planeVersion"]>before["planeVersion"]
    assert after["camera"]!=before["camera"] and after["revision"]==before["revision"]
    assert page.evaluate("scopeQa.scope()") is True
    assert page.evaluate("id=>scopeQa.poll(id)",whole)["applyAvailable"] is True
    assert page.evaluate("id=>scopeQa.apply(id)",whole)["ok"] is True
    assert page.evaluate("scopeQa.current().applied")[0]=={"id":token,"source":pinned}
    # A real revision change invalidates the scope and attempts to retire the old
    # subset lease even when native's revision check already makes it unusable.
    stale=start("project");preview(stale);expired=preview(stale,subset)
    page.get_by_role("button",name="Advance native revision").click()
    page.wait_for_function("scopeQa.scope()===false")
    page.wait_for_function("token=>scopeQa.current().messages.some(row=>row.command==='tomoai_desktop_preview' && row.args.review?.reviewId===token && row.args.review.roots?.rootObjectIds.length===0 && row.args.review.roots?.rootInstanceIds.length===0)",arg=expired)
    assert page.evaluate("id=>scopeQa.apply(id)",stale)["ok"] is False
    assert len(page.evaluate("scopeQa.current().applied"))==1

    # Selection edits are tied to the target ID set. Same-target re-picks and
    # plane/camera navigation stay valid; clicking another body refuses Apply.
    pick(120,"existing-a");selected=start("selection");preview(selected)
    pick(120,"existing-a")
    page.get_by_role("button",name="Change workplane").click()
    page.get_by_role("button",name="Inspect camera").click()
    assert page.evaluate("scopeQa.scope()") is True
    pick(320,"existing-b")
    assert page.evaluate("scopeQa.scope()") is False
    assert page.evaluate("id=>scopeQa.apply(id)",selected)["ok"] is False
    assert len(page.evaluate("scopeQa.current().applied"))==1
    pick(120,"existing-a");retained=start("selection");preview(retained)
    selected_pin=page.evaluate("scopeQa.current().messages.filter(r=>r.command==='tomoai_desktop_start').at(-1).args.request.source")
    pick(120,"existing-a")
    page.get_by_role("button",name="Change workplane").click()
    assert page.evaluate("scopeQa.scope()") is True
    assert page.evaluate("id=>scopeQa.apply(id)",retained)["ok"] is True
    assert page.evaluate("scopeQa.current().applied")[1]=={"id":retained,"source":selected_pin}
    return {"projectReviewPin":pinned,"projectToken":token,"revisionRetiredToken":expired,
            "sameTargetSelectionPin":selected_pin,"readOnlyPickPlaneCameraPreserved":True,
            "revisionAndDifferentTargetRefused":True,"actualHookObservation":page.evaluate("scopeQa.current()")}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path, help="write observations/screenshots outside source tree")
    parser.add_argument("--no-sandbox", action="store_true", help="only for a sandboxed Chromium environment requiring this flag")
    parser.add_argument("--case", choices=["all","selective","evidence","scope"], default="all")
    options = parser.parse_args()
    out = options.out.resolve()
    if out == ROOT or ROOT in out.parents:
        raise SystemExit("Use an output directory outside the repository")
    out.mkdir(parents=True, exist_ok=True)
    if not (APP / "node_modules/vite/bin/vite.js").is_file():
        raise SystemExit("First install the frontend dependencies from apps/desktop/package-lock.json")
    cases = [
        ("selective", "tomoai_selective_review_fixture.tsx", selective, (1280, 900)),
        ("evidence", "tomoai_review_evidence_fixture.tsx", evidence, (1250, 1000)),
        ("scope", "tomoai_review_scope_fixture.tsx", scope_stability, (1280, 900)),
    ]
    if options.case!="all":
        cases=[case for case in cases if case[0]==options.case]
    paths = [(APP / f".p2-{name}-review.html", APP / f".p2-{name}-review.tsx") for name, *_ in cases]
    if any(path.exists() for pair in paths for path in pair):
        raise SystemExit("Fixture entry already exists; use an independent clean worktree")
    created = []
    server = None
    try:
        for (name, source, _, _), (html, entry) in zip(cases, paths):
            html.write_text(f'<!doctype html><meta charset="UTF-8"><title>P2 fixture {name}</title>'
                            f'<div id="root"></div><script type="module" src="/{entry.name}"></script>', encoding="utf-8")
            created.append(html)
            entry.write_bytes((ROOT / "bench" / source).read_bytes())
            created.append(entry)
        with socket.socket() as sock:
            sock.bind(("127.0.0.1", 0))
            port = sock.getsockname()[1]
        base = f"http://127.0.0.1:{port}"
        result = {"schema": "tomo.qa.selective-review-browser-fixture/1",
                  "scope": "synthetic host and CAD/evidence receipts, real React/Three Chromium UI; not Tauri/native validation",
                  "cases": {}}
        with (out / "vite.log").open("w", encoding="utf-8") as log:
            server = subprocess.Popen(["node", str(APP / "node_modules/vite/bin/vite.js"),
                                       "--host", "127.0.0.1", "--port", str(port), "--strictPort"],
                                      cwd=APP, stdout=log, stderr=subprocess.STDOUT)
            for _ in range(100):
                try:
                    with urllib.request.urlopen(base + "/" + paths[0][0].name, timeout=1):
                        break
                except OSError:
                    if server.poll() is not None:
                        raise RuntimeError("Vite exited; inspect output vite.log")
                    time.sleep(0.1)
            else:
                raise RuntimeError("Vite did not become ready")
            args = ["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"]
            if options.no_sandbox:
                args.append("--no-sandbox")
            with sync_playwright() as playwright:
                for (name, _, check, (width, height)), (html, _) in zip(cases, paths):
                    # One process per fixture is also compatible with a
                    # single-process headless shell in a constrained sandbox.
                    browser=playwright.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),headless=True,args=args)
                    result["browser"]=browser.version
                    try:
                        page = browser.new_page(viewport={"width": width, "height": height})
                        errors = []
                        page.on("pageerror", lambda error: errors.append(str(error)))
                        page.goto(base + "/" + html.name, wait_until="networkidle")
                        result["cases"][name] = check(page, out)
                        assert not errors, (name, errors)
                        result["cases"][name]["pageErrors"] = errors
                    finally:
                        browser.close()
        (out / "result.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(json.dumps({"browser": result["browser"], "cases": list(result["cases"]), "status": "pass"}))
    finally:
        try:
            if server is not None:
                server.terminate()
                try:
                    server.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    server.kill()
                    server.wait(timeout=10)
        finally:
            for path in created:
                path.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
