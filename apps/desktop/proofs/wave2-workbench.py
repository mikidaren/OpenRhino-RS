"""Drive the production workbench via real commands, canvas picks, files and downloads.
Run after wave2-parity.py builds dist: python apps/desktop/proofs/wave2-workbench.py
"""
import argparse
import json
import os
import re
import runpy
from pathlib import Path
from playwright.sync_api import sync_playwright, expect

HERE=Path(__file__).resolve().parent
parity=runpy.run_path(str(HERE/"wave2-parity.py"))
OBSERVE=runpy.run_path(str(HERE/"exact-interactions.py"))["OBSERVE"]
# Also observe the same real Three render submission when the user switches to Top.
OBSERVE=OBSERVE.replace("scene.isScene && camera.isPerspectiveCamera &&\n        renderer.domElement",
                        "scene.isScene && (camera.isPerspectiveCamera || camera.isOrthographicCamera) &&\n        renderer.domElement")
SCREEN=(HERE/"wave2-pick-point.js").read_text(encoding="utf-8")
MIME={"svg":"image/svg+xml","dxf":"application/dxf","3dm":"application/octet-stream"}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--only",nargs="+",choices=["boolean","fillet_edge_chain","variable_fillet_edge","shell_with_openings","split_heightfield_by_plane","3dm"],help="Optional focused model/export cases; the baseline Inspector and drafting are always exercised.")
    parser.add_argument("--denied-corner",action=argparse.BooleanOptionalAction,default=True,help="Require a genuinely ambiguous two-edge corner to preserve the live chain draft.")
    options=parser.parse_args()
    selected=set(options.only or [])
    rows=[(json.loads(i),json.loads(o)) for i,o in parity["modeling_rows"]()]
    fixture={q["documentId"]:q["archive"] for q,_ in rows if q["op"]=="stage_open"}
    positive={q["command"]["type"]:(q["documentId"],q["command"]) for q,r in rows
              if q["op"]=="execute" and r["ok"]}
    with parity["server"](Path(os.getenv("TOMO_WAVE2_DIST",str(HERE.parent/"dist")))) as url, sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=os.getenv("CHROMIUM_PATH"),
            args=["--use-angle=swiftshader","--enable-unsafe-swiftshader"])
        ctx=browser.new_context(viewport={"width":1400,"height":900},locale="en-US",accept_downloads=True)
        ctx.add_init_script(OBSERVE)
        # Observe the MIME of the real Blob download; never change it or replace the main save path.
        ctx.add_init_script("""document.addEventListener('click',e=>{const a=e.target.closest?.('a[download]');
          if(a?.href?.startsWith('blob:')){window.lastDownloadName=a.download;window.lastMime=fetch(a.href).then(r=>r.blob()).then(b=>b.type);}},true);""")
        page=ctx.new_page()
        page.set_default_timeout(20000)
        errors=[]
        page.on("pageerror",lambda e:errors.append(str(e)))
        cmd=page.locator(".command-bar__input")
        log=page.locator(".command-bar__log-text")
        def run(text):
            if cmd.evaluate("el=>el.readOnly"):
                cmd.focus()
                cmd.evaluate("""(el,text)=>{el.select();const b=new DataTransfer();b.setData('text/plain',text);
                    el.dispatchEvent(new ClipboardEvent('paste',{clipboardData:b,bubbles:true,cancelable:true}));}""",text)
                expect(cmd).to_have_value(text)
            else: cmd.fill(text)
            cmd.press("Enter")
        def wait(js,arg=None):
            return page.wait_for_function(js,arg=arg,timeout=30000).json_value()
        def cmd_reply(mark,typ):
            return wait("""([m,t])=>proof.calls.slice(m).find(c=>c.request.op==='execute' &&
                             c.request.command?.type===t)""",[mark,typ])
        def load_project(data):
            # Checkpoints are deliberately only admitted into a fresh blank document.
            page.goto(url,wait_until="domcontentloaded");cmd.wait_for()
            opened=log.filter(has_text=re.compile(r"^Opened project .*\(verified-source\.tomo3d\.json\)"))
            expect(opened).to_have_count(0)
            mark=page.evaluate("proof.calls.length")
            page.locator('input[type=file][accept*=".3dm"]').set_input_files({
                "name":"verified-source.tomo3d.json","mimeType":"application/json",
                "buffer":json.dumps(data,ensure_ascii=False).encode()})
            doc=wait("""m=>proof.calls.slice(m).find(c=>c.request.op==='stage_open'&&c.reply.ok)?.reply.documentId""",mark)
            wait("""d=>proof.calls.some(c=>c.request.op==='read' && c.reply.documentId===d && c.reply.ok &&
                     c.reply.result.views.length>0)""",doc)
            # The Worker read can precede the user-visible completion of this file's Open.
            expect(opened).to_be_visible(timeout=30000)
            run("ZoomExtents")
            return doc
        def pick(doc,body,kind,ident=None,count=None):
            for turn in range(14):
                # Allow the real camera/render scheduler to settle after load/orbit.
                page.evaluate("()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))")
                pt=page.evaluate(SCREEN,[doc,body,kind,ident,turn])
                if os.getenv("TOMO_WAVE2_VERBOSE"):
                    print("Physical pick",body,kind,ident,turn,pt,"log",log.last.text_content(),flush=True)
                if pt:
                    if kind!="body":
                        page.keyboard.down("Control");page.keyboard.down("Shift")
                    try: page.mouse.click(*pt)
                    finally:
                        if kind!="body": page.keyboard.up("Shift");page.keyboard.up("Control")
                    if count is None: return
                    try:
                        expect(log.last).to_contain_text(f"({count})",timeout=450)
                        return
                    except AssertionError:
                        if turn%3!=2:
                            if kind=="edge" and turn%3==0:
                                page.mouse.move(*pt);page.mouse.wheel(0,-260)
                            continue
                box=page.locator(".viewport3d canvas").first.bounding_box()
                x,y=box["x"]+box["width"]*.55,box["y"]+box["height"]*.55
                page.mouse.move(x,y);page.mouse.down(button="right")
                try: page.mouse.move(x+72,y+([20,-20,0][turn%3]),steps=9)
                finally: page.mouse.up(button="right")
            raise AssertionError(f"No accepted physical {kind} pick for {body}:{ident}")
        def download(action,fmt):
            mark=page.evaluate("proof.calls.length")
            with page.expect_download(timeout=40000) as d: run(action)
            out=d.value
            assert out.suggested_filename.lower().endswith("."+fmt)
            data=Path(out.path()).read_bytes()
            wire=wait("""([m,f])=>proof.calls.slice(m).find(c=>c.request.op==='export_exact'&&c.reply.ok&&
                            c.reply.result.format===f)""",[mark,fmt])
            assert data==parity["exported"](wire["reply"],fmt)
            assert page.evaluate("window.lastMime")==MIME[fmt]
            assert page.evaluate("window.lastDownloadName")==out.suggested_filename
            print(f"Download {out.suggested_filename!r}: {len(data)} bytes, {MIME[fmt]}",flush=True)
            return data
        try:
            page.goto(url,wait_until="domcontentloaded");cmd.wait_for()
            mark=page.evaluate("proof.calls.length")
            run("_DoorwayDifference")
            expect(log.last).to_contain_text("open an exact model first",ignore_case=True)
            assert not page.evaluate("m=>proof.calls.slice(m).some(c=>c.request.op==='execute')",mark)
            run("Box Width=2m Depth=3m Height=4m")
            initial=cmd_reply(0,"box");assert initial["reply"]["ok"]
            doc=initial["request"]["documentId"]
            wait("d=>proof.calls.some(c=>c.request.op==='read' && c.reply.documentId===d && c.reply.result?.views?.length)",doc)
            run("ZoomExtents")
            pick(doc,initial["request"]["command"]["id"],"body")
            properties=page.get_by_role("button",name="Open Properties",exact=True)
            if properties.is_visible(): properties.click()
            expect(page.get_by_test_id("mass-volume")).to_be_visible(timeout=15000)
            mass=wait("()=>proof.calls.find(c=>c.request.op==='inspect_mass_properties'&&c.reply.ok)")
            assert mass["reply"]["result"]["volumeM3"]==24 and mass["reply"]["result"]["areaM2"]["value"]==52
            expect(page.get_by_test_id("mass-volume")).to_contain_text("24 m³")
            expect(page.get_by_test_id("mass-area")).to_contain_text("52 m²")
            print("PASS physical body pick and visible Inspector:",page.get_by_test_id("mass-volume").inner_text(),page.get_by_test_id("mass-area").inner_text(),flush=True)
            for fmt in ("svg","dxf"):
                data=download("Make2D"+fmt.upper(),fmt)
                assert all(parity["drawing_counts"](data,fmt).values())
                print("PASS actual "+fmt.upper()+" download, verified bytes, MIME, both visible/hidden strokes.",flush=True)
            with page.expect_download() as d: run("Save File=wave2-seed.tomo3d.json")
            template=json.loads(Path(d.value.path()).read_text(encoding="utf-8"))
            assert template["schemaVersion"]=="tomo3d.project.kernel-session/2"
            cases=[
                ("fillet_edge_chain","FilletEdgeChain Radius=1m",lambda c:[(c["body"],"edge",e) for e in c["edges"]]),
                ("variable_fillet_edge","VariableFilletEdge StartRadius=0.5m EndRadius=1m",lambda c:[(c["target"]["body"],"edge",c["target"]["edge"])]),
                ("shell_with_openings","ShellWithOpenings Thickness=0.25m",lambda c:[(c["body"],"face",f) for f in c["opening_faces"]]),
                ("split_heightfield_by_plane","SplitHeightfieldByPlane",lambda c:[(c[k]["body"],"face",c[k]["face"]) for k in ("roof","cutter")]),
                ("boolean","DoorwayDifference",lambda c:[(c[k],"body",None) for k in ("left","right")])]
            for kind,ui,targets in [cases[-1],*cases[:-1]]:
                if selected and kind not in selected: continue
                print("Starting physical "+ui,flush=True)
                src,expected=positive[kind]
                doc=load_project({**template,"kernelRevision":1,"kernelCheckpoint":fixture[src]})
                if kind=="fillet_edge_chain":
                    # Tangent edge pair lies in the top plane. Show it face-on,
                    # as a user would to disambiguate the curved boundary.
                    run("Top");run("ZoomExtents")
                run(ui); title=ui.split()[0];expect(log.last).to_contain_text("(0)")
                mark=page.evaluate("proof.calls.length")
                for n,(body,mode,ident) in enumerate(targets(expected),1):
                    pick(doc,body,mode,ident,n)
                    expect(log.last).to_contain_text(f"({n})",timeout=4000)
                    if kind=="fillet_edge_chain" and n==1 and options.denied_corner:
                        seam=page.evaluate(SCREEN,[doc,body,"corner",expected["edges"]])
                        assert seam,"No visible shared endpoint for the two distinct authored edges"
                        page.keyboard.down("Control");page.keyboard.down("Shift")
                        try: page.mouse.click(*seam)
                        finally: page.keyboard.up("Shift");page.keyboard.up("Control")
                        expect(log.last).to_contain_text("Previous picks kept")
                        expect(log.last).to_contain_text("(1)")
                        assert not page.evaluate("m=>proof.calls.slice(m).some(c=>c.request.op==='execute')",mark)
                        print("PASS ambiguous physical seam: no edit, draft retained exactly one valid edge.",flush=True)
                page.keyboard.press("Enter")
                observed=cmd_reply(mark,kind)
                assert observed["reply"]["ok"] and observed["reply"]["revision"]==2,observed["reply"]
                actual=observed["request"]["command"]
                for key,val in expected.items():
                    if key not in {"new_face","outputs"}: assert actual[key]==val,(kind,key,actual,expected)
                print(f"PASS physical {title}: picks retained their IDs, Rust revision 1→2.",flush=True)
            # Import has its own real store and graph; don't conflate it with an arbitrary mesh.
            if selected and "3dm" not in selected:
                assert not errors,errors
                return
            page.goto(url,wait_until="domcontentloaded");cmd.wait_for()
            page.locator('input[type=file][accept*=".3dm"]').set_input_files(str(HERE/"fixtures/exact-export-admitted-mm.3dm"))
            opened=cmd_reply(0,"import_3dm_document");assert opened["reply"]["ok"]
            wait("()=>proof.calls.some(c=>c.request.op==='read'&&c.reply.result?.documentGraph?.status==='ready')")
            for v in (7,8):
                data=download(f"ExportNative3DM Version={v}","3dm")
                assert data[:32].decode("ascii").rstrip().endswith(str(v*10))
            assert not errors,errors
            print("PASS selected-body mass, real SVG/DXF and Rhino 7/8 downloads match actual kernel bytes/MIME.",flush=True)
        except Exception:
            print("Recent command log:",log.all_text_contents()[-9:],flush=True)
            print("Recent Worker replies:",page.evaluate("proof.calls.slice(-8).map(c=>[c.request.op,c.request.command?.type,c.reply.ok,c.reply.error])"),flush=True)
            raise
        finally:
            ctx.close();browser.close()


if __name__=="__main__": main()
