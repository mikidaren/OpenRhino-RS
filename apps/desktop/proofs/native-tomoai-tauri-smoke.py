"""Actual Tauri frontend + embedded TOMOAI loopback + native document smoke.
Run only an isolated debug executable with trusted test appdata. No remote models.
Set TOMOAI_TAURI_EXE, TOMOAI_NATIVE_EXE, TOMOAI_DESKTOP_PROOF (fresh path).
Requires Python Playwright and installed WebView2. No fake Tauri IPC or kernel.
"""
import base64, hashlib, json, os, re, socket, struct, subprocess, tempfile, threading, time, urllib.request, zlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from playwright.sync_api import sync_playwright, expect

proof = Path(os.environ["TOMOAI_DESKTOP_PROOF"]).resolve()
proof.mkdir(parents=True, exist_ok=False)
native = Path(os.environ["TOMOAI_NATIVE_EXE"]).resolve(strict=True)
exe = Path(os.environ["TOMOAI_TAURI_EXE"]).resolve(strict=True)
curl = Path(os.environ.get("TOMOAI_CURL_EXE",r"C:\Windows\System32\curl.exe")).resolve(strict=True)
def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()
def chunk(kind,body): return struct.pack(">I",len(body))+kind+body+struct.pack(">I",zlib.crc32(kind+body))
image=proof/"synthetic-diagram.png"
image.write_bytes(b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",16,16,8,2,0,0,0))+chunk(b"IDAT",zlib.compress((b"\x00"+bytes([180])*48)*16))+chunk(b"IEND",b""))
def part(key,origin,size):
    return {"key":key,"role":"other","material":"wood","rect":{"origin_mm":origin,"size_mm":size},"repeats":[],"basis":"explicit_concept_assumption","photo_region_note":"Generic concept only."}
def decision():
    plan={"schema":"tomoai.component-layout/1","destination":"new_isolated_checkpoint","units":"mm","building_key":"frame","evidence":{"kind":"explicit_concept"},"materials":[{"key":"wood","rgb":[150,110,80]}],"prototypes":[{"key":"frame","extent_mm":[3000,500,1000],"parts":[part("panel",[0,0,0],[1000,500,1000]),part("post",[2000,0,0],[500,500,1000])],"protected_voids":[]}],"instances":[{"key":"assembly","prototype":"frame","group":"frame","origin_mm":[0,0,0]}]}
    return {"type":"call","tool":"component_layout","arguments":plan,"finish_if_prepared":True}
professional=os.getenv("TOMOAI_PROFESSIONAL")=="1"
GOAL="Model an editable generic concept assembly with two separate rectangular panel and post components from the supplied image; keep the post while refining the panel. This is an adjustable concept, not an as-built survey."
FEEDBACK="Narrow the panel from 1000 mm to 750 mm; retain the post and other geometry."
if professional and os.getenv("TOMOAI_DWG_ARCHITECTURE")!="1":
    previous_ref=Path(os.environ["TOMOAI_PROFESSIONAL_REFERENCE"]).resolve(strict=True)
    image.write_bytes(previous_ref.read_bytes())
    assert sha(image)==sha(previous_ref)
drawing_kind=os.getenv("TOMOAI_DRAWING_KIND","")
dwg_architecture=os.getenv("TOMOAI_DWG_ARCHITECTURE")=="1"
assert not dwg_architecture or drawing_kind=="dwg"
assert drawing_kind in ("","pdf","dwg","dxf") and (not (drawing_kind and professional) or dwg_architecture)
professional_dwg=professional and dwg_architecture
progressive_floor=os.getenv("TOMOAI_PROGRESSIVE_FLOOR")=="1"
assert not progressive_floor or professional_dwg
if progressive_floor:GOAL="\u5e2e\u6211\u5efa\u6a21"
attachment=Path(os.environ["TOMOAI_DRAWING_SOURCE"]).resolve(strict=True) if drawing_kind else image
source_pin=sha(attachment)
requests=[]
professional_original=None
professional_review_images=None
professional_source_images=None
def professional_decision(body,content,port):
    global professional_original,professional_review_images,professional_source_images
    turn=len(requests);stage=turn-int(professional_dwg);assert stage<4
    model=body["model"]
    assert model==("fixture" if stage in (-1,0,2) else "supervisor-fixture")
    assert port==(server.server_port if stage in (-1,0,2) else review_server.server_port)
    assert isinstance(content,list)
    frame=json.loads(next(c["text"] for c in content if c.get("text","").startswith("{")))
    imgs=[c["image_url"]["url"] for c in content if c.get("type")=="image_url"]
    if professional_dwg:
        assert base64.b64encode(attachment.read_bytes()).decode() not in json.dumps(content)
        assert all(str(path).replace("\\","\\\\") not in json.dumps(content,ensure_ascii=False) for path in (attachment,runtime))
        if stage==-1:
            assert body["max_tokens"]==32768
            source=frame["cad_drawing"]
            assert source["source_units"]=="Unitless" and source["model_scale_assumption_required"] is True
            assert len(imgs)==len(source["images"]) and 1<=len(imgs)<=5
            assert frame["original"]==GOAL and not any(v.get("tool")=="public_research" for v in frame["offers"])
            professional_source_images=imgs
            requests.append({"model":model,"stage":turn+1,"images":len(imgs),"stream":body.get("stream"),"requested_output":body["max_tokens"]})
            return {"type":"call","tool":"cad_region","arguments":{"kind":"annotations","region_xy":source["presentation_bounds_xy"],"limit":8},"finish_if_prepared":False}
        assert imgs[:len(professional_source_images)]==professional_source_images
    else:
        assert base64.b64decode(imgs[0].split(",",1)[1])==image.read_bytes()
    assert 0<body["max_tokens"]<=32768
    if stage==0:
        assert len(imgs)==(len(professional_source_images) if professional_dwg else 1) and frame["original"]==GOAL and any(v["tool"]=="component_layout" for v in frame["offers"])
        if professional_dwg:assert any(o["status"]=="cad_region_observed" and o["result"]["kind"]=="annotations" for o in frame["observations"])
        result=decision();result["arguments"]["building_key"]="generic-frame"
        for part_row in result["arguments"]["prototypes"][0]["parts"]:part_row["photo_region_note"]="Synthetic local reference; adjustable dimensions."
    else:
        run_dir=next((runtime/"runs").iterdir())/"professional"
        old=run_dir/"round-01/native/document/master.checkpoint.json"
        if stage==1:
            assert len(imgs)==(len(professional_source_images)+1 if professional_dwg else 2) and frame["original_task"]==GOAL and "tools" not in body and "offers" not in frame
            professional_original=old.read_bytes();professional_review_images=imgs
            before=json.loads(professional_original);assert before["revision"]==8 and frame["current_revision"]==8
            preview=run_dir/"round-01/preview/preview.png";assert base64.b64decode(imgs[-1].split(",",1)[1])==preview.read_bytes()
            result={"decision":"revise","deviations":["Panel is wider than the desired concept."],"local_corrections":[FEEDBACK],"user_question":None}
        elif stage==2:
            assert imgs==professional_review_images and FEEDBACK in json.dumps(frame) and GOAL in json.dumps(frame)
            panel=next(g for g in frame["grouped_members"] if g["prototype"]=="frame" and g["part"]=="panel");assert len(panel["members"])==1
            result={"type":"revise_grouped_members","targets":[{"prototype":"frame","part":"panel","repeat_indices":[0],"replacements":[{"key":"narrow","origin_mm":[0,0,0],"size_mm":[750,500,1000]}]}]}
        else:
            assert len(imgs)==len(professional_review_images) and imgs[:-1]==professional_review_images[:-1] and imgs[-1]!=professional_review_images[-1] and frame["current_revision"]==9 and frame["original_task"]==GOAL and "tools" not in body
            assert old.read_bytes()==professional_original
            before=json.loads(professional_original);after=json.loads((run_dir/"round-02/native/successor.checkpoint.json").read_bytes());assert after["revision"]==9 and after["edits"][:-1]==before["edits"]
            prev=before["edits"][-1]["document"];next_doc=after["edits"][-1]["document"]
            assert len(prev["objects"])==len(next_doc["objects"])==2 and sum(x in next_doc["objects"] for x in prev["objects"])==1
            for field in ("instances","groups","materials","layers"):assert prev[field]==next_doc[field]
            assert json.loads((run_dir/"round-02/native/result.json").read_bytes())["single_undo"] is True
            result={"decision":"accept","deviations":[],"local_corrections":[],"user_question":None}
    requests.append({"model":model,"stage":turn+1,"images":len(imgs),"stream":body.get("stream"),"requested_output":body["max_tokens"]})
    return result
# Actual local two-floor protocol fixture from TOMOAI's progressive DWG proof.
# Hold review responses until the product UI has inspected each real stage PNG.
floor_review_seen=[threading.Event(),threading.Event()]
def floor_layout(group,z):
    def row(key,role,origin,size):return {"key":key,"role":role,"material":"white","rect":{"origin_mm":origin,"size_mm":size},"repeats":[],"basis":"explicit_concept_assumption","photo_region_note":"Synthetic nominal repeated floor geometry, not surveyed"}
    proto=f"{group}-bay"
    return {"schema":"tomoai.component-layout/1","destination":"new_isolated_checkpoint","units":"mm","building_key":f"public-{group}","evidence":{"kind":"explicit_concept"},"materials":[{"key":"white","rgb":[220,220,220]}],"prototypes":[{"key":proto,"extent_mm":[2000,1200,3000],"parts":[row("slab","floor",[0,0,0],[2000,1200,100]),row("left","wall",[0,0,100],[100,1200,2900]),row("right","wall",[1900,0,100],[100,1200,2900])],"protected_voids":[{"origin_mm":[100,0,100],"size_mm":[1800,1200,2900]}]}],"instances":[{"key":f"{group}-west","prototype":proto,"group":group,"origin_mm":[0,0,z]},{"key":f"{group}-east","prototype":proto,"group":group,"origin_mm":[2000,0,z]}]}

def progressive_decision(body,content,port):
    turn=len(requests);assert turn<6
    is_review=turn in (3,5)
    assert body["model"]==("supervisor-fixture" if is_review else "fixture")
    assert port==(review_server.server_port if is_review else server.server_port)
    assert isinstance(content,list)
    assert base64.b64encode(attachment.read_bytes()).decode() not in json.dumps(content)
    assert all(str(path).replace("\\","\\\\") not in json.dumps(content,ensure_ascii=False) for path in (attachment,runtime))
    frame=json.loads(next(c["text"] for c in content if c.get("text","").startswith("{")))
    imgs=[c["image_url"]["url"] for c in content if c.get("type")=="image_url"]
    assert imgs and 0<body["max_tokens"]<=32768
    if is_review:
        floor=0 if turn==3 else 1
        summary=frame["current_document_summary"]
        assert frame["original_task"]==GOAL and summary["occurrence_count"]==(floor+1)*6
        assert summary["floor_stage_scope"]["current_level_id"]==("ground" if floor==0 else "upper")
        assert len(summary["floor_stage_scope"]["pending_levels"])==1-floor
        run_dir=next((runtime/"runs").iterdir())/"professional"
        stage=run_dir/f"floor-{floor+1:02d}/round-01/floor-accumulation/preview/preview.png"
        assert base64.b64decode(imgs[-1].split(",",1)[1])==stage.read_bytes()
        requests.append({"model":body["model"],"turn":turn+1,"images":len(imgs),"requested_output":body["max_tokens"],"actual_native_preview_sha256":sha(stage)})
        assert floor_review_seen[floor].wait(180),"UI did not inspect actual stage before review"
        return {"decision":"accept","deviations":[],"local_corrections":[],"user_question":None}
    assert frame["original"]==GOAL and frame["cad_drawing"]["source_sha256"]==source_pin
    if turn==0:
        assert all(o["tool"]=="cad_region" for o in frame["offers"])
        chosen={"type":"call","tool":"cad_region","arguments":{"kind":"geometry","region_xy":frame["cad_drawing"]["presentation_bounds_xy"],"limit":8}}
    elif turn==1:
        observed=next(o for o in frame["observations"] if o["status"]=="cad_region_observed" and o["result"]["kind"]=="geometry")
        idx,line=next((idx,row) for idx,row in enumerate(observed["result"]["rows"]) if row["row"]["curve"]["kind"]=="line")
        point=line["row"]["curve"]["start"]
        reference={"kind":"cad_region","receipt_id":observed["receipt_id"],"row_index":idx+1}
        levels=[{"level_id":lid,"elevation_mm":z,"elevation_basis":"adjustable_assumption","plan_reference":{"kind":"initial_image","image_index":1},"group":group,"registration":{"anchor_id":"same-observed-line-point","source_anchor_xy":point[:2],"world_anchor_xy_mm":[0,0],"rotation_degrees":0,"mm_per_source_unit":1,"basis":"source_referenced","references":[reference]}} for lid,z,group in (("ground",0,"floor-a"),("upper",3000,"floor-b"))]
        chosen={"type":"level_schedule","subject":"building","subject_references":[{"kind":"initial_image","image_index":1}],"levels":levels}
    else:
        group,z=("floor-a",0) if turn==2 else ("floor-b",3000)
        scope=frame["floor_stage_context"]
        assert scope["group"]==group and scope["elevation_mm"]==z
        assert len(scope["previous_stage_summary"]["accepted_groups"])==(0 if turn==2 else 1)
        chosen={"type":"call","tool":"component_layout","arguments":floor_layout(group,z),"finish_if_prepared":True}
    requests.append({"model":body["model"],"turn":turn+1,"images":len(imgs),"requested_output":body["max_tokens"]})
    return chosen

class Fixture(BaseHTTPRequestHandler):
    def log_message(self,*_): pass
    def do_POST(self):
        body=json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        model=body["model"]
        assert model in (("fixture","supervisor-fixture") if professional else ("fixture",))
        content=body["messages"][1]["content"]
        if progressive_floor:
            chosen=progressive_decision(body,content,self.server.server_port)
        elif professional:
            chosen=professional_decision(body,content,self.server.server_port)
        elif dwg_architecture:
            assert isinstance(content,list)
            assert all(str(path).replace("\\","\\\\") not in json.dumps(content,ensure_ascii=False) for path in (attachment,runtime)) and base64.b64encode(attachment.read_bytes()).decode() not in json.dumps(content)
            frame=json.loads(content[0]["text"])
            source=frame["cad_drawing"]
            assert frame["original"]=="\u5e2e\u6211\u5efa\u6a21" and source["source_units"]=="Unitless" and source["model_scale_assumption_required"] is True
            assert source["admitted_exact_rows"]==2 and source["omitted_exact_rows"]==4 and source["presentation"]["decoded_annotation_count"]==1
            images=[c["image_url"]["url"] for c in content if c.get("type")=="image_url"]
            turn=len(requests);assert turn<4 and len(images)==len(source["images"])+int(turn>0)
            assert not any(v.get("tool")=="public_research" for v in frame["offers"])
            if turn>0:
                current=next((runtime/"runs").iterdir())/"cad-architecture/projections"
                image=next(p for p in [current/"query-001.transport.png",current/"query-001.png"] if p.exists())
                assert base64.b64decode(images[-1].split(",",1)[1])==image.read_bytes()
            region=source["presentation_bounds_xy"].copy()
            if turn==0:region[2]=(region[0]+region[2])/2
            if turn<3:
                if turn==2:
                    observed=next(o for o in frame["observations"] if o["status"]=="cad_region_observed" and o["result"]["kind"]=="annotations")
                    assert observed["result"]["returned"]==1
                chosen={"type":"call","tool":"cad_region","arguments":{"kind":["visual","annotations","geometry"][turn],"region_xy":region,"limit":8}}
            else:
                observed=next(o for o in frame["observations"] if o["status"]=="cad_region_observed" and o["result"]["kind"]=="geometry")
                assert observed["result"]["returned"]==2
                def component(key,role,origin,size):return {"key":key,"role":role,"material":"stone","rect":{"origin_mm":origin,"size_mm":size},"repeats":[],"basis":"explicit_concept_assumption","photo_region_note":"Generic fixture concept, nominal scale not measured."}
                layout={"schema":"tomoai.component-layout/1","destination":"new_isolated_checkpoint","units":"mm","building_key":"generic-room","evidence":{"kind":"explicit_concept"},"materials":[{"key":"stone","rgb":[170,160,150]}],"prototypes":[{"key":"room","extent_mm":[4000,3000,3000],"parts":[component("deck","floor",[0,0,0],[4000,3000,250]),component("west","wall",[0,0,250],[250,3000,2500]),component("east","wall",[3750,0,250],[250,3000,2500]),component("roof","roof",[0,0,2750],[4000,3000,250])],"protected_voids":[]}],"instances":[{"key":"room-1","prototype":"room","group":"room","origin_mm":[0,0,0]}]}
                chosen={"type":"call","tool":"component_layout","arguments":layout,"finish_if_prepared":True}
            requests.append({"model":model,"drawing":"dwg-architecture-fixture","turn":turn+1,"images":len(images),"stream":body.get("stream")})
        elif drawing_kind:
            assert isinstance(content,str)
            assert str(attachment) not in content and "data:application/" not in content and base64.b64encode(attachment.read_bytes()).decode() not in content
            frame=json.loads(content)
            if drawing_kind=="pdf":
                assert frame["offers"][0]["tool"]=="local_pdf_drawing"
                if not requests:
                    chosen={"type":"call","tool":"local_pdf_drawing","arguments":{"operation":"inspect","offset":0,"limit":8}}
                else:
                    observed=frame["observations"][0]
                    assert observed["line_count"]==4
                    chosen={"type":"call","tool":"local_pdf_drawing","arguments":{"operation":"prepare_lines","line_ids":[row["id"] for row in observed["lines"]],"scale_denominator":frame["host_declared_scale_denominator"]}}
            elif drawing_kind=="dxf":
                assert frame["schema"]=="tomoai.local-dxf-agent-turn/1"
                observed=frame["cad_observation"]
                assert observed["source_insunits"]==0 and observed["resolved_units"]=="Millimeters" and observed["coordinates_in_metres"] is True and observed["admitted_native_curves"]==6
                line=next(row for row in observed["rows"] if row["source_reference"]=="3:0")
                circle=next(row for row in observed["rows"] if row["curve"]["kind"]=="circle")
                assert line["occurrence_path"]==[1,2] and circle["curve"]["radius"]==2.0
                chosen={"type":"tool_call","tool":"tomoai_prepare_dxf_reference_edit","arguments":{"handles":[line["source_reference"],circle["source_reference"]],"extrude":{"handle":circle["source_reference"],"height_mm":1000}}}
            else:
                assert frame["schema"]=="tomoai.local-dwg-agent-turn/1"
                observed=frame["cad_observation"]
                assert observed["source_units"]=="Unitless" and observed["resolved_units"]=="Millimeters"
                assert observed["unsupported_or_display_only_rows"]==4
                rows=[row for row in observed["rows"] if row["curve"] is not None]
                assert len(rows)==2
                circle=next(row for row in rows if row["kind"]=="circle")
                chosen={"type":"tool_call","tool":"tomoai_prepare_dwg_reference_edit","arguments":{"handles":[row["source_handle_hex"] for row in rows],"extrude":{"handle":circle["source_handle_hex"],"height_mm":1000}}}
            requests.append({"model":"fixture","drawing":drawing_kind,"stream":body.get("stream")})
        else:
            assert isinstance(content,list)
            imgs=[c for c in content if c.get("type")=="image_url"]
            assert len(imgs)==1
            assert base64.b64decode(imgs[0]["image_url"]["url"].split(",",1)[1])==image.read_bytes()
            requests.append({"model":"fixture","images":1,"stream":body.get("stream")})
            chosen=decision()
        content=json.dumps(chosen,separators=(",",":"))
        usage={"prompt_tokens":100,"completion_tokens":30,"total_tokens":130}
        if body.get("stream"):
            a={"object":"chat.completion.chunk","id":"desktop-fixture","model":model,"choices":[{"index":0,"delta":{"content":content},"finish_reason":"stop"}]}
            b={"object":"chat.completion.chunk","id":"desktop-fixture","model":model,"choices":[],"usage":usage}
            raw=("data: "+json.dumps(a)+"\n\ndata: "+json.dumps(b)+"\n\ndata: [DONE]\n\n").encode()
            mime="text/event-stream"
        else:
            raw=json.dumps({"object":"chat.completion","id":"desktop-fixture","model":model,"choices":[{"index":0,"message":{"role":"assistant","content":content},"finish_reason":"stop"}],"usage":usage}).encode()
            mime="application/json"
        self.send_response(200);self.send_header("Content-Type",mime);self.send_header("Content-Length",str(len(raw)));self.end_headers();self.wfile.write(raw)
server=ThreadingHTTPServer(("127.0.0.1",0),Fixture)
threading.Thread(target=server.serve_forever,daemon=True).start()
review_server=ThreadingHTTPServer(("127.0.0.1",0),Fixture) if professional else None
if review_server:threading.Thread(target=review_server.serve_forever,daemon=True).start()
appdata=Path(tempfile.mkdtemp(prefix="tomoai-ui-smoke-")).resolve()
(proof/"isolated-appdata-path.txt").write_text(str(appdata),encoding="utf-8")
runtime=appdata/"tomoai"
runtime.mkdir(parents=True)
install={"schema":"tomoai.desktop-install/1","native":str(native),"nativeSha256":sha(native),"curl":str(curl),"curlSha256":sha(curl),"builderProvider":f"local:{server.server_port}","builderModel":"fixture"}
if review_server:install.update(supervisorProvider=f"local:{review_server.server_port}",supervisorModel="supervisor-fixture",supervisorVisionDocumentation=None)
if drawing_kind=="pdf":
    for field,var in [("pdfInfo","TOMOAI_PDFINFO"),("pdfCairo","TOMOAI_PDFCAIRO"),("pdfText","TOMOAI_PDFTEXT")]:
        tool=Path(os.environ[var]).resolve(strict=True);install[field]=str(tool);install[field+"Sha256"]=sha(tool)
(runtime/"runtime.json").write_text(json.dumps(install),encoding="utf-8")
with socket.socket() as s:
    s.bind(("127.0.0.1",0));port=s.getsockname()[1]
env=dict(os.environ)
for key in tuple(env):
    if key.endswith("_API_KEY"): env.pop(key)
webview=appdata/"webview"
webview.mkdir()
env.update(TOMOAI_DESKTOP_TEST_APPDATA=str(appdata),TOMOAI_DESKTOP_TEST_CDP_PORT=str(port),WEBVIEW2_USER_DATA_FOLDER=str(webview),WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=f"--remote-debugging-port={port} --remote-debugging-address=127.0.0.1")
app=subprocess.Popen([str(exe)],env=env,cwd=str(exe.parent))
try:
    if os.getenv("TOMOAI_MANUAL_UI")=="1":
        print(f"Actual isolated Tauri app PID={app.pid}, config={runtime}, fixture_port={server.server_port}",flush=True)
        deadline=time.monotonic()+600
        while app.poll() is None and time.monotonic()<deadline and not (proof/"finish.txt").exists():
            (proof/"localhost-requests.json").write_text(json.dumps(requests),encoding="utf-8")
            time.sleep(.5)
        (proof/"localhost-requests.json").write_text(json.dumps(requests),encoding="utf-8")
        print("Manual actual app smoke terminal; requests:",len(requests),flush=True)
        raise SystemExit(0)
    endpoint=f"http://127.0.0.1:{port}"
    for _ in range(120):
        try:
            with urllib.request.urlopen(endpoint+"/json/version",timeout=1): break
        except OSError:
            if app.poll() is not None: raise RuntimeError("Tauri exited")
            time.sleep(.5)
    else: raise RuntimeError("No isolated WebView2 debugging endpoint")
    if os.name == "nt":
        listening=[]
        for row in subprocess.check_output(["netstat.exe","-ano","-p","TCP"],text=True,errors="replace").splitlines():
            fields=row.split()
            if len(fields)==5 and fields[0]=="TCP" and fields[1].endswith(f":{port}") and fields[2].endswith(":0"):
                listening.append(fields[1])
        assert listening and all(addr in (f"127.0.0.1:{port}",f"[::1]:{port}") for addr in listening),listening
    with sync_playwright() as p:
        browser=p.chromium.connect_over_cdp(endpoint)
        context=browser.contexts[0]
        page=context.pages[0]
        page.locator("[data-panel=TomoAI]").wait_for(timeout=60000)
        # Observe genuine IPC without replacing the implementation or logging source bytes.
        page.evaluate("""()=>{const t=window.__TAURI_INTERNALS__,send=t.invoke.bind(t);window.__tomoProof=[];
          t.invoke=async (command,args,options)=>{let reply;try{reply=await send(command,args,options)}catch(error){if(command.startsWith("tomoai_desktop_"))window.__tomoProof.push({command,rejected:String(error).slice(0,300)});throw error}
          if(command==='kernel_session_command_v2'){try{const req=JSON.parse(args.request),r=JSON.parse(reply);if(req.op==='read'||req.op==='execute')window.__tomoProof.push({command,op:req.op,type:req.command?.type,documentId:req.documentId,revision:r.revision,ok:r.ok,views:r.result?.views?.length,graphObjects:r.result?.documentGraph?.objects?.length,graphDefs:r.result?.documentGraph?.definitions?.length,undoDepth:r.result?.undoDepth,redoDepth:r.result?.redoDepth});}catch{}}
          if(command==='tomoai_desktop_apply')window.__tomoProof.push({command,revision:reply.nativeRevision,state:reply.state,documentId:reply.documentId});
          return reply;};}""")
        page.evaluate("""()=>{window.__tomoActualIds=[];const original=crypto.randomUUID.bind(crypto);Object.defineProperty(crypto,'randomUUID',{configurable:true,value:()=>{const id=original();window.__tomoActualIds.push(id);return id;}})}""")
        rail=page.locator("[data-panel=TomoAI]")
        rail.click()
        panel=page.locator("section.native-tomoai:visible")
        prompt="Read the selected DXF, import the reference line and circle, then extrude the circle by 1 m." if drawing_kind=="dxf" else "Read the selected DWG, import the reference line and circle, then extrude the circle by 1 m." if drawing_kind=="dwg" else "Read the selected PDF drawing and import editable reference lines at the nominal scale." if drawing_kind else "Create an editable generic concept assembly with two separate panel and post components from the supplied image."
        if dwg_architecture:prompt="\u5e2e\u6211\u5efa\u6a21"
        if professional:
            prompt=GOAL
            pro=panel.get_by_role("button",name=re.compile("^(Professional|专业)$"));expect(pro).to_be_enabled(timeout=30000);pro.click()
            panel.locator("summary").filter(has_text=re.compile("Advanced settings|高级设置")).click()
            panel.get_by_role("spinbutton",name="totalTokens").fill("2000000" if professional_dwg else "80000");panel.get_by_role("spinbutton",name="timeSeconds").fill("10800" if professional_dwg else "600");panel.get_by_role("spinbutton",name="iterations").fill("16" if professional_dwg else "2")
            if professional_dwg:panel.get_by_role("spinbutton",name="maxOutputTokens").fill("500000")
        panel.locator("textarea").fill(prompt)
        expect(panel.get_by_role("button",name=re.compile("Attach file|添加附件"))).to_be_enabled(timeout=30000)
        panel.locator("input[type=file]").evaluate("el=>el.addEventListener('change',()=>{const files=[...el.files];window.__tomoProof.push({event:'file-change',files:files.map(f=>({name:f.name,size:f.size}))});for(const f of files)f.arrayBuffer().then(b=>window.__tomoProof.push({event:'file-read',bytes:b.byteLength}),e=>window.__tomoProof.push({event:'file-read-error',name:e.name}))},{capture:true})")
        panel.locator("input[type=file]").set_input_files(str(attachment))
        try:
            expect(panel.get_by_text(attachment.name,exact=False)).to_be_visible(timeout=30000)
        except AssertionError:
            page.screenshot(path=str(proof/"attachment-preflight.png"))
            (proof/"attachment-preflight.json").write_text(json.dumps({"visible":panel.inner_text(),"ipc":page.evaluate("window.__tomoProof")},ensure_ascii=False),encoding="utf-8")
            if os.getenv("TOMOAI_ALLOW_DOM_DROP")!="1" or list((runtime/"attachments").iterdir()): raise
            # Genuine UI drop handler with exact locally authorized synthetic bytes;
            # does not call, replace, or manufacture any native IPC response.
            panel.evaluate("(el,arg)=>{const data=Uint8Array.from(atob(arg.base64),c=>c.charCodeAt(0));const dt=new DataTransfer();dt.items.add(new File([data],arg.name));el.dispatchEvent(new DragEvent('drop',{bubbles:true,cancelable:true,dataTransfer:dt}));}",{"base64":base64.b64encode(attachment.read_bytes()).decode(),"name":attachment.name})
            expect(panel.get_by_text(attachment.name,exact=False)).to_be_visible(timeout=30000)
        if drawing_kind=="pdf":
            expect(panel.get_by_role("spinbutton",name=re.compile("PDF page|PDF 页码"))).to_have_value("1",timeout=30000)
            panel.get_by_role("spinbutton",name=re.compile("Nominal scale denominator|名义比例尺分母")).fill("100")
        if drawing_kind in ("dwg","dxf"):
            expect(panel.get_by_text("Unitless",exact=False)).to_be_visible(timeout=30000)
            if drawing_kind=="dxf":expect(panel.get_by_text(re.compile("Reviewed native curve fragments|已审查原生曲线片段"))).to_have_count(0)
            if dwg_architecture:
                panel.get_by_role("checkbox",name=re.compile("Build architectural concept from DWG|根据 DWG 生成建筑概念模型")).check()
                expect(panel.get_by_role("combobox",name=re.compile("Nominal drawing units|名义图纸单位"))).to_have_value("")
            else:panel.get_by_role("combobox",name=re.compile("Intended drawing units|图纸实际单位")).select_option("mm")
        panel.locator("summary").filter(has_text=re.compile("Model and source permissions|模型与资料权限")).click()
        boxes=panel.locator("fieldset input[type=checkbox]")
        panel.get_by_role("checkbox",name=re.compile("Send prompt to configured model|将请求发送给已配置模型")).check()
        if drawing_kind and not dwg_architecture:panel.get_by_role("checkbox",name=re.compile("Send derived drawing text and coordinates|发送图纸派生文字及坐标")).check()
        elif not drawing_kind:panel.get_by_role("checkbox",name=re.compile("Send selected reference images|发送所选参考图片")).check()
        if professional:
            review_consent=panel.locator("fieldset label").filter(has_text=re.compile("supervisor|监督",re.I)).locator("input[type=checkbox]")
            try:review_consent.check()
            except Exception:
                page.screenshot(path=str(proof/"professional-consent-preflight.png"))
                (proof/"professional-consent-preflight.json").write_text(json.dumps({"visible":panel.inner_text(),"labels":panel.locator("fieldset label").all_inner_texts()},ensure_ascii=False),encoding="utf-8")
                raise
        send=panel.get_by_role("button",name=re.compile("^(Send|发送)$"))
        expect(send).to_be_enabled(timeout=30000)
        send.click()
        # Panel closure + profile switch don't cancel the actual host run.
        rail.click();page.locator(".viewport-profile-switch select").select_option("sketchup")
        page.locator(".tomo-su-tray__section > summary",has_text="TOMOAI").click()
        expect(panel).to_be_visible()
        expect(panel.locator(".native-tomoai__messages").get_by_text(prompt,exact=False)).to_be_visible()
        if progressive_floor:
            for floor,lid in enumerate(("ground","upper")):
                progress=panel.get_by_role("region",name=re.compile("Progressive floor modeling|逐层建模进度"))
                expect(progress.get_by_text(re.compile(f"(Current floor|当前楼层) {floor+1}/2"))).to_be_visible(timeout=420000)
                stage=progress.get_by_role("button",name=re.compile(f"(Inspect cumulative native preview|查看累计原生预览).*{lid}"))
                expect(stage).to_be_enabled(timeout=420000);stage.click()
                actual=progress.locator("img");expect(actual).to_be_visible(timeout=60000)
                data=base64.b64decode(actual.get_attribute("src").split(",",1)[1]);run_dir=next((runtime/"runs").iterdir())/"professional";native_stage=run_dir/f"floor-{floor+1:02d}/round-01/floor-accumulation/preview/preview.png";assert hashlib.sha256(data).hexdigest()==sha(native_stage)
                assert panel.get_by_role("button",name=re.compile("^(Apply|应用)$")).count()==0
                page.screenshot(path=str(proof/f"floor-{floor+1}-review-readonly.png"))
                floor_review_seen[floor].set()
        preview=panel.get_by_role("button",name=re.compile("^(Preview|预览|Draft render|草案渲染)$"))
        expect(preview).to_be_enabled(timeout=420000 if professional_dwg else 240000);preview.click()
        if drawing_kind=="dxf":
            expect(panel.get_by_text(re.compile("DXF selected references and native solid|DXF 所选参考及原生实体"))).to_be_visible(timeout=30000)
            expect(panel.get_by_text(re.compile("Unselected native curves|未选择的原生曲线"))).to_be_visible(timeout=30000)
        if dwg_architecture:expect(panel.get_by_text(re.compile("DWG editable architectural concept|DWG 可编辑建筑概念模型"))).to_be_visible(timeout=30000)
        if not drawing_kind or dwg_architecture: expect(panel.locator("img")).to_be_visible(timeout=60000)
        if drawing_kind or os.getenv("TOMOAI_EXPECT_VIEWPORT")=="1":
            expect(panel.get_by_text(re.compile("Native viewport preview drawn|原生视口预览已绘制"))).to_be_visible(timeout=60000)
            assert not any(r.get("command")=="tomoai_desktop_apply" for r in page.evaluate("window.__tomoProof"))
            if professional:
                expect(page.locator(".vp-empty")).to_have_count(0)
                expect(page.locator(".vp-stats span").first).to_contain_text("0 objects")
            page.screenshot(path=str(proof/"native-viewport-before-apply.png"))
        # Independent native read-only proof from actual random document ID returned by app owner.
        # No ID, model result, revision or geometry is fabricated or written by this observer.
        def native_read(doc_id,revision):
            return page.evaluate("""async ({doc_id,revision})=>{try{const r=await window.__TAURI_INTERNALS__.invoke('kernel_session_command_v2',{request:JSON.stringify({protocolVersion:2,documentId:doc_id,op:'read',expectedRevision:revision,chordTolerance:.001})});const v=typeof r==='string'?JSON.parse(r):r;return {ok:v.ok,revision:v.revision,documentId:v.documentId,views:v.result?.views?.length,graphObjects:v.result?.documentGraph?.objects?.length,graphDefs:v.result?.documentGraph?.definitions?.length,undoDepth:v.result?.undoDepth,redoDepth:v.result?.redoDepth}}catch{return {ok:false}}}""",{"doc_id":doc_id,"revision":revision})
        ids=page.evaluate("window.__tomoActualIds")
        actual=[native_read(doc_id,0) for doc_id in ids]
        before=[r for r in actual if r.get("ok") and r.get("revision")==0]
        assert len(before)==1 and before[0].get("undoDepth")==0,actual
        doc_id=before[0]["documentId"];records=[before[0]]
        apply=panel.get_by_role("button",name=re.compile("^(Apply|应用)$"))
        expect(apply).to_be_enabled(timeout=60000);apply.click()
        expect(panel.get_by_text(re.compile("Native append published")).first).to_be_visible(timeout=60000)
        if progressive_floor:expect(panel.get_by_text(re.compile("All planned floors accepted|已完成全部计划楼层"))).to_be_visible(timeout=30000)
        if professional:
            expect(page.locator(".vp-empty")).to_have_count(0)
            expect(page.locator(".vp-stats span").first).to_contain_text("4 objects" if progressive_floor else "1 objects")
            focus=page.get_by_role("button",name=re.compile("Zoom.*Extents|显示全部")).first
            if focus.count() and focus.is_enabled():focus.click();time.sleep(1)
        page.screenshot(path=str(proof/"after-apply.png"))
        run_id=next((runtime/"runs").iterdir()).name
        status=page.evaluate("async id=>window.__TAURI_INTERNALS__.invoke('tomoai_desktop_status',{id})",run_id)
        assert status["state"]=="completed" and status["nativeRevision"]==1,status
        after=native_read(doc_id,1);records.append(after)
        (proof/"actual-native-read-summary.json").write_text(json.dumps(records,indent=2),encoding="utf-8")
        assert after.get("ok") and after.get("revision")==1 and after.get("undoDepth")==1,after
        expected=6 if progressive_floor else 2 if professional else 4 if drawing_kind=="pdf" or dwg_architecture else 3 if drawing_kind in ("dwg","dxf") else 2
        assert (after.get("graphObjects") or 0)>=expected or (after.get("views") or 0)>=expected,after
        page.locator(".viewport-profile-switch select").select_option("rhino")
        command=page.locator(".command-bar__input")
        def command_action(name):
            command.click();command.press_sequentially(name);expect(command).to_have_value(re.compile(name,re.IGNORECASE));command.press("Enter")
        def wait_native(revision):
            for _ in range(60):
                current=native_read(doc_id,revision)
                if current.get("ok") and current.get("revision")==revision:return current
                time.sleep(.5)
            raise RuntimeError(f"Native read revision {revision} unavailable")
        command_action("Undo")
        undo=wait_native(2);records.append(undo)
        assert undo.get("undoDepth")==0 and undo.get("redoDepth")==1,undo
        if professional:
            expect(page.locator(".vp-empty")).to_be_visible()
            expect(page.locator(".vp-stats span").first).to_contain_text("0 objects")
        page.screenshot(path=str(proof/"after-undo.png"))
        (proof/"actual-native-read-summary.json").write_text(json.dumps(records,indent=2),encoding="utf-8")
        if progressive_floor:
            assert len(requests)==6,requests
            complete=json.loads((runtime/"runs"/run_id/"professional"/"complete.json").read_bytes())
            assert complete["supervisor_accepted"] is True and complete["reported_tokens"]==780 and complete["progressive_floor_workflow"]["completed"] is True
            assert len(complete["progressive_floor_workflow"]["accepted_floors"])==2 and sha(attachment)==source_pin
            print("Actual progressive DWG GUI: two native stage previews inspected before independent review, final Apply and Undo; zero remote.",flush=True)
        elif professional:
            assert len(requests)==(5 if professional_dwg else 4),requests
            complete=json.loads((runtime/"runs"/run_id/"professional"/"complete.json").read_bytes())
            assert complete["supervisor_accepted"] is True and complete["latest_verified_native"]["revision"]==9 and complete["reported_tokens"]==(650 if professional_dwg else 520)
            if professional_dwg:assert sha(attachment)==source_pin and status["geometryKind"]=="dwg_architectural_concept"
            print("Actual Professional two localhost roles, isolated same-history revision8→9, final native Apply/Undo verified; zero remote.",flush=True)
        elif drawing_kind:
            assert len(requests)==(4 if dwg_architecture else 2 if drawing_kind=="pdf" else 1),requests
            if dwg_architecture:
                actual=json.loads((runtime/"runs"/run_id/"receipt.json").read_bytes())
                assert actual["state"]=="isolated_native_architectural_concept" and actual["actual_geometry_generated"] is True and actual["survey_verified"] is False
                assert actual["source_unchanged"] is True and actual["native_report"]["total_reported_tokens"]==520
            assert sha(attachment)==source_pin
            print("Actual local DWG architecture UI, native concept, viewport preview, Apply and Undo verified; no remote model." if dwg_architecture else "Actual local drawing UI, model-selected native references, viewport preview, Apply and Undo verified; no remote model.",flush=True)
        else:
            command_action("Redo");redo=wait_native(3);records.append(redo)
            assert redo.get("undoDepth")==1 and redo.get("redoDepth")==0,redo
            page.screenshot(path=str(proof/"after-redo.png"))
            rail.click();expect(panel).to_be_visible()
            panel.locator("textarea").fill("Create a second editable generic concept assembly from the supplied image.")
            expect(send).to_be_enabled(timeout=30000);send.click()
            expect(preview).to_be_enabled(timeout=420000 if professional_dwg else 240000);preview.click();expect(apply).to_be_enabled(timeout=60000)
            command_action("Undo");changed=wait_native(4);records.append(changed)
            expect(panel.get_by_text(re.compile("Project changed after this run started|运行开始后项目已变更"))).to_be_visible(timeout=30000)
            expect(apply).to_be_disabled()
            (proof/"actual-native-read-summary.json").write_text(json.dumps(records,indent=2),encoding="utf-8")
            assert len(requests)==2,requests
            print("Actual local loopback, Tauri native append, committed read, Undo/Redo read and source conflict verified; no remote model.",flush=True)
        browser.close()
finally:
    (proof/"localhost-requests.json").write_text(json.dumps(requests),encoding="utf-8")
    server.shutdown()
    if review_server:review_server.shutdown()
    if app.poll() is None:
        app.terminate()
        app.wait(timeout=30)
