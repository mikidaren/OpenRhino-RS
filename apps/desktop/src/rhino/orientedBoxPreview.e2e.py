"""Real-browser Default-layer Box preview on World Front in Perspective.

From apps/desktop, after npm run build:
  python src/rhino/orientedBoxPreview.e2e.py --dist dist \
    --chromium /path/to/chromium --out /tmp/oriented-box-proof
"""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import runpy

from playwright.sync_api import expect, sync_playwright

DESKTOP = Path(__file__).resolve().parents[2]
PROOFS = DESKTOP / "proofs"
Live = runpy.run_path(str(PROOFS / "wave-m2-workbench.py"))["Live"]
server = runpy.run_path(str(PROOFS / "wave2-parity.py"))["server"]
FIRST, SECOND = (-2, 0, -1), (2, 0, 2)
FRAME = {"origin": {"x": -2, "y": 0, "z": -1},
         "x_axis": {"x": 1, "y": 0, "z": 0},
         "y_axis": {"x": 0, "y": 0, "z": 1},
         "normal": {"x": 0, "y": -1, "z": 0}}


def pixel(live, point):
    xy = live.xy(point)
    assert xy and live.p.evaluate(
        "xy=>!!document.elementFromPoint(...xy)?.closest('.viewport3d canvas')", xy
    ), (point, xy)
    return xy


def save(live, path, revision):
    with live.p.expect_download() as download:
        live.issue(f"Save File={path.name}")
    download.value.save_as(str(path))
    data = json.loads(path.read_text())
    assert data["schemaVersion"] == "tomo3d.project.kernel-session/2"
    assert data["kernelRevision"] == revision
    return data


def exact_body(project, entity):
    archive = json.loads(project["kernelCheckpoint"])
    bodies = [json.loads(archive["snapshots"][i]["archive"]) for i in archive["current"]
              if archive["snapshots"][i]["kind"] == "body"]
    body, = [body for body in bodies if body["id"] == entity]
    assert body["schema"] == "tomo.brep/2"
    assert tuple(len(body[field]) for field in ("vertices", "edges", "faces")) == (8, 12, 6)
    assert [shell["kind"] for shell in body["shells"]] == ["outer"]
    return body


def begin_box(live, height):
    mark = live.mark()
    live.issue("Box")
    expect(live.log).to_contain_text("First corner of base")
    live.p.mouse.click(*pixel(live, FIRST))
    expect(live.log).to_contain_text("Other corner of base")
    live.p.mouse.click(*pixel(live, SECOND))
    expect(live.log).to_contain_text("Height along construction plane normal")
    tip = pixel(live, (2, -height, 2))
    live.p.mouse.move(*tip)
    expect(live.p.get_by_text(f"H {height} m", exact=True).first).to_be_visible()
    # Compare the projected native entity, including matching Three position/index
    # buffers and placement, after its actual draw to the default viewport target.
    live.inspect_ghost(mark, 1, 1)
    row = live.wait("""m=>proof.calls.slice(m).find(c=>c.request.op==='read'
      &&c.request.previewLease&&c.reply.ok&&c.reply.revision===1
      &&proof.paintedRows(c.reply.result.views))""", mark)
    assert len(row["reply"]["result"]["views"]) == 1
    return mark, tip, row["reply"]["result"]["views"][0]


def author(live, method, output):
    live.issue("Perspective")
    camera = live.wait("""()=>{const f=[...proof.frames.values()]
      .find(x=>x.canvas.isConnected&&x.camera.isPerspectiveCamera);
      return f?.camera.getWorldDirection(f.camera.position.clone()).toArray()}""")
    assert abs(camera[1]) < .99, camera
    live.issue("Line From=-9m,-6m,0m To=-7m,-6m,0m")
    live.committed(0, "line")
    before = live.read(1)
    live.issue("CPlaneWorldFront")
    expect(live.log).to_contain_text("World Front")
    live.p.locator("[data-osnap-mode=disable]").check()
    live.issue("SnapSize Size=1")
    grid = live.p.locator(".rhino-aid-toggle").filter(has_text=re.compile(r"^Grid Snap(?:\s|$)")).first
    if grid.get_attribute("aria-pressed") != "true":
        grid.click()
    expect(grid).to_have_attribute("aria-pressed", "true")

    mark, _, _ = begin_box(live, 3)
    live.p.keyboard.press("Escape")
    live.wait("""()=>!document.querySelector('.command-bar__prompt-text')?.textContent.includes('Height along')
      &&[...proof.frames.keys()].every(scene=>!scene.getObjectByName('exact-native-batch-preview')?.children.length)""")
    assert not live.p.evaluate("m=>proof.calls.slice(m).some(c=>c.reply.ok&&c.reply.revision>1)", mark)
    assert live.read(1)["views"] == before["views"]

    height = 3 if method == "mouse" else 4
    mark, tip, ghost = begin_box(live, height)
    if method == "mouse":
        live.p.mouse.click(*tip)
    else:
        live.issue("4m")
    receipt = live.committed(mark, "box")
    command = receipt["request"]["command"]
    assert receipt["reply"]["revision"] == 2
    assert command["id"] == ghost["entityId"] and command["placement"] == FRAME
    assert (command["width"], command["depth"], command["height"]) == (4, 3, height)
    after = live.read(2)
    body, = [row for row in after["views"] if row["entityId"] == command["id"]]
    assert body["display"]["kind"] == "body" and body["display"]["status"] == "ready"
    for field in ("positions", "indices", "placement", "edgeSegmentIds"):
        assert body["display"][field] == ghost["display"][field], field
    assert live.p.evaluate("""m=>proof.calls.slice(m)
      .filter(c=>c.request.op==='execute'&&c.reply.ok&&c.reply.revision>1).length""", mark) == 1
    for key, action, revision, expected in (("z", "undo", 3, before), ("y", "redo", 4, after)):
        mark = live.mark()
        live.canvas.focus()
        live.p.keyboard.press(f"Control+{key}")
        assert live.committed(mark, action)["reply"]["revision"] == revision
        assert live.read(revision)["views"] == expected["views"]
    project = save(live, output / f"{method}.tomo3d.json", 4)
    assert not live.errors, live.errors
    return command, project


def run(pw, url, args, method):
    out = args.out / method
    out.mkdir(parents=True, exist_ok=True)

    def launch():
        return pw.chromium.launch(executable_path=str(args.chromium), headless=True, chromium_sandbox=True,
                                  args=["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])

    browser = launch()
    try:
        live = Live(browser, url)
        try:
            command, project = author(live, method, out)
        finally:
            (out / "worker.json").write_text(json.dumps(live.p.evaluate("()=>proof.calls")) + "\n")
    finally:
        browser.close()

    # Launch with one fresh page. Never rely on a shared document, display or
    # closure between the committing browser and the cold readback browser.
    browser = launch()
    try:
        live = Live(browser, url)
        try:
            live.open(project, {})
            opened = live.wait("()=>proof.calls.find(c=>c.request.op==='stage_open'&&c.reply.ok)")
            revision = opened["reply"]["revision"]
            view, = [row for row in live.read(revision)["views"] if row["entityId"] == command["id"]]
            assert view["display"]["kind"] == "body" and view["display"]["status"] == "ready"
            restored = save(live, out / "cold-readback.tomo3d.json", revision)
            assert exact_body(restored, command["id"]) == exact_body(project, command["id"])
            assert not live.errors, live.errors
            print(f"PASS {method}: perspective native preview, Esc, one write, Undo/Redo, exact cold reopen", flush=True)
        finally:
            (out / "cold-worker.json").write_text(json.dumps(live.p.evaluate("()=>proof.calls")) + "\n")
    finally:
        browser.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", required=True, type=Path)
    parser.add_argument("--chromium", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--methods", nargs="+", choices=["mouse", "typed"], default=["mouse", "typed"])
    args = parser.parse_args()
    args.dist, args.chromium = args.dist.resolve(strict=True), args.chromium.resolve(strict=True)
    args.out = args.out.resolve()
    if args.out == DESKTOP or DESKTOP in args.out.parents:
        parser.error("Use a scratch evidence directory outside the desktop checkout")
    args.out.mkdir(parents=True, exist_ok=True)
    os.environ.setdefault("TOMO_PROOF_TIMEOUT", "45000")
    wasm, = (args.dist / "assets").glob("prism_bg*.wasm")
    (args.out / "build-receipt.json").write_text(json.dumps(
        {"wasm": wasm.name, "bytes": wasm.stat().st_size, "sha256": hashlib.sha256(wasm.read_bytes()).hexdigest()},
        indent=2) + "\n")
    with server(args.dist) as url, sync_playwright() as pw:
        for method in args.methods:
            run(pw, url, args, method)


if __name__ == "__main__":
    main()
