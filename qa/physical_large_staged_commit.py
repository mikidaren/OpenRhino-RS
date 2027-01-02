"""Real 4096 mixed root stage, physical second station snapped to first, compact commit, atomic undo/redo and true cold browser reopen.
Use only the exact combined source after independent native capacity proof."""
import os,math,time,re,json,runpy,hashlib,gc
from pathlib import Path
from playwright.sync_api import sync_playwright,expect
H=Path(__file__).resolve().parents[1]/"apps/desktop/proofs"
server=runpy.run_path(str(H/"wave2-parity.py"))["server"]
out=Path(__file__).resolve().parent
expect_red=os.environ.get("GHOST_EXPECT")=="red"
receipt_name=os.environ.get("LARGE_RECEIPT","large-physical-preview.json")
OBS=r"""
window.events=[];window.packets=[];window.frames=new Map();
document.addEventListener('keydown',e=>events.push({key:e.key,trusted:e.isTrusted}),true);
let Orig=window.Worker;window.Worker=class extends Orig{constructor(url,opts){super(url,opts);if(!String(url).includes('kernelSessionV2.worker'))return;
 let pending=new Map(),post=this.postMessage.bind(this);this.postMessage=(msg,...rest)=>{if(typeof msg.input==='string'){
 let i=msg.input;let op=i.match(/"op":"([^"]+)"/)?.[1];let type=i.match(/"command":\{"type":"([^"]+)"/)?.[1];
 let packet={id:msg.id,op,type,post:performance.now(),inBytes:i.length};packets.push(packet);pending.set(msg.id,packet);
 if(type==='array_batch'){const r=JSON.parse(i);packet.request={revision:r.expectedRevision,receiptId:r.copyReceiptId,targetCount:r.command.targets.length,outputCount:r.command.outputs.length,displacements:r.command.pattern.world_displacements,targetIds:r.command.targets.map(x=>x.id),outputIds:r.command.outputs.map(x=>x.entity_id??x.instance_id)};}
 }return post(msg,...rest);};
 this.addEventListener('message',e=>{let p=pending.get(e.data?.id);if(p){p.received=performance.now();let o=e.data?.output;if(typeof o==='string'){p.outBytes=o.length;p.ok=o.slice(0,300).includes('"ok":true');
 if(p.type==='array_batch'&&p.ok){const r=JSON.parse(o);let c=r.result?.reply?.output?.change; p.reply={revision:r.revision,receipt:r.result?.copyReceipt,upserted:c?.upserted,hasTopology:!!c?.topology};}
 if(p.op==='read_display_index'&&p.ok){const r=JSON.parse(o);p.index={revision:r.revision,roots:r.result?.roots?.length,undoDepth:r.result?.undoDepth,redoDepth:r.result?.redoDepth,instances:r.result?.documentGraph?.instances?.length,groups:r.result?.documentGraph?.groups?.length};}}pending.delete(p.id);}});
}};
window.__THREE_DEVTOOLS__=new EventTarget();
window.__THREE_DEVTOOLS__.addEventListener('observe',e=>{const renderer=e.detail;if(!renderer.isWebGLRenderer)return;
 const render=renderer.render.bind(renderer);renderer.render=(scene,camera)=>{const result=render(scene,camera);
 if(renderer.getRenderTarget()===null&&scene.isScene&&renderer.domElement.closest('.viewport3d')){
   const vp={copy(v){Object.assign(this,{x:v.x,y:v.y,w:v.z,h:v.w});return this;}};renderer.getCurrentViewport(vp);
   frames.set(scene,{camera,canvas:renderer.domElement,vp});
 }return result;};});
window.world=p=>{
 const v=[...frames.values()].find(v=>v.canvas.isConnected);if(!v)return;
 const {camera,canvas,vp}=v,n=camera.position.clone().set(...p).project(camera),r=canvas.getBoundingClientRect();
 const x=r.left+(vp.x+(n.x+1)*vp.w/2)*r.width/canvas.width,y=r.bottom-(vp.y+(n.y+1)*vp.h/2)*r.height/canvas.height;
 return {x,y,visible:x>r.left+12&&x<r.right-12&&y>r.top+12&&y<r.bottom-12&&Math.abs(n.z)<1};
};
window.ghostRows=()=>[...frames].flatMap(([s,{canvas}])=>!canvas.isConnected?[]:
 (s.getObjectByName('exact-copy-ghost')?.children??[]).filter(r=>r.name.startsWith('exact-copy-placement')).map(r=>({
  position:r.position.toArray(),parts:r.children.map(p=>({kind:p.type,geometry:p.geometry.uuid,rows:p.geometry.attributes.position.count,indexMax:p.geometry.index?Array.from(p.geometry.index.array).reduce((a,b)=>Math.max(a,b),-1):null}))})));
window.actualSourceMarkers=()=>[...frames].flatMap(([s,{canvas}])=>{
 if(!canvas.isConnected)return [];const g=s.getObjectByName('exact-copy-placement-1');
 const cloud=g?.children.find(p=>p.isPoints);return cloud?[Array.from(cloud.geometry.attributes.position.array)]:[]})[0];
window.actualBlockTail=()=>[...frames].flatMap(([s,{canvas}])=>{
 if(!canvas.isConnected)return [];const g=s.getObjectByName('exact-copy-placement-1');
 const mesh=g?.children.find(p=>p.isMesh);return mesh?[Array.from(mesh.geometry.attributes.position.array.slice(-72))]:[]})[0];
window.marker=()=>[...frames].flatMap(([s,{canvas}])=>{
 if(!canvas.isConnected)return [];const p=s.getObjectByName('pick_point_dot');return p?[{point:p.position.toArray(),color:p.material.color.getHex()}]:[]})[0];
"""
def near(a,b,tol=1e-8):return math.dist(a,b)<tol
with server(Path(os.environ["LARGE_SERVE"])) as url,sync_playwright() as pw:
 browser=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 page=browser.new_page(locale="en-US",viewport={"width":1100,"height":800},accept_downloads=True)
 page.set_default_timeout(180000);page.add_init_script(OBS);errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
 record={};begin=time.monotonic()
 def cmd(text):
  field=page.locator('.command-bar__input');field.fill(text);field.press("Enter")
 def save(label):
  record.update({"stage":label,"wallSeconds":time.monotonic()-begin,"packets":page.evaluate("packets"),"errors":errors,
      "logs":page.locator('.command-bar__log-text').all_text_contents()[-12:],
      "selection":page.locator('.rhino-status-bar__selection-count').all_text_contents()})
  (out/receipt_name).write_text(json.dumps(record,indent=2));print(label,record["logs"][-4:],flush=True)
 try:
  page.goto(url+"/TOMO3D/",wait_until='domcontentloaded')
  page.get_by_label('Open TOMO3D project').set_input_files(str(out/'large-modal-4096.tomo3d.json'))
  expect(page.locator('.rhino-status-bar__selection-total')).to_have_text(re.compile(r"/\s*4096\s*(?:objects|个对象)"),timeout=180000)
  save("actual 4096 native model opened")
  canvas=page.locator('.pane--viewport .viewport3d canvas').first;canvas.wait_for(state='visible')
  hit=canvas.evaluate('el=>{const b=el.getBoundingClientRect();for(const [u,v] of [[.50,.55],[.25,.60],[.65,.32],[.35,.72]]){const x=b.left+b.width*u,y=b.top+b.height*v;if(document.elementFromPoint(x,y)===el)return {x,y};}}')
  assert hit;page.mouse.click(hit['x'],hit['y']);page.keyboard.press('Control+a')
  expect(page.locator('.rhino-status-bar__selection-count')).to_have_text(re.compile(r'^4096\s'),timeout=180000)
  save("actual 4096 mixed selected");mark=page.evaluate("packets.length")
  cmd("Copy");expect(page.locator(".command-bar__log-text").filter(has_text=re.compile("Point to move from|指定移动基准点")).last).to_be_visible()
  cmd("0,0,0");t0=time.monotonic();cmd("0,-6,0")
  expect(page.locator(".command-bar__log-text").filter(has_text="1 positions staged").last).to_be_visible()
  # A typed station may not trigger a fresh pointer hover until pointer returns.
  candidates=[[3*i+1,-5.75,1] for i in range(5,64,4)]
  landed=None
  for candidate in candidates:
    xy=page.evaluate("p=>world(p)",candidate)
    if not xy or not xy["visible"]:continue
    page.mouse.move(xy["x"]+.6,xy["y"]+.6);page.wait_for_timeout(180)
    snap=page.evaluate("marker()")
    if snap and snap["color"]==0xffd84d and near(snap["point"],candidate):
      landed=(candidate,xy,snap);break
  assert landed,"no unambiguous actual translated first-stage line End found in view"
  page.wait_for_function("()=>ghostRows().length===2")
  first=page.evaluate("ghostRows()");record["first"]=first;record["firstStageSeconds"]=time.monotonic()-t0
  assert all(first[0]["parts"][i]["geometry"]==first[1]["parts"][i]["geometry"] for i in range(len(first[0]["parts"])))
  record["actualStagedEnd"]=landed[2]
  source=json.loads(json.loads((out/"large-modal-4096.tomo3d.json").read_text())["kernelCheckpoint"])
  expected={tuple(s["ordinary"]["point"]) for i in source["current"] for s in [source["snapshots"][i]] if s.get("ordinary",{}).get("kind")=="point"}
  raw_markers=page.evaluate("actualSourceMarkers()");observed={tuple(raw_markers[i:i+3]) for i in range(0,len(raw_markers),3)}
  mesh=next(p for p in first[0]["parts"] if p["kind"]=="Mesh")
  tail=page.evaluate("actualBlockTail()");corners={tuple(tail[i:i+3]) for i in range(0,len(tail),3)}
  good_indices=mesh["indexMax"]<mesh["rows"]
  good_markers=observed==expected
  good_block=len(corners)==8 and all(0<=v<=1 for p in corners for v in p)
  record["nativeGhostIntegrity"]={"meshIndexMax":mesh["indexMax"],"meshRows":mesh["rows"],"actualRootPointRows":len(observed),"expectedRootPointRows":len(expected),
    "allActualRootPointMarkersEqual":good_markers,"actualBlockTailCorners":sorted(corners),"allEightRealBlockCornersRetained":good_block}
  print("actual mixed ghost integrity",record["nativeGhostIntegrity"],flush=True)
  if expect_red:assert not(good_indices and good_markers and good_block),"expected old point-tail corruption was absent"
  else:
    assert good_indices and good_markers and good_block,record["nativeGhostIntegrity"]
    # In the dense Perspective projection, an adjacent real body End wins
    # within the aperture. Use the actual existing Point-only UI filter, then
    # restore the original settings to verify line End as well.
    keys=["end","near","point","mid","cen","int","perp","tan","quad","node","vertex"]
    prior={}
    for key in keys:
      box=page.locator(f"[data-osnap-mode={key}]")
      if not box.is_visible():continue
      prior[key]=box.is_checked()
      if key=="point":box.check()
      else:box.uncheck()
    assert "point" in prior
    pt=[9,-6,0];xy=page.evaluate("p=>world(p)",pt)
    assert xy and xy["visible"]
    page.mouse.move(xy["x"]+.2,xy["y"]+.2);page.wait_for_timeout(180)
    actual_point=page.evaluate("marker()");assert actual_point and actual_point["color"]==0xffd84d and near(actual_point["point"],pt),actual_point
    record["actualStagedNativePoint"]=actual_point;print("actual staged native Point only",actual_point,flush=True)
    for key,checked in prior.items():
      box=page.locator(f"[data-osnap-mode={key}]")
      if checked:box.check()
      else:box.uncheck()
    xy=landed[1];page.mouse.move(xy["x"]+.6,xy["y"]+.6);page.wait_for_timeout(180)
    assert near(page.evaluate("marker().point"),landed[0])
  save("actual staged large native End")
  xy=landed[1];t1=time.monotonic();page.mouse.click(xy["x"]+.6,xy["y"]+.6)
  expect(page.locator(".command-bar__log-text").filter(has_text="2 positions staged").last).to_be_visible()
  page.wait_for_function("()=>ghostRows().length===3");second=page.evaluate("ghostRows()")
  assert all(p["geometry"]==second[0]["parts"][i]["geometry"] for r in second for i,p in enumerate(r["parts"]))
  assert second[1]==first[1]
  record["second"]=second;record["secondStageSeconds"]=time.monotonic()-t1
  assert not page.evaluate("m=>packets.slice(m).some(p=>p.op==='execute')",mark)
  save("actual 8192 native copies staged, no writes before confirmation")
  def status(n):
    expect(page.locator('.rhino-status-bar__selection-total')).to_have_text(re.compile(r"/\s*"+str(n)+r"\s*(?:objects|个对象)"),timeout=240000)
  def capture_checkpoint(label):
    with page.expect_download(timeout=240000) as event: cmd("Save")
    path=Path(event.value.path());saved=json.loads(path.read_text())
    archive=saved["kernelCheckpoint"];digest=hashlib.sha256(archive.encode()).hexdigest()
    assert archive.startswith('{"schema":"tomo.session-history/8"'),archive[:180]
    assert len(archive.encode())<192*1024*1024
    result={"revision":saved["kernelRevision"],"archiveBytes":len(archive.encode()),"sha256":digest}
    if label=="afterRedo":event.value.save_as(str(out/"large-commit-reopen.tomo3d.json"))
    del saved,archive;gc.collect();return result
  t2=time.monotonic()
  # Trusted empty command-bar Enter confirms the existing continuous Copy,
  # rather than replaying or issuing a second native command.
  page.locator(".command-bar__input").press("Enter")
  result=page.locator(".command-bar__log-text").filter(has_text=re.compile(r"Exact Copy complete|kernel result could not be confirmed|Copy:.*refused"))
  expect(result.last).to_be_visible(timeout=240000)
  save("actual Copy confirmation reply")
  assert "Exact Copy complete." in result.last.inner_text(),result.last.inner_text()
  status(12288);page.wait_for_function("()=>ghostRows().length===0")
  record["confirmToCompleteSeconds"]=time.monotonic()-t2
  copies=page.evaluate("m=>packets.slice(m).filter(p=>p.type==='array_batch')",mark)
  assert len(copies)==1 and copies[0]["ok"],copies[:1]
  ack=copies[0];req=ack["request"];resp=ack["reply"]
  assert req["targetCount"]==4096 and req["outputCount"]==8192 and len(set(req["outputIds"]))==8192
  assert req["receiptId"] and resp["receipt"]["id"]==req["receiptId"] and resp["receipt"]["topology"]=="on_demand"
  assert not resp["hasTopology"] and len(resp["upserted"])==8190 and set(resp["upserted"]).issubset(req["outputIds"])
  assert req["revision"]==5 and resp["revision"]==6
  assert len(req["displacements"])==2
  assert near(list(req["displacements"][0].values()),[0,-6,0]) and near(list(req["displacements"][1].values()),landed[0])
  record["nativeConfirmedCopy"]={**ack,"request":{k:v for k,v in req.items() if k not in ("targetIds","outputIds")},"reply":{k:v for k,v in resp.items() if k!="upserted"}}
  save("actual atomic 8192 native copy published, 12288 total")
  cmd("Undo");status(4096);save("one native Undo restored 4096")
  cmd("Redo");status(12288);save("one native Redo restored 12288")
  assert page.evaluate("()=>packets.filter(p=>p.type==='undo'&&p.ok).length===1&&packets.filter(p=>p.type==='redo'&&p.ok).length===1")
  record["afterRedo"]=capture_checkpoint("afterRedo");assert record["afterRedo"]["revision"]==8
  save("actual /8 project saved")
  record["warmPackets"]=page.evaluate("packets");record["warmErrors"]=errors[:]
  assert not errors,errors
  # Retire both context and browser process. This is a genuine new Web Worker
  # and WASM instance with no old in-memory authoring state.
  browser.close();gc.collect()
  browser=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
  page=browser.new_page(locale="en-US",viewport={"width":1100,"height":800},accept_downloads=True)
  page.set_default_timeout(240000);page.add_init_script(OBS);errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
  page.goto(url+"/TOMO3D/",wait_until='domcontentloaded')
  page.get_by_label('Open TOMO3D project').set_input_files(str(out/"large-commit-reopen.tomo3d.json"))
  status(12288)
  assert page.evaluate("()=>packets.some(p=>p.op==='stage_open'&&p.ok)")
  record["cold"]=capture_checkpoint("cold")
  assert record["cold"]==record["afterRedo"],record["cold"]
  assert not page.evaluate("()=>packets.some(p=>p.op==='execute')"),"cold reopened with unexpected writes"
  assert not errors,errors
  save("PASS actual 4096x2 physical commit + atomic UndoRedo + byte-identical cold /8 Save")
 finally:
  save("finished physical commit/cold");browser.close()
