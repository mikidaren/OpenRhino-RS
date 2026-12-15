"""Validation-only replay. Record the original failure, then use a real project Open."""
import json, os, re, sys, traceback
from pathlib import Path
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from threading import Thread
from playwright.sync_api import sync_playwright

root=Path("/tmp/skp-fixtures")
out=Path("/tmp/skp-browser-evidence")
out.mkdir(exist_ok=True)
expected={
    "2021": (9,0, [[-0.5808781385421753,-0.7699137330055237,-0.0007421955233439803],[-0.08851877599954605,-0.43758103251457214,1.6490017175674438]]),
    "2021_lc": (17,15, [[0.14775817096233368,0.14082148671150208,-0.02500000037252903],[2.9213147163391113,1.4901658296585083,2.125]]),
    "synthetic": (0,1, [[1,2,3],[2,2,3]])
}
def bbox(points):
    return [[fn(p[i] for p in points) for i in range(3)] for fn in (min,max)]
def xyz(p):
    return [p[k] for k in ("x","y","z")] if isinstance(p,dict) else p
def close(a,b,tol=1e-5):
    assert max(abs(x-y) for u,v in zip(a,b) for x,y in zip(u,v)) <= tol, (a,b)
def seed():
    p=[[100,100,0],[102,100,0],[102,103,0],[100,103,0],[100,100,4],[102,100,4],[102,103,4],[100,103,4]]
    faces=[([0,3,2,1],[0,0,-1]),([4,5,6,7],[0,0,1]),([0,1,5,4],[0,-1,0]),([1,2,6,5],[1,0,0]),([2,3,7,6],[0,1,0]),([3,0,4,7],[-1,0,0])]
    positions=[];normals=[];indices=[]
    for ids,n in faces:
        i=len(positions);positions.extend(p[j] for j in ids);normals.extend([n]*4);indices.extend([i,i+1,i+2,i,i+2,i+3])
    assert len(indices)==36 and bbox(positions)==[[100,100,0],[102,103,4]]
    return {"schemaVersion":2,"app":"OpenRhino-RS","savedAt":"2026-01-01T00:00:00Z","name":"SKP seed box","meshes":[{"id":"skp-seed","name":"Seed Box","layer":"Default","color":[150,160,175],"positions":positions,"normals":normals,"indices":indices,"edges":[],"opacity":1}],"curves":[],"layers":[{"name":"Default","color":[150,160,175]}],"activeLayer":"Default","blueprint":{"version":"1.0","name":"Empty","description":"","nodes":[],"wires":[]}}
seed_file=out/"seed.openrhino.json"
seed_file.write_text(json.dumps(seed()),encoding="utf-8")

def replay(browser,url,name):
    page=browser.new_page(locale="en-US",viewport={"width":1320,"height":780},device_scale_factor=.45,accept_downloads=True,service_workers="block")
    page.set_default_timeout(20000)
    errors=[]; console=[]
    page.on("pageerror",lambda e:errors.append(str(e)))
    page.on("console",lambda m:console.append({"type":m.type,"text":m.text}))
    page.route("**/*",lambda r:r.continue_() if r.request.url.startswith(url) else r.abort())
    def logs(): return page.locator(".command-bar__log-text").all_text_contents()
    def dump(label):
        (out/f"{name}.{label}.logs.json").write_text(json.dumps({"commands":logs(),"pageErrors":errors,"console":console},ensure_ascii=False),encoding="utf-8")
    def command(text):
        bar=page.locator(".command-bar__input")
        bar.fill(text);bar.press("Enter")
    def save(label):
        with page.expect_download() as event: command("Save")
        download=event.value
        raw=download.path().read_bytes()
        (out/f"{name}.{label}.json").write_bytes(raw)
        d=json.loads(raw)
        print("SAVE",name,label,"schema",d.get("schemaVersion"),"meshes",len(d.get("meshes",[])),"curves",len(d.get("curves",[])),"exact",len(d.get("exactBodies",[])),"canonical",len(d.get("canonicalBodies",[])),flush=True)
        dump(label)
        d.pop("savedAt",None)
        return d
    def choose(cmd,file,pattern):
        with page.expect_file_chooser() as ev: command(cmd)
        ev.value.set_files(str(file))
        msg=page.locator(".command-bar__log-text").filter(has_text=re.compile(pattern)).last
        msg.wait_for(state="attached")
        return msg.text_content()
    try:
        page.goto(url)
        page.locator(".viewport3d canvas").first.wait_for()
        # Original reproduction, preserve exact download and logs before using seed.
        command("Box 2 3 4")
        old=save("original")
        page.wait_for_timeout(1000)
        later=save("original-after-1s")
        print("ORIGINAL_COMMANDS",name,json.dumps(logs(),ensure_ascii=False),flush=True)
        print("ORIGINAL_SEED",name,len(old["meshes"]),len(old["curves"]),len(later["meshes"]),len(later["curves"]),flush=True)
        choose("Open",seed_file,r"Opened project .*SKP seed box")
        base=save("base")
        assert len(base["meshes"])==1 and not base["curves"],"Missing seed Box after normal project Open"
        assert base["meshes"][0]["id"]=="skp-seed"
        close(bbox(base["meshes"][0]["positions"]),[[100,100,0],[102,103,4]])
        message=choose("ImportSKP",root/f"{name}.skp",r"^ImportSKP: imported ")
        m=re.search(r"imported (\d+) mesh\(es\), (\d+) curve\(s\)",message)
        assert m,message
        counts=tuple(map(int,m.groups()))
        em,ec,eb=expected[name]
        assert counts==(em,ec),(counts,(em,ec))
        imported=save("imported")
        assert len(imported["meshes"])==em+1 and len(imported["curves"])==ec
        assert imported["meshes"][0]==base["meshes"][0],"Import changed seed Box"
        points=[xyz(p) for mesh in imported["meshes"][1:] for p in mesh["positions"]]+[xyz(p) for curve in imported["curves"] for p in curve["points"]]
        actual=bbox(points);close(actual,eb)
        assert all(c["layer"]!="HiddenLines" for c in imported["curves"])
        if name=="synthetic": assert imported["curves"][0]["layer"]=="VisibleLines"
        print("IMPORT_PASS",name,counts,"bbox",actual,flush=True)
        command("SelLast")
        msg=page.locator(".command-bar__log-text").filter(has_text=re.compile(r"^SelLast: \d+ object\(s\) selected\.$")).last
        msg.wait_for(state="attached")
        assert msg.text_content()==f"SelLast: {em+ec} object(s) selected."
        print("SELLAST_PASS",name,msg.text_content(),flush=True)
        command("Undo")
        restored=save("restored")
        for key in ("meshes","curves","layers","activeLayer","groups"):
            assert restored.get(key)==base.get(key),f"Undo failed: {key}"
        assert not errors,errors
        print("BROWSER_PASS",name,flush=True)
        return {"status":"pass","counts":counts,"bbox":actual,"original_counts":[len(old["meshes"]),len(old["curves"])],"original_after_1s":[len(later["meshes"]),len(later["curves"])]}
    except Exception as exc:
        traceback.print_exc()
        print("BROWSER_FAIL",name,repr(exc),flush=True)
        page.screenshot(path=str(out/f"{name}.failure.png"))
        return {"status":"fail","error":str(exc)}
    finally:
        dump("final")
        page.close()

if __name__=="__main__":
    results={}
    handler=partial(SimpleHTTPRequestHandler,directory=str(Path("apps/desktop/dist").resolve()))
    with ThreadingHTTPServer(("127.0.0.1",0),handler) as server, sync_playwright() as pw:
        Thread(target=server.serve_forever,daemon=True).start()
        browser=pw.chromium.launch(args=["--use-angle=swiftshader","--enable-unsafe-swiftshader","--disable-dev-shm-usage"])
        try:
            for name in expected:
                try: results[name]=replay(browser,f"http://127.0.0.1:{server.server_port}/",name)
                except Exception as e:
                    traceback.print_exc()
                    results[name]={"status":"fail","error":str(e)}
        finally:
            browser.close()
            server.shutdown()
    (out/"results.json").write_text(json.dumps(results,indent=2),encoding="utf-8")
    print("BROWSER_RESULTS",json.dumps(results),flush=True)
    sys.exit(0 if all(r["status"]=="pass" for r in results.values()) else 1)
