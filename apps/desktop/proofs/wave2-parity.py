"""Build the production Worker, replay native inputs, then compare raw replies with the Tauri host.
Run: python apps/desktop/proofs/wave2-parity.py (requires npm ci, Rust/wasm-bindgen, Playwright Chromium).
TOMO_WAVE2_DIST may point to dist from a separately completed production build of the same revision;
the bundle is then checked against its own freshly generated Rust binary before testing.
"""
import base64
import contextlib
import functools
import http.server
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading
import xml.etree.ElementTree as ET

from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent
DESKTOP = HERE.parent
ROOT = DESKTOP.parents[1]
CRATE = ROOT / "crates/tomo-kernel-wasm"
MODELS = {"fillet_edge_chain", "variable_fillet_edge", "shell_with_openings",
          "split_heightfield_by_plane", "boolean"}
DRAWS = {"Make2D_Visible", "Make2D_Hidden"}


def cargo_test(name, case, **options):
    return subprocess.run(["cargo", "test", "--locked", "--manifest-path", str(CRATE/"Cargo.toml"),
                           "--test", name, case, "--", "--exact", "--nocapture"],
                          check=True, cwd=ROOT, **options)


def modeling_rows():
    run = cargo_test("wave2_modeling_wire", "wave2_modeling_bridge_transactions",
                     stdout=subprocess.PIPE, text=True, encoding="utf-8")
    marker = "WAVE2_MODEL_WIRE "
    rows = [json.loads(line.split(marker, 1)[1]) for line in run.stdout.splitlines() if marker in line]
    ok, bad = set(), set()
    for request, response in rows:
        req, resp = json.loads(request), json.loads(response)
        if req["op"] == "execute":
            kind = req["command"]["type"]
            if resp["ok"]:
                ok.add(kind)
            elif resp["error"]["code"] != "staleRevision":
                bad.add(kind)
    assert MODELS <= ok and MODELS <= bad, (ok, bad)
    return rows


class Handler(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/__raw_worker_proof__":
            body = b"<!doctype html><title>Exact Worker proof</title>"
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        else:
            super().do_GET()

    def log_message(self, *_):
        pass


@contextlib.contextmanager
def server(dist):
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0),
            functools.partial(Handler, directory=str(dist))) as httpd:
        thread = threading.Thread(target=httpd.serve_forever, daemon=True)
        thread.start()
        try:
            yield f"http://127.0.0.1:{httpd.server_port}"
        finally:
            httpd.shutdown()
            thread.join()


def worker_rpc(page, url, worker):
    page.goto(url + "/__raw_worker_proof__")
    page.evaluate("""url => {
      const w = new Worker(url, {type:"module"}); let id = 0;
      window.rpc = input => new Promise((resolve,reject) => {
        const mine = ++id, timer = setTimeout(()=>{w.terminate();reject(Error("Worker timeout"))},90000);
        w.onerror = e => {clearTimeout(timer);reject(Error(e.message))};
        w.onmessage = ({data}) => {clearTimeout(timer);
          if(data.id !== mine || typeof data.output !== 'string')
            reject(Error(data.transportError || "bad reply correlation"));
          else resolve(data.output);
        };
        w.postMessage({id:mine,input});
      });
    }""", url + "/assets/" + worker.name)
    return lambda raw: page.evaluate("raw=>window.rpc(raw)", raw)


def strict_bytes(left, right, label):
    a, b = left.encode("utf-8"), right.encode("utf-8")
    if a != b:
        at = next((i for i,(x,y) in enumerate(zip(a,b)) if x != y), min(len(a),len(b)))
        raise AssertionError(f"{label}: first different byte {at}, lengths {len(a)}, {len(b)}")


def exported(reply, fmt):
    r = reply["result"]
    assert (r["op"], r["format"]) == ("export_exact", fmt), r.keys()
    data = base64.b64decode(r["bytesBase64"], validate=True)
    assert len(data) == r["byteLength"] > 0
    return data


def drawing_counts(data, fmt):
    if fmt == "svg":
        root = ET.fromstring(data)
        groups = {el.attrib.get("id"): el for el in root.iter()}
        assert root.tag.endswith("}svg") and groups["Make2D_Hidden"].get("stroke-dasharray")
        return {name: sum(node.tag.rsplit("}",1)[-1] in {"line","path","polyline","ellipse"}
                          for node in groups[name]) for name in DRAWS}
    lines = data.decode("ascii").splitlines()
    assert len(lines)%2 == 0
    section = None
    entity = layer = None
    counts = dict.fromkeys(DRAWS, 0)
    for code, value in zip(lines[::2],lines[1::2]):
        code, value = int(code), value.strip()
        if code == 0:
            if section == "ENTITIES" and entity in {"LINE","ARC","CIRCLE","ELLIPSE","SPLINE"}:
                assert layer in DRAWS, layer
                counts[layer] += 1
            entity, layer = value, None
            if value in {"SECTION","ENDSEC"}: section = None
        elif code == 2 and entity == "SECTION": section = value
        elif code == 8 and section == "ENTITIES": layer = value
    return counts


def output_cases(send):
    rows=[]
    def rpc(doc, op, ok=True, **fields):
        raw=json.dumps({"protocolVersion":2,"documentId":doc,"op":op,**fields},separators=(",",":"))
        out=send(raw)
        rows.append((raw,out))
        r=json.loads(out)
        assert r["ok"] is ok, (doc,op,r.get("error"))
        return r
    def box(doc,rev,name,start,size):
        p=lambda xyz: dict(zip("xyz",xyz))
        cmd=dict(type="box",id=name,width=size[0],depth=size[1],height=size[2],placement={
            "origin":p(start),"x_axis":p([1,0,0]),"y_axis":p([0,1,0]),"normal":p([0,0,1])})
        assert rpc(doc,"execute",expectedRevision=rev,command=cmd)["revision"] == rev+1

    doc="parity-output"
    rpc(doc,"open")
    box(doc,0,"rear",[0,0,0],[2,3,4])
    m=rpc(doc,"inspect_mass_properties",expectedRevision=1,entityId="rear")
    v=m["result"]
    assert m["revision"]==1 and v["entityId"]=="rear" and v["volumeM3"]==24
    assert v["areaM2"]=={"method":"analytic_numeric","value":52},v
    b=v["boundsM"]
    assert b["method"]=="analytic_numeric" and b["minLo"]==b["minHi"]==[0,0,0]
    assert b["maxLo"]==b["maxHi"]==[2,3,4],b
    stale=rpc(doc,"inspect_mass_properties",False,expectedRevision=0,entityId="rear")
    assert stale["error"]["code"]=="staleRevision" and stale["revision"]==1
    def export(rev, fmt, **opt):
        r=rpc(doc,"export_exact",expectedRevision=rev,export={"format":fmt,**opt})
        assert r["revision"]==rev
        return exported(r,fmt)
    def draw(rev):
        return {fmt:drawing_counts(export(rev,fmt,view="top",sourceBody="rear"),fmt)
                for fmt in ("svg","dxf")}
    baseline=draw(1)
    assert baseline["svg"]==baseline["dxf"] and all(baseline["svg"].values()), baseline
    # A bigger stock above the selected body hides every one of its projected edges.
    # If the renderer incorrectly drops unselected bodies as occluders, visible rows remain.
    box(doc,1,"front",[-1,-1,5],[4,5,1])
    occluded=draw(2)
    assert occluded["svg"]==occluded["dxf"],occluded
    assert occluded["svg"]["Make2D_Hidden"]>0 and occluded["svg"]["Make2D_Visible"]==0,occluded
    empty=rpc(doc,"export_exact",False,expectedRevision=2,export={"format":"3dm","version":8})
    assert empty["revision"]==2 and empty["error"]["code"]=="nativeDocumentGraphRequired" and "result" not in empty

    for name in ("curtain-open-sheet","roof-bounded-rational"):
        fixture=json.loads((ROOT/"bench/fixtures"/(name+".commands.json")).read_text())
        target="parity-"+name
        rpc(target,"open")
        [command]=fixture["commands"]
        edited=rpc(target,"execute",expectedRevision=0,command=command)
        [ident]=edited["result"]["reply"]["output"]["change"]["upserted"]
        info=rpc(target,"inspect_mass_properties",expectedRevision=1,entityId=ident)["result"]
        area=info["areaM2"]
        assert area["method"]=="certified_interval" and "value" not in area
        assert info["boundsM"]["method"]=="certified_interval"
        if name=="curtain-open-sheet":
            assert info["volumeM3"] is None and area["lower"]<=45.1875<=area["upper"]
        else:
            assert abs(info["volumeM3"]-74.58396315308225)<2e-9
            assert area["lower"] <= 108.181040312 <= area["upper"] and area["upper"]-area["lower"]<=0.025

    doc="parity-graph"
    rpc(doc,"open")
    source=(HERE/"fixtures/exact-export-admitted-mm.3dm").read_bytes()
    def import_bytes(target,blob):
        r=rpc(target,"execute",expectedRevision=0,command={"type":"import_3dm_document","bytes":list(blob)})
        assert r["revision"]==1
        r=rpc(target,"read",expectedRevision=1,chordTolerance=0.01)
        graph=r["result"]["documentGraph"]
        assert graph["status"]=="ready"
        return graph
    original=import_bytes(doc,source)
    assert [len(original[k]) for k in ("layers","materials","groups","definitions","instances")]==[2,1,1,1,2]
    def metadata(g):
        return {k:g[k] for k in ("layers","materials","groups","definitions","objects","instances","metresPerUnit","unitSystem","sourceOmissions","definitionViews")}
    for version in (7,8):
        data=export(1,"3dm",version=version)
        assert data[:32].decode("ascii").startswith("3D Geometry File Format") and data[:32].rstrip().endswith(str(10*version).encode("ascii"))
        cold=f"parity-cold-{version}"
        rpc(cold,"open")
        assert metadata(import_bytes(cold,data))==metadata(original)
        again=rpc(cold,"export_exact",expectedRevision=1,export={"format":"3dm","version":version})
        assert exported(again,"3dm")==data, "native format was not stable after genuine cold re-import"
    opaque="parity-opaque"
    rpc(opaque,"open")
    original_bytes=(ROOT/"crates/tomo-nurbs/src/brep/v2/testdata/stage2_mixed_mm.3dm").read_bytes()
    rpc(opaque,"execute",expectedRevision=0,command={"type":"import_3dm_document","bytes":list(original_bytes)})
    blocked=rpc(opaque,"export_exact",False,expectedRevision=1,export={"format":"3dm","version":8})
    assert blocked["revision"]==1 and blocked["error"]["code"]=="exportRejected" and "result" not in blocked
    print("Verified mass, visibility by parsed SVG/DXF entities, and Rhino V7/V8 graph cold roundtrip.",flush=True)
    return rows


def main():
    # Both products are built here from this source tree; no historical receipt or vendor WASM.
    if os.getenv("TOMO_WAVE2_DIST"):
        dist=Path(os.environ["TOMO_WAVE2_DIST"]).resolve()
        assert dist.name=="dist" and (dist/"index.html").is_file()
        subprocess.run(["node","scripts/build-kernel.mjs","--verify-dist"],cwd=dist.parent,check=True)
    else:
        subprocess.run([shutil.which("npm") or "npm","run","build"], cwd=DESKTOP,check=True)
        dist=DESKTOP/"dist"
    workers=list((dist/"assets").glob("kernelSessionV2.worker-*.js"))
    assert len(workers)==1, workers
    model=modeling_rows()
    with server(dist) as url, sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"))
        try:
            page=browser.new_page()
            send=worker_rpc(page,url,workers[0])
            for i,(raw,expected) in enumerate(model):
                strict_bytes(expected,send(raw),f"native model input {i}")
            rows=model+output_cases(send)
            print(f"Chromium {browser.version}: verified {len(model)} model rows; {len(rows)} total raw receipts.",flush=True)
        finally:
            browser.close()
    with tempfile.TemporaryDirectory() as tmp:
        trace=Path(tmp)/"raw.jsonl"
        trace.write_text("".join(json.dumps(row,separators=(",",":"))+"\n" for row in rows),encoding="utf-8")
        cargo_test("wave2_native_receipts","native_host_receipts",env={**os.environ,"TOMO_WAVE2_RAW_RECEIPTS":str(trace)})


if __name__=="__main__":
    main()
