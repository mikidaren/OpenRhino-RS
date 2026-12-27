"""Pack B2: actual native/WASM parity and physical workbench quantities.

Repeat with CHROMIUM_PATH pointing to Chromium and a same-checkout production dist:
  python apps/desktop/proofs/pack-b2-quantities.py --out /tmp/b2
Only self-generated public geometry. Commands, pointer picks, settings, and file
uploads/downloads are real workbench controls; observers never alter app state.
"""
import argparse
import csv
import hashlib
import io
import json
import math
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import time

from playwright.sync_api import expect, sync_playwright

HERE = Path(__file__).resolve().parent
DESKTOP = HERE.parent
BRIDGE = runpy.run_path(str(HERE / "wave2-parity.py"))
LIVE = runpy.run_path(str(HERE / "wave-m2-workbench.py"))["Live"]
# M2's original observer sampled perspective cameras only. Extend the
# read-only screen-frame observer for genuine orthogonal mouse coordinates.
_live_globals = LIVE.__init__.__globals__
_perspective_only = "if (scene.isScene && camera.isPerspectiveCamera &&"
assert _perspective_only in _live_globals["observer"]
_live_globals["observer"] = _live_globals["observer"].replace(
    _perspective_only,"if (scene.isScene && (camera.isPerspectiveCamera || camera.isOrthographicCamera) &&",1)
UNITS = {"m": 1., "mm": .001, "cm": .01, "ft": .3048, "in": .0254}
OCCURRENCE = "00000000-0000-0000-0000-000000000008"
SENTINEL = "00000000-0000-0000-0000-000000000009"


def near(actual, expected):
    assert math.isclose(actual, expected, rel_tol=1e-9, abs_tol=1e-8), (actual, expected)


def by_entity(rows, key):
    [row] = [r for r in rows if r["entityId"] == key]
    return row


def native_parity(url, worker, browser, trace, out):
    page = browser.new_page()
    send = BRIDGE["worker_rpc"](page, url, worker)
    cases = {}
    seed = None
    count = 0
    try:
        for line in trace.open(encoding="utf-8"):
            item = json.loads(line)
            start = time.perf_counter()
            actual = send(item["request"])
            ms = (time.perf_counter() - start) * 1000
            BRIDGE["strict_bytes"](item["reply"], actual, item["label"])
            count += 1
            r = json.loads(actual)
            label = item["label"]
            if label == "UI checkpoint":
                seed = {"kernelRevision": r["revision"], "kernelCheckpoint": r["result"]["archive"]}
            if "report" in r["result"] or "measurement" in r["result"]:
                cases[label] = {"nativeMs": item["nativeMs"], "chromiumWorkerMs": ms,
                                "reply": r["result"]}
    finally:
        page.close()
    assert seed and len(cases) >= 8
    return seed, cases, count


def save_current(t, path):
    with t.p.expect_download() as ev:
        t.issue("Save File=" + path.name)
    ev.value.save_as(path)
    return json.loads(path.read_text(encoding="utf-8"))


def cold_open(t, path):
    t.p.locator('input[type=file][accept*=".3dm"]').set_input_files(str(path))
    expect(t.p.locator(".command-bar__log-text").filter(has_text=path.name)).to_be_visible(timeout=60000)
    return t.wait("()=>proof.calls.find(c=>c.request.op==='stage_open'&&c.reply.ok)")["reply"]["revision"]


def fit_top(t):
    t.issue("Top")
    # Wait until the actual rendered camera is orthographic + overhead,
    # not just until the command has been accepted by React. A stale
    # perspective frame gives entirely different mouse pixel coordinates.
    t.p.wait_for_function("""()=>{const [,v]=[...proof.frames].find(([,v])=>v.canvas.isConnected)||[];
        return v?.camera.isOrthographicCamera===true&&v.camera.getWorldDirection(v.camera.position.clone()).z<-.99}""",polling="raf")
    t.issue("ZoomExtents")
    # Wait for a fresh series of stable actual camera frames after fit.
    t.p.evaluate("()=>{window.b2Fit=undefined}")
    t.p.wait_for_function("""()=>{const a=proof.world([0,0,0]),b=proof.world([2,3,4]);let s=window.b2Fit;
        if(!s||Math.hypot(a[0]-s.a[0],a[1]-s.a[1],b[0]-s.b[0],b[1]-s.b[1])>.05)s=window.b2Fit={a,b,n:0};
        return ++s.n>=12}""",polling="raf")


def marquee(t, bounds):
    x0,x1,y0,y1,z0,z1 = bounds
    pts = [t.xy([x,y,z]) for x in (x0,x1) for y in (y0,y1) for z in (z0,z1)]
    a = [min(p[i] for p in pts)-8 for i in (0,1)]
    b = [max(p[i] for p in pts)+8 for i in (0,1)]
    viewport=t.canvas.bounding_box()
    assert all(viewport["x"] <= p[0] <= viewport["x"]+viewport["width"] and
               viewport["y"] <= p[1] <= viewport["y"]+viewport["height"] for p in (a,b)),(a,b,viewport)
    t.p.mouse.move(*a);t.p.mouse.down()
    try:t.p.mouse.move(*b,steps=14)
    finally:t.p.mouse.up()


def select_sub(t, point):
    t.issue("SelNone")
    t.p.keyboard.down("Control");t.p.keyboard.down("Shift")
    try:t.click(point)
    finally:t.p.keyboard.up("Shift");t.p.keyboard.up("Control")


def native_report(t, mark, revision=None):
    return t.wait("""([m,r])=>proof.calls.slice(m).find(c=>c.request.op==='inspect_mass_properties'&&
        c.request.scope&&c.reply.ok&&c.reply.result.report&&(r===null||c.reply.revision===r))""",[mark,revision])


def panel(t):
    item=t.p.locator('aside[aria-label="Native quantity report"]')
    expect(item).to_be_visible()
    return item


def close_report(t):
    item=t.p.locator('aside[aria-label="Native quantity report"]')
    if item.is_visible():item.get_by_role("button",name="Close quantity report").click()


def query(t, command, revision=None):
    mark=t.mark();t.issue(command)
    receipt=native_report(t,mark,revision)
    panel(t)
    return receipt["reply"]["result"]["report"]


def assert_mixed(report, volume=24., area=52.):
    rows=report["rows"]
    body=by_entity(rows,"loose-box")
    inst=by_entity(rows,"prototype")
    datum=by_entity(rows,"space-line")
    assert inst["instancePath"]==[OCCURRENCE] and not any(SENTINEL in r.get("instancePath",[]) for r in rows)
    near(body["metrics"]["areaM2"]["value"],area);near(body["metrics"]["volumeM3"]["value"],volume)
    near(inst["metrics"]["areaM2"]["value"],88.);near(inst["metrics"]["volumeM3"]["value"],48.)
    near(datum["metrics"]["lengthM"]["value"],5.)
    assert body["layer"]["name"]=='结构, "砼"' and body["material"]["name"]=='混凝土, "A"'


def set_unit(t,unit):
    t.issue("Options")
    select=t.p.get_by_label("Unit system",exact=True)
    if not select.is_visible():t.p.get_by_role("button",name="Units",exact=True).click()
    select.select_option(unit)
    t.p.get_by_role("button",name="OK",exact=True).click()
    expect(t.p.locator(".rhino-status-bar__units")).to_contain_text(unit)


def download_and_parse(t,out,unit,rev):
    scale=1/UNITS[unit]
    names={"length":unit,"area":unit+"²","volume":unit+"³"}
    grand=panel(t).locator("tr").filter(has_text="Grand Total")
    expect(grand).to_be_visible()
    cells=grand.locator("td").all_text_contents()
    for display,metric,expected in [(cells[1],"area",140.*scale**2),(cells[2],"volume",72.*scale**3),(cells[3],"length",5.*scale)]:
        number,suffix=display.split()
        assert suffix==names[metric],(display,names)
        near(float(number),expected)
    for fmt in ("CSV","JSON"):
        with t.p.expect_download(timeout=60000) as ev:
            panel(t).get_by_role("button",name="Export "+fmt,exact=True).click()
        assert ev.value.suggested_filename.lower().endswith("."+fmt.lower())
        ev.value.save_as(out/f"takeoff-{unit}.{fmt.lower()}")
    data=json.loads((out/f"takeoff-{unit}.json").read_text(encoding="utf-8"))
    assert data["schema"]=="tomo.quantities.report/1" and data["sourceSchema"]=="tomo.quantities/1"
    assert data["revision"]==rev and data["units"]==names,data
    rows=data["rows"]
    body=by_entity(rows,"loose-box"); inst=by_entity(rows,"prototype"); line=by_entity(rows,"space-line")
    near(body["metrics"]["volume"]["value"],24.*scale**3);near(body["metrics"]["area"]["value"],52.*scale**2)
    near(inst["metrics"]["volume"]["value"],48.*scale**3);near(inst["metrics"]["area"]["value"],88.*scale**2)
    near(line["metrics"]["length"]["value"],5.*scale)
    assert inst["instancePath"]==[OCCURRENCE] and inst["definition"]["name"]=='Bay, "A"'
    assert not any(SENTINEL in r.get("instancePath",[]) for r in rows)
    assert body["layer"]["name"]=='结构, "砼"' and body["material"]["name"]=='混凝土, "A"'
    assert data["groups"],"No grouped quantities in JSON"
    near(data["totals"]["area"]["value"],140.*scale**2)
    near(data["totals"]["volume"]["value"],72.*scale**3)
    near(data["totals"]["length"]["value"],5.*scale)
    raw=(out/f"takeoff-{unit}.csv").read_bytes()
    assert raw.startswith(b"\xef\xbb\xbf"),"CSV needs UTF-8 BOM for Excel"
    parsed=list(csv.DictReader(io.StringIO(raw.decode("utf-8-sig"),newline="")))
    # Use independent csv parser, not production string split; embedded comma/quote must survive.
    objects=[r for r in parsed if r["Record"]=="object"]
    [loose]=[r for r in objects if r["ID"]=="loose-box"]
    assert loose["Layer"]=='结构, "砼"' and loose["Material"]=='混凝土, "A"'
    near(float(loose[f"Area ({names['area']})"]),52.*scale**2)
    near(float(loose[f"Volume ({names['volume']})"]),24.*scale**3)
    [total]=[r for r in parsed if r["Record"]=="total"]
    near(float(total[f"Area ({names['area']})"]),140.*scale**2)
    near(float(total[f"Volume ({names['volume']})"]),72.*scale**3)
    near(float(total[f"Length ({names['length']})"]),5.*scale)
    [definition]=[r for r in parsed if r["Record"]=="definition" and r["Name"]=='Bay, "A"']
    near(float(definition[f"Volume ({names['volume']})"]),48.*scale**3)
    assert all(int(r["Revision"])==rev for r in parsed)
    assert {"layer","material","definition"}<=set(r["Record"] for r in parsed)
    return {"unit":unit,"csvRows":len(parsed),"jsonRows":len(rows),"area":140*scale**2,"volume":72*scale**3,"length":5*scale}


def physical(url,browser,seed,out):
    t=LIVE(browser,url)
    try:
        t.issue("Box Width=2m Depth=3m Height=4m");t.committed(0,"box");t.read(1)
        template=save_current(t,out/"quantity-template.tomo3d.json")
        assert template["schemaVersion"]=="tomo3d.project.kernel-session/2"
    finally:t.p.close()
    fixture=out/"public-quantity-building.tomo3d.json"
    fixture.write_text(json.dumps({**template,**seed},separators=(",",":")),encoding="utf-8")
    t=LIVE(browser,url)
    evidence={"units":[],"geometry":{}}
    try:
        rev=cold_open(t,fixture);assert rev==seed["kernelRevision"]
        fit_top(t);marquee(t,(-6.,5.,0.,4.,0.,6.))
        report=query(t,"Takeoff",rev);assert_mixed(report)
        mark=t.mark()
        # All three primary commands are independent entries into the report;
        # verify the actual selection does not collapse to the first body.
        for command in ("Area","Volume","Length"):
            close_report(t)
            assert_mixed(query(t,command,rev))
        # Select model units through genuine Options, test each downloaded report.
        for unit in UNITS:
            close_report(t);set_unit(t,unit)
            report=query(t,"BOQ",rev);assert_mixed(report)
            evidence["units"].append(download_and_parse(t,out,unit,rev))
            if unit in {"mm","ft"}:
                idx=t.mark()
                t.issue("Distance From=0,0,0 To="+("3000,4000,0" if unit=="mm" else "3m,4m,0"))
                receipt=t.wait("""m=>proof.calls.slice(m).find(c=>c.request.measurement?.kind==='distance'&&c.reply.ok)""",idx)
                assert receipt["reply"]["revision"]==rev and receipt["request"]["measurement"]["end"]=={"x":3,"y":4,"z":0},receipt
                near(receipt["reply"]["result"]["measurement"]["metres"],5.)
                evidence["units"][-1]["namedDistanceM"]=5.
        t.p.screenshot(path=str(out/"physical-mixed-takeoff.png"))
        assert not t.p.evaluate("m=>proof.calls.slice(m).some(c=>c.request.op==='execute')",mark)
        close_report(t);set_unit(t,"m");fit_top(t)
        # Root selection, native top face and edge by the user's Ctrl+Shift click.
        select_sub(t,[1.,1.5,4.]);face=query(t,"Area",rev)
        assert len(face["rows"])==1,face
        near(face["rows"][0]["metrics"]["areaM2"]["value"],6.)
        near(face["rows"][0]["metrics"]["perimeterM"]["value"],10.)
        close_report(t);select_sub(t,[1.,0.,4.]);edge=query(t,"Length",rev)
        assert len(edge["rows"])==1,edge
        near(edge["rows"][0]["metrics"]["lengthM"]["value"],2.)
        evidence["geometry"].update({"face":face,"edge":edge})
        close_report(t);t.issue("SelNone")
        # Click the box, open the real report and then edit. The same open
        # report must refresh from the new committed revision, not stale mass.
        t.click([1.,1.5,4.]);single=query(t,"MassProps",rev)
        near(by_entity(single["rows"],"loose-box")["metrics"]["volumeM3"]["value"],24.)
        mark=t.mark();t.issue("Scale Factor=2 Center=0m,0m,0m")
        edited=t.committed(mark,"transform_batch");r2=edited["reply"]["revision"]
        assert r2==rev+1
        t.read(r2)
        refreshed=native_report(t,mark,r2)["reply"]["result"]["report"]
        near(by_entity(refreshed["rows"],"loose-box")["metrics"]["volumeM3"]["value"],192.)
        near(by_entity(refreshed["rows"],"loose-box")["metrics"]["areaM2"]["value"],208.)
        expect(panel(t).locator("tr").filter(has_text="Grand Total")).to_contain_text("192 m³")
        mark=t.mark();t.p.keyboard.press("Control+z")
        undone=t.committed(mark,"undo");r3=undone["reply"]["revision"]
        assert r3==r2+1
        # Selection may intentionally clear on Undo, so compare the report's
        # refreshed row for this stable native object, independent of scope.
        refreshed=native_report(t,mark,r3)["reply"]["result"]["report"]
        near(by_entity(refreshed["rows"],"loose-box")["metrics"]["volumeM3"]["value"],24.)
        expect(panel(t).locator("tr").filter(has_text="Grand Total")).to_contain_text("24 m³")
        close_report(t);fit_top(t)
        # Two actual pointer picks. Top view points are planar; use a visible
        # 3-4-5 baseline and check against the observed native input as well.
        def prompt(text):
            t.wait("s=>document.querySelector('.command-bar__prompt-text')?.textContent.includes(s)",text)
        t.issue("SelNone");mark=t.mark();t.issue("Distance")
        prompt("Start point:");t.click([6.,-2.,0.]);prompt("End point:");t.click([10.,1.,0.])
        dist=t.wait("""m=>proof.calls.slice(m).find(c=>c.request.measurement?.kind==='distance'&&c.reply.ok)""",mark)
        assert dist["reply"]["revision"]==r3
        actual=dist["reply"]["result"]["measurement"]["metres"]
        assert abs(actual-5.)<.12,dist
        expect(t.p.locator('.command-bar__log-text').filter(has_text="Exact Distance:")).to_be_visible()
        t.issue("Angle");prompt("Start of first leg:");t.click([6.,-2.,0.]);prompt("End of first leg:");t.click([8.,-2.,0.]);prompt("Start of second leg:");t.click([6.,-2.,0.]);prompt("End of second leg:");t.click([6.,1.,0.])
        angle=t.wait("""m=>proof.calls.slice(m).find(c=>((c.request.measurement?.kind==='angle')||c.request.op==='measure_angle')&&c.reply.ok)""",mark)
        value=angle["reply"]["result"]
        degrees=value.get("measurement",value)["degrees"]
        assert abs(degrees-90.)<3.,angle
        evidence["geometry"].update({"physicalDistanceM":actual,"physicalAngleDegrees":degrees,"scaleRevision":r2,"undoRevision":r3})
        assert not t.p.evaluate("m=>proof.calls.slice(m).some(c=>c.request.op==='execute')",mark)
        # Fixture envelope begins with the current app's default metadata
        # layer, not the authored native graph layer. Choose an actual
        # existing native current layer using the normal panel (Save needs it).
        t.p.get_by_role("button",name='Set current layer: 结构, "砼"',exact=True).click()
        expect(t.p.get_by_role("button",name='Current layer: 结构, "砼"',exact=True)).to_be_visible()
        saved=save_current(t,out/"after-undo.tomo3d.json")
        assert saved["kernelRevision"]==r3
        assert not t.errors,t.errors
    except Exception:
        t.dump();t.p.screenshot(path=str(out/"physical-error.png"));raise
    finally:t.p.close()
    t=LIVE(browser,url)
    try:
        rev=cold_open(t,out/"after-undo.tomo3d.json")
        fit_top(t);marquee(t,(-6.,5.,0.,4.,0.,6.))
        assert_mixed(query(t,"Takeoff",rev))
        reread=save_current(t,out/"reopened.tomo3d.json")
        assert reread["kernelCheckpoint"]==saved["kernelCheckpoint"]
        assert not t.errors,t.errors
        evidence["coldOpenCheckpointEqual"]=True
    finally:t.p.close()
    return evidence


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out",required=True,type=Path)
    parser.add_argument("--native-trace",type=Path,help="Replay an already completed same-checkout native acceptance run (the default reruns it).")
    args=parser.parse_args();out=args.out.resolve();out.mkdir(parents=True,exist_ok=True)
    dist=DESKTOP/"dist"
    subprocess.run(["node","scripts/build-kernel.mjs","--verify-dist"],cwd=DESKTOP,check=True)
    trace=out/"native.jsonl"
    if args.native_trace:
        source=args.native_trace.resolve()
        if source!=trace:shutil.copyfile(source,trace)
    else:
        BRIDGE["cargo_test"]("pack_b2_quantities_wire","architectural_mixed_quantities_and_history",env=dict(os.environ,TOMO_PACK_B2_TRACE=str(trace)))
    [worker]=(dist/"assets").glob("kernelSessionV2.worker-*.js")
    with BRIDGE["server"](dist) as url,sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH") or shutil.which("chromium"),args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        try:
            seed,cases,count=native_parity(url,worker,browser,trace,out)
            print(f"Native/WASM parity: {count} byte-identical replies, {len(cases)} measurement cases",flush=True)
            report={"chromium":browser.version,"nativeWasmReplyCount":count,"nativeWasmExactCases":cases,"physical":physical(url,browser,seed,out)}
        finally:browser.close()
    report["sha256"]={p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(out.iterdir()) if p.suffix in {".json",".csv",".png"}}
    (out/"report.json").write_text(json.dumps(report,indent=2),encoding="utf-8")
    print(json.dumps(report["physical"],indent=2),flush=True)

if __name__=="__main__":main()
