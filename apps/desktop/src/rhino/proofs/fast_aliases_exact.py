#!/usr/bin/env python3
"""Physical EX/F/O regression on a production desktop Web build; run with Playwright."""
import argparse
import hashlib
import json
import re
import runpy
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

PROOFS = Path(__file__).resolve().parents[3] / "proofs"
INPUT = r"""
proof.fastAliasInputs=[];
for(const type of ['keydown','pointerdown'])addEventListener(type,e=>{
  const t=e.target;
  if(t instanceof Element&&(t.closest('.command-bar__input')||t.closest('.viewport3d canvas')))
    proof.fastAliasInputs.push({type,code:e.code??null,trusted:e.isTrusted,
      canvas:!!t.closest('.viewport3d canvas'),at:performance.now()});
},{capture:true,passive:true});
"""


def run_case(t, alias):
    t.p.evaluate(INPUT)
    t.issue("Top")
    t.wait("""()=>[...proof.frames.values()].some(v=>v.canvas.isConnected&&
        v.camera.isOrthographicCamera&&v.camera.getWorldDirection(v.camera.position.clone()).z<-.99)""")
    off = t.p.locator("[data-osnap-dock]").get_by_role("checkbox", name="Disable", exact=True)
    if off.is_visible():
        off.check()
    t.issue("SnapSize Size=1")
    grid = t.p.locator(".rhino-aid-toggle").filter(has_text=re.compile(r"^Grid Snap(?:\s|$)")).first
    if grid.get_attribute("aria-pressed") != "true":
        grid.click()
    expect(grid).to_have_attribute("aria-pressed", "true")

    def line(a, b):
        fmt = lambda p: ",".join(f"{x}m" for x in p)
        mark = t.mark()
        t.issue(f"Line From={fmt(a)} To={fmt(b)}")
        row = t.committed(mark, "line")
        return row["request"]["command"]["id"], row["reply"]["revision"]

    def xy(p):
        pos = t.xy(p)
        assert pos and t.p.evaluate("p=>!!document.elementFromPoint(...p)?.closest('.viewport3d canvas')", pos), (p, pos)
        return pos

    if alias == "EX":
        a, _ = line((0, -5, 0), (0, 5, 0))
        b, rev = line((-6, 0, 0), (-2, 0, 0))
        first, second = (0, 0, 0), (-3, 0, 0)
    elif alias == "F":
        a, _ = line((-5, 0, 0), (0, 0, 0))
        b, rev = line((0, 0, 0), (0, 5, 0))
        first, second = (-2.5, 0, 0), (0, 2.5, 0)
    else:
        a, rev = line((-6, 0, 0), (2, 0, 0))
        first, second = (-2, 0, 0), (-3, -2, 0)

    def model(r):
        read = t.read(r)
        return read["views"], read.get("documentGraph")

    def painted(mark):
        # Require Float32-identical positions/transforms on actual default-frame submissions,
        # not just a worker preview response, an overlay label, or approximate guides.
        result = t.wait("""([m,r])=>proof.calls.slice(m).find(c=>c.request.op==='read'
          &&c.request.previewLease&&c.reply.ok&&c.reply.revision===r
          &&c.reply.result?.views?.length&&proof.paintedRows(c.reply.result.views))""", [mark, rev])
        assert not any(c["request"]["op"] == "execute" and c["reply"]["ok"]
                       and c["reply"]["revision"] > rev
                       for c in t.p.evaluate("m=>proof.calls.slice(m)", start))
        return result

    before = model(rev)
    start = t.mark()
    pos = xy(first)  # Preproject: no application/DOM wait between Space and first click.
    t.cmd.click()
    expect(t.cmd).to_have_value("")
    t.p.keyboard.type(alias, delay=0)
    t.p.keyboard.press("Space")
    t.p.mouse.click(*pos)

    if alias == "O":
        # This enters the standard Distance option, not a geometry injection.
        t.issue("Distance=1m")
        t.p.mouse.move(*xy((-3, 2, 0)))
        opposite = painted(start)
        mark = t.mark()
    else:
        mark = start
    t.p.mouse.move(*xy(second))
    preview = painted(mark)
    if alias == "O":
        old, new = (item["reply"]["result"]["views"][0]["display"] for item in (opposite, preview))
        assert old != new and old["placement"]["origin"]["y"] > 0 > new["placement"]["origin"]["y"]
    t.p.mouse.click(*xy(second))

    if alias == "F":
        # Bare Fillet of two lines enters the existing dynamic radius phase.
        expect(t.log).to_contain_text("drag mouse to adjust radius")
        mark = t.mark()
        radius_point = (-1, 1, 0)
        t.p.mouse.move(*xy(radius_point))
        adjusted = painted(mark)
        assert adjusted["request"]["previewLease"] != preview["request"]["previewLease"]
        t.p.mouse.click(*xy(radius_point))

    row = t.committed(start, "curve_edit")
    assert row["reply"]["revision"] == rev + 1
    [edit] = row["request"]["command"]["edits"]
    if alias == "EX":
        assert edit["operation"] == "extend_picked" and edit["cutters"] == [a] and edit["curve"] == b
    elif alias == "F":
        assert edit["operation"] == "fillet_2d_directed" and edit["incoming"] == a and edit["outgoing"] == b
        assert abs(edit["radius"] - 1) < 1e-8
    else:
        assert edit["operation"] == "offset_picked" and edit["curve"] == a
    assert len([c for c in t.p.evaluate("m=>proof.calls.slice(m)", start)
                if c["request"]["op"] == "execute" and c["reply"]["ok"] and c["reply"]["revision"] > rev]) == 1
    after = model(rev + 1)
    assert after != before
    for step, (key, op, expected) in enumerate(
        [("Control+z", "undo", before), ("Control+y", "redo", after)], start=2
    ):
        mark = t.mark()
        t.canvas.focus()
        t.p.keyboard.press(key)
        assert t.committed(mark, op)["reply"]["revision"] == rev + step
        assert model(rev + step) == expected

    inputs = t.p.evaluate("()=>proof.fastAliasInputs")
    space = next(i for i, event in enumerate(inputs) if event["code"] == "Space")
    first_pick = next(e for e in inputs[space + 1 :] if e["canvas"] and e["type"] == "pointerdown")
    assert inputs[space]["trusted"] and first_pick["trusted"] and not t.errors, (inputs, t.errors)
    return {"edit": edit, "firstTrustedPickMs": first_pick["at"] - inputs[space]["at"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("dist", "chromium", "out"):
        parser.add_argument("--" + arg, required=True, type=Path)
    args = parser.parse_args()
    dist, chromium, out = args.dist.resolve(strict=True), args.chromium.resolve(strict=True), args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    wasm, = (dist / "assets").glob("prism_bg*.wasm")
    assert (dist / "index.html").is_file() and wasm.stat().st_size <= 25 * 1024 * 1024
    live = runpy.run_path(str(PROOFS / "wave-m2-workbench.py"))["Live"]
    state = live.__init__.__globals__
    old = "if (scene.isScene && camera.isPerspectiveCamera &&"
    assert old in state["observer"]
    state["observer"] = state["observer"].replace(
        old, "if (scene.isScene && (camera.isPerspectiveCamera || camera.isOrthographicCamera) &&", 1
    )
    server = runpy.run_path(str(PROOFS / "wave2-parity.py"))["server"]
    with server(dist) as url, sync_playwright() as pw:
        browser = pw.chromium.launch(executable_path=str(chromium), headless=True, chromium_sandbox=True,
                                     args=["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
        report = {"browser": browser.version, "sandbox": True,
                  "wasmSha256": hashlib.sha256(wasm.read_bytes()).hexdigest(), "cases": {}}
        for alias in ("EX", "F", "O"):
            t = live(browser, url)
            try:
                report["cases"][alias] = {"status": "passed", **run_case(t, alias)}
            except Exception as e:
                report["cases"][alias] = {"status": "failed", "error": str(e)}
                t.dump()
            finally:
                evidence = t.p.evaluate("()=>({inputs:proof.fastAliasInputs, worker:proof.calls})")
                (out / f"{alias}.json").write_text(json.dumps(evidence, indent=2) + "\n")
                t.p.close()
                (out / "report.json").write_text(json.dumps(report, indent=2) + "\n")
            print(alias, report["cases"][alias]["status"], flush=True)
        browser.close()
    return int(any(case["status"] != "passed" for case in report["cases"].values()))


if __name__ == "__main__":
    raise SystemExit(main())
