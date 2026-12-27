"""Pack B1 physical Web acceptance: generate the native building, replay it against
the production Chromium worker, open its public checkpoint in the actual workbench,
draw via commands, export via buttons, and independently parse the downloaded files.

Requires Python Playwright + ezdxf, a same-checkout production dist, and the Rust
toolchain. No network, application test hooks or customer project files required.
Run: CHROMIUM_PATH=/usr/bin/chromium python apps/desktop/proofs/pack-b1-drafting.py --out /tmp/b1
"""
import argparse
import collections
import hashlib
import json
import math
import os
import platform
from pathlib import Path
import runpy
import shutil
import subprocess
import time
from xml.etree import ElementTree as ET

import ezdxf
from playwright.sync_api import expect, sync_playwright

HERE = Path(__file__).resolve().parent
DESKTOP = HERE.parent
ROOT = DESKTOP.parents[1]
BRIDGE = runpy.run_path(str(HERE / "wave2-parity.py"))
LIVE = runpy.run_path(str(HERE / "wave-m2-workbench.py"))["Live"]
LAYERS = ["Make2D_Visible", "Make2D_Hidden", "Make2D_Section"]
UNITS = {"mm": (4, .001), "cm": (5, .01), "m": (6, 1.), "ft": (2, .3048), "in": (1, .0254)}
XML = "{http://www.w3.org/2000/svg}"


def vector_info(path, unit, datum=False):
    """Parse physical dimensions independently of the production writers."""
    if path.suffix == ".svg":
        root = ET.parse(path).getroot()
        assert root.tag == XML + "svg"
        groups = {g.get("id"): g for g in root.findall(XML + "g")}
        assert set(groups) == set(LAYERS), list(groups)
        assert all(g.get("{http://www.inkscape.org/namespaces/inkscape}groupmode") == "layer"
                   for g in groups.values())
        _, _, width, height = map(float, root.attrib["viewBox"].split())
        mm = []
        for key, extent in [("width", width), ("height", height)]:
            dim = root.attrib[key]
            assert dim.endswith("mm") and extent > 0, (key, dim, extent)
            mm.append(float(dim[:-2]) / extent)
        counts = {key: sum(node.tag in [XML+"line", XML+"polyline", XML+"path", XML+"polygon"]
                           for node in group.iter()) for key, group in groups.items()}
        if datum:
            [line] = groups[LAYERS[0]].iter(XML + "line")
            delta = [(float(line.attrib[k+"2"]) - float(line.attrib[k+"1"]))*scale
                     for k, scale in zip("xy", mm)]
            assert math.isclose(math.hypot(*delta), 50.0, abs_tol=1e-8), delta
        return counts
    doc = ezdxf.readfile(path)
    audit = doc.audit()
    assert not audit.errors and not audit.fixes, (audit.errors, audit.fixes)
    code, factor = UNITS[unit]
    assert doc.units == code and all(key in doc.layers for key in LAYERS)
    rows = list(doc.modelspace())
    counts = collections.Counter(e.dxf.layer for e in rows)
    assert not (counts.keys() - set(LAYERS)), counts
    if datum:
        [line] = rows
        assert line.dxftype() == "LINE"
        assert math.isclose((line.dxf.end-line.dxf.start).magnitude*factor,
                            5.0, abs_tol=1e-9), line
    return {key: counts[key] for key in LAYERS}


def decode_result(reply):
    return BRIDGE["exported"](reply, reply["result"]["format"])


def compare_native(url, worker, browser, trace, out):
    page = browser.new_page()
    send = BRIDGE["worker_rpc"](page, url, worker)
    report = {"chromium": browser.version, "cases": {}, "units": {}, "rows": 0,
              "environment": {"system":platform.system(),"machine":platform.machine(),
                              "ezdxf":ezdxf.__version__,"python":platform.python_version(),
                              "native":"cargo test profile, in-process Tauri JSON dispatch",
                              "web":"production release WASM, worker round-trip in real Chromium",
                              "fixture":"generated non-project architecture; no customer files"}}
    fixtures = {}
    try:
        for line in trace.open(encoding="utf-8"):
            item = json.loads(line)
            label, raw = item["label"], item["request"]
            start = time.perf_counter()
            actual = send(raw)
            elapsed = (time.perf_counter() - start) * 1000
            try:
                BRIDGE["strict_bytes"](item["reply"], actual, label)
            except AssertionError:
                # Only self-generated public fixtures occur in this harness.
                (out / "parity-failure.json").write_text(json.dumps({
                    "index":report["rows"], "label":label, "request":json.loads(raw),
                    "native":json.loads(item["reply"]), "wasm":json.loads(actual),
                },indent=2),encoding="utf-8")
                raise
            report["rows"] += 1
            r = json.loads(actual)
            if label in {"UI checkpoint","UI medium checkpoint","UI linked checkpoint"}:
                fixtures[label] = {"kernelRevision": r["revision"], "kernelCheckpoint": r["result"]["archive"]}
            if label.endswith((".svg", ".dxf")):
                path = out / label
                path.write_bytes(decode_result(r))
                unit = label.split("-")[1].split(".")[0] if label.startswith("datum-") else "mm"
                report["units"][label] = vector_info(path, unit, label.startswith("datum-"))
            if "views" in r["result"] and json.loads(raw)["op"] == "export_exact":
                report["cases"][label] = {
                    "nativeHostMs": item["nativeMs"], "chromiumWorkerRoundTripMs": elapsed,
                    "views": {v["name"]: len(v["strokes"]) for v in r["result"]["views"]},
                    "summary": r["result"]["summary"],
                }
    finally:
        page.close()
    assert len(fixtures)==3 and "51 bodies + 2 curves" in report["cases"]
    assert report["units"]["building.svg"] == report["units"]["building.dxf"]
    assert all(report["units"]["building.svg"].values())
    return fixtures, report


def perform_ui(url, browser, fixtures, out, report):
    seed=fixtures["UI checkpoint"]
    def row(t, start, fmt):
        return t.wait("""([m,f])=>proof.calls.slice(m).find(c=>c.request.op==='export_exact'&&
            c.request.export.format==='make2d' && c.reply.ok && c.reply.result.format===f)""",
                      [start, fmt])
    def issue_drawing(t, command):
        mark = t.mark()
        t.issue(command)
        return row(t, mark, "make2d")
    def download(t, action, fmt):
        mark=t.mark()
        with t.p.expect_download(timeout=60000) as event: action()
        d=event.value
        assert d.suggested_filename.lower().endswith("."+fmt), d.suggested_filename
        path=out/("workbench."+fmt)
        d.save_as(path)
        assert path.read_bytes()==decode_result(row(t,mark,fmt)["reply"])
        # The actual fourth pane camera is not necessarily the native default perspective.
        return vector_info(path,"mm")
    # Use a normal Save to get the current project envelope (never hard-code or
    # fabricate checkpoint/version fields). Open the real portable fixture cold.
    t=LIVE(browser,url)
    try:
        t.issue("Box Width=2m Depth=3m Height=4m"); t.committed(0,"box"); t.read(1)
        with t.p.expect_download() as ev:t.issue("Save File=b1-template.tomo3d.json")
        template=json.loads(Path(ev.value.path()).read_text(encoding="utf-8"))
        assert template["schemaVersion"]=="tomo3d.project.kernel-session/2"
    finally:t.p.close()
    path=out/"public-stepped-building.tomo3d.json"
    path.write_text(json.dumps({**template,**seed},separators=(",",":")), encoding="utf-8")
    t=LIVE(browser,url)
    try:
        t.p.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
        t.wait("()=>proof.calls.some(c=>c.request.op==='stage_open'&&c.reply.ok)")
        expect(t.p.locator('.command-bar__log-text').filter(has_text="public-stepped-building")).to_be_visible()
        t.issue("ZoomExtents")
        t.issue("SelAll")
        expect(t.p.locator(".command-bar__log-text").filter(has_text="SelAll: 5 exact whole object")).to_be_visible()
        mark=t.mark()
        result=issue_drawing(t,"Make2D View=4View Hidden=Yes Unit=mm Scale=1:100 Section=0m,0m,1.5m:0,0,1")
        assert result["reply"]["revision"]==seed["kernelRevision"]
        drawing=result["reply"]["result"]
        assert len(drawing["views"])==4 and all(v["strokes"] for v in drawing["views"])
        assert (drawing["summary"]["bodies"],drawing["summary"]["curves"])==(3,2),drawing["summary"]
        scope=result["request"]["export"]["scope"]["ids"]
        assert {"slope-datum","rear-rail"}<=set(scope) and "wall" in scope,scope
        sheet=t.p.get_by_role("region",name="Make2D drawing")
        expect(sheet).to_be_visible()
        # Browser-visible sheet must actually contain plotted paths, not only
        # command log text or a green IPC response with missing UI.
        assert sheet.locator("svg line,svg polyline,svg path").count()>8
        # One-click export is visible without scrolling; a button in the
        # off-screen DOM is not enough (Playwright click would auto-scroll it).
        for fmt in ("SVG","DXF"):
            button=sheet.get_by_role("button",name="Export "+fmt,exact=True)
            assert button.evaluate("""b=>{const r=b.getBoundingClientRect();
              const hit=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);
              return hit!==null && b.contains(hit)}"""),fmt+" is below the fold"
        t.p.screenshot(path=str(out/"physical-four-view.png"))
        readback={}
        for fmt in ("svg","dxf"):
            b=sheet.get_by_role("button",name="Export "+fmt.upper(),exact=True)
            expect(b).to_be_enabled()
            readback[fmt]=download(t,b.click,fmt)
        assert readback["svg"]==readback["dxf"] and all(readback["svg"].values())
        assert not t.p.evaluate("""m=>proof.calls.slice(m).some(c=>c.request.op==='execute')""",mark)
        report["physicalFourViewLayers"]=readback["svg"]
        # Real change to the active camera must change the current view projection.
        t.issue("SelNone")
        t.issue("Perspective")
        t.issue("ZoomExtents")
        before=issue_drawing(t,"Make2D View=Current Unit=m")
        box=t.canvas.bounding_box()
        x,y=box["x"]+box["width"]*.38,box["y"]+box["height"]*.43
        t.p.mouse.move(x,y);t.p.mouse.down(button="right")
        try:t.p.mouse.move(x+97,y-34,steps=14)
        finally:t.p.mouse.up(button="right")
        t.p.evaluate("()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))")
        after=issue_drawing(t,"Make2D View=Current Unit=m")
        a,b=before["request"]["export"]["camera"],after["request"]["export"]["camera"]
        assert a["projection"]==b["projection"]=="perspective" and a["eye"]!=b["eye"],(a,b)
        assert before["reply"]["result"]["views"]!=after["reply"]["result"]["views"]
        report["physicalOrbit"]={"eyeBefore":a["eye"],"eyeAfter":b["eye"]}
        assert not t.errors,t.errors
    except Exception:
        t.dump()
        raise
    finally:t.p.close()


    # Fresh window, cold open, 48 structural columns on three levels. A
    # live animation counter measures responsiveness while HLR runs off-thread.
    t=LIVE(browser,url)
    try:
        name="public-stepped-building-51.tomo3d.json"
        path=out/name
        path.write_text(json.dumps({**template,**fixtures["UI medium checkpoint"]},
                                  separators=(",",":")),encoding="utf-8")
        t.p.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
        expect(t.p.locator('.command-bar__log-text').filter(has_text=name)).to_be_visible(timeout=60000)
        mark=t.mark()
        t.p.evaluate("""()=>{window.b1Frames=[];let prev=performance.now();
          function tick(now){if(!window.b1Frames)return;window.b1Frames.push(now-prev);prev=now;requestAnimationFrame(tick)}
          requestAnimationFrame(tick)}""")
        start=time.perf_counter()
        result=issue_drawing(t,"Make2D View=4View Scale=1:100 Section=Off")
        sheet=t.p.get_by_role("region",name="Make2D drawing")
        expect(sheet.get_by_role("img")).to_have_count(4,timeout=60000)
        elapsed=(time.perf_counter()-start)*1000
        summary=result["reply"]["result"]["summary"]
        assert (summary["bodies"],summary["curves"])==(51,2),summary
        strokes=sheet.locator("polyline").count()
        assert strokes==sum(len(v["strokes"]) for v in result["reply"]["result"]["views"])
        assert not t.p.evaluate("""m=>proof.calls.slice(m).some(c=>c.request.op==='execute')""",mark)
        frames=t.p.evaluate("()=>{const v=window.b1Frames;window.b1Frames=null;return v}")
        assert frames, "no browser render tick throughout physical interaction"
        report["physicalMedium"]={"elapsedMs":elapsed,"strokes":strokes,"summary":summary,
                                  "animationFrames":len(frames),"maxFrameMs":max(frames)}
        t.p.screenshot(path=str(out/"physical-51-bodies.png"))
        assert not t.errors,t.errors
    except Exception:
        t.dump()
        raise
    finally:t.p.close()


    t=LIVE(browser,url)
    try:
        # Real rendered block leaves and ordinary group members are hit by the
        # user's drag. The remote copy at x=16m is deliberately outside.
        path=out/"public-linked-bays.tomo3d.json"
        path.write_text(json.dumps({**template,**fixtures["UI linked checkpoint"]},
                                  separators=(",",":")),encoding="utf-8")
        t.p.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
        expect(t.p.locator(".command-bar__log-text").filter(has_text=path.name)).to_be_visible(timeout=60000)
        t.issue("ZoomExtents")
        def marquee(x0,x1,y0,y1,z0,z1,modifier=None):
            pts=[t.xy([x,y,z]) for x in (x0,x1) for y in (y0,y1) for z in (z0,z1)]
            a=[min(p[i] for p in pts)-9 for i in (0,1)]
            b=[max(p[i] for p in pts)+9 for i in (0,1)]
            viewport=t.canvas.bounding_box()
            assert all(viewport["x"] <= p[0] <= viewport["x"]+viewport["width"] and
                       viewport["y"] <= p[1] <= viewport["y"]+viewport["height"] for p in (a,b)), (a,b,viewport)
            if modifier:t.p.keyboard.down(modifier)
            try:
                t.p.mouse.move(*a);t.p.mouse.down()
                try:t.p.mouse.move(*b,steps=12)
                finally:t.p.mouse.up()
            finally:
                if modifier:t.p.keyboard.up(modifier)
        def witness(want_instance, capture=False):
            result=issue_drawing(t,"Make2D View=Top Scale=1:100")
            request=result["request"]["export"]
            inside="00000000-0000-0000-0000-000000000007"
            outside="00000000-0000-0000-0000-000000000008"
            ids=set(request["scope"]["ids"])
            assert "loose-line" in ids and "loose-wall" in ids,ids
            assert (inside in ids)==want_instance and outside not in ids,ids
            output=result["reply"]["result"]
            count=2 if want_instance else 1
            assert output["summary"]=={"bodies":count,"curves":count,"skipped":0},output["summary"]
            sources={s["source"] for v in output["views"] for s in v["strokes"]}
            assert not any(outside in src for src in sources)
            assert any(inside in src for src in sources)==want_instance
            if capture:
                t.p.screenshot(path=str(out/"physical-linked-marquee.png"))
            t.p.get_by_role("button",name="Close Make2D",exact=True).click()
            return sorted(ids)
        # Actual frame stability for camera fit; do not guess projection from a
        # synthetic scene. Wait for the rendered window's center not to move.
        t.p.wait_for_function("""()=>{const a=proof.world([0,0,0]);let s=window.b1Fit;
            if(!s||Math.hypot(a[0]-s.a[0],a[1]-s.a[1])>.05)s=window.b1Fit={a,n:0};
            return ++s.n>=5}""",polling="raf")
        marquee(-2,4,-1,1,0,2)
        complete=witness(True)
        marquee(-2,-1,0,1,0,2,"Control")
        reduced=witness(False)
        marquee(-2,-1,0,1,0,2,"Shift")
        restored=witness(True, capture=True)
        assert complete==restored
        report["physicalLinkedMarquee"]={"initial":complete,"ctrlSubtract":reduced,"shiftAdd":restored}
        assert not t.errors,t.errors
    except Exception:
        t.dump()
        raise
    finally:t.p.close()


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out",required=True,type=Path)
    p.add_argument("--dist",type=Path,default=DESKTOP/"dist")
    args=p.parse_args(); out=args.out.resolve(); out.mkdir(parents=True,exist_ok=True)
    dist=args.dist.resolve()
    assert dist.parent==DESKTOP and dist.name=="dist" and (dist/"index.html").is_file()
    subprocess.run(["node","scripts/build-kernel.mjs","--verify-dist"],cwd=DESKTOP,check=True)
    trace=out/"native.jsonl"
    BRIDGE["cargo_test"]("pack_b1_drafting_wire","mixed_building_four_views_units_and_parity",
                          env=dict(os.environ,TOMO_PACK_B1_TRACE=str(trace)))
    [worker]=(dist/"assets").glob("kernelSessionV2.worker-*.js")
    with BRIDGE["server"](dist) as url,sync_playwright() as pw:
        b=pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH") or shutil.which("chromium"),
                             args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        try:
            seed,report=compare_native(url,worker,b,trace,out)
            (out/"worker-report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
            print(f'PASS production worker: {report["rows"]} byte-identical native replies; '
                  f'{len(report["units"])} independently parsed SVG/DXF exports.',flush=True)
            perform_ui(url,b,seed,out,report)
        finally:b.close()
    report["artifactsSHA256"]={path.name:hashlib.sha256(path.read_bytes()).hexdigest()
                                for path in sorted(out.iterdir()) if path.suffix in {".svg",".dxf",".png"} or path.name.endswith(".tomo3d.json")}
    (out/"report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(json.dumps(report,indent=2))

if __name__=="__main__": main()
