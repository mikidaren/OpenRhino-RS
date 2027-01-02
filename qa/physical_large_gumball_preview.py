"""No-commit genuine large native root Gumball preview/cancel sample."""
import os,math,time,re,json,runpy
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
 }return post(msg,...rest);};
 this.addEventListener('message',e=>{let p=pending.get(e.data?.id);if(p){p.received=performance.now();let o=e.data?.output;if(typeof o==='string'){p.outBytes=o.length;p.ok=o.slice(0,300).includes('"ok":true');}pending.delete(p.id);}});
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
window.gumballGeometry=()=>[...frames].flatMap(([s,{camera,canvas,vp}])=>{
 const root=s.getObjectByName("RhinoGumball");if(!canvas.isConnected||!root?.visible)return [];
 let arrow;root.traverse(o=>{if(o.userData?.rhinoHandle?.kind==="move"&&o.userData.rhinoHandle.axisIndex===0)arrow=o});
 if(!arrow)return [];
 const project=p=>{const n=p.clone().project(camera),r=canvas.getBoundingClientRect();return [r.left+(vp.x+(n.x+1)*vp.w/2)*r.width/canvas.width,r.bottom-(vp.y+(n.y+1)*vp.h/2)*r.height/canvas.height]};
 return [{handle:project(arrow.getWorldPosition(arrow.position.clone())),center:project(root.getWorldPosition(root.position.clone())),pivot:root.getWorldPosition(root.position.clone()).toArray()}];
})[0];
window.gumballGhostMetrics=()=>[...frames].flatMap(([s,{canvas}])=>{
 if(!canvas.isConnected)return [];
 const roots=[];s.traverse(o=>{if(o.name==="Exact Gumball preview"||o.name==="Gumball copy preview")roots.push(o)});
 const geo=new Set(),mats=new Set();let meshes=0,lines=0,points=0,vertices=0,faceIndices=0,lineSegments=0,pointRows=0;
 for(const root of roots)root.traverse(o=>{if(o.geometry){geo.add(o.geometry.uuid);vertices+=o.geometry.attributes.position?.count??0;}if(o.material){for(const m of Array.isArray(o.material)?o.material:[o.material])mats.add(m.uuid);}if(o.isMesh){meshes++;faceIndices+=o.geometry.index?.count??o.geometry.attributes.position.count;}if(o.isLine){lines++;const n=o.geometry.index?.count??o.geometry.attributes.position.count;lineSegments+=o.isLineSegments?n/2:n-1+(o.isLineLoop?1:0);}if(o.isPoints){points++;pointRows+=o.geometry.index?.count??o.geometry.attributes.position.count;}});
 return [{roots:roots.reduce((n,r)=>n+(r.userData.exactGumballSourceIds?.length??1),0),batchRoots:roots.filter(r=>r.userData.exactGumballSourceIds).length,rawGhostRoots:roots.length,meshes,lines,points,uniqueGeometries:geo.size,uniqueMaterials:mats.size,drawVertices:vertices,faceIndices,lineSegments,pointRows}];
})[0];
window.actualGumballPoints=()=>[...frames].flatMap(([s,{canvas}])=>{
 if(!canvas.isConnected)return [];const r=[];s.traverse(o=>{if(o.name!=="Exact Gumball preview"&&o.name!=="Gumball copy preview")return;
  o.traverseVisible(p=>{if(!p.isPoints)return;p.updateWorldMatrix(true,false);const a=p.geometry.attributes.position,idx=p.geometry.index;
  for(let i=0;i<(idx?.count??a.count);i++){r.push(p.position.clone().fromBufferAttribute(a,idx?.getX(i)??i).applyMatrix4(p.matrixWorld).toArray());}});});return [r];
})[0];
window.marker=()=>[...frames].flatMap(([s,{canvas}])=>{
 if(!canvas.isConnected)return [];const p=s.getObjectByName('pick_point_dot');return p?[{point:p.position.toArray(),color:p.material.color.getHex()}]:[]})[0];
"""
def near(a,b,tol=1e-8):return math.dist(a,b)<tol
with server(Path(os.environ["LARGE_SERVE"])) as url,sync_playwright() as pw:
 browser=pw.chromium.launch(executable_path=os.environ["CHROMIUM_PATH"],args=['--no-sandbox','--disable-dev-shm-usage','--use-angle=swiftshader','--enable-unsafe-swiftshader'])
 page=browser.new_page(locale="en-US",viewport={"width":1100,"height":800})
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
  toggle=page.get_by_role("button",name="Gumball",exact=True)
  if toggle.count() and toggle.first.get_attribute("aria-pressed")=="false":toggle.first.click()
  peek="()=>Array.from(document.querySelectorAll('.viewport3d, .viewport3d *')).map(el=>el.style.cursor).filter(Boolean)"
  page.keyboard.down("Alt")
  # A newly highlighted frame may precede the camera-correct Gumball
  # presentation. Resolve the actual current proxy after its next draw
  # instead of pressing a stale projected arrow.
  landed=False
  for attempt in range(8):
    g=page.wait_for_function("()=>{const g=gumballGeometry();return g&&g.pivot.some(x=>Math.abs(x)>1e-6)&&g}").json_value()
    h,c=g["handle"],g["center"];vx,vy=h[0]-c[0],h[1]-c[1];h=[c[0]+vx*1.05,c[1]+vy*1.05]
    page.mouse.move(*h);page.wait_for_timeout(180)
    cursor=page.evaluate(peek);print("actual hover",attempt,g,cursor,flush=True)
    if "grab" in cursor:landed=True;break
    page.mouse.move(h[0]+1,h[1]+1);page.wait_for_timeout(250)
  assert landed,"no physically reachable, actually hovered Gumball arrow after current draw"
  t0=time.monotonic();page.mouse.down();assert "grabbing" in page.evaluate(peek),page.evaluate(peek)
  dest=[h[0]+vx*.8,h[1]+vy*.8];page.mouse.move(*dest,steps=2)
  page.wait_for_function("()=>gumballGhostMetrics()?.roots>0")
  record["firstGhostSeconds"]=time.monotonic()-t0
  record["ghost"]=page.evaluate("gumballGhostMetrics()")
  print("actual large native Gumball ghost",record["ghost"],"first visible secs",record["firstGhostSeconds"],flush=True)
  assert record["ghost"]["roots"]==4096,record["ghost"]
  record["geometrySourceCheck"]={"meshIndices":record["ghost"]["faceIndices"],"lineSegments":record["ghost"]["lineSegments"],"pointRows":record["ghost"]["pointRows"]}
  source=json.loads(json.loads((out/"large-modal-4096.tomo3d.json").read_text())["kernelCheckpoint"])
  source_points=[s["ordinary"]["point"] for i in source["current"] for s in [source["snapshots"][i]] if s.get("ordinary",{}).get("kind")=="point"]
  newpivot=page.wait_for_function("p=>{const q=gumballGeometry()?.pivot;return q&&q.some((v,i)=>Math.abs(v-p[i])>1e-8)&&q}",arg=g["pivot"]).json_value()
  delta=[newpivot[i]-g["pivot"][i] for i in range(3)]
  expected=sorted(tuple(p[i]+delta[i] for i in range(3)) for p in source_points)
  observed=sorted(tuple(p) for p in page.evaluate("actualGumballPoints()"))
  assert len(expected)==len(observed) and all(near(a,b,1e-5) for a,b in zip(expected,observed)),(len(expected),len(observed),expected[:3],observed[:3])
  record["pointIntegrity"]={"count":len(observed),"expected":len(expected),"delta":delta,"allNativePointPositionsMatch":True}
  print("all actual native point positions",record["pointIntegrity"],flush=True)
  assert not page.evaluate("m=>packets.slice(m).some(p=>p.op==='execute')",mark)
  t1=time.monotonic();page.mouse.move(dest[0]+vx*.15,dest[1]+vy*.15,steps=3)
  record["threePointerMoveSeconds"]=time.monotonic()-t1
  record["secondGhost"]=page.evaluate("gumballGhostMetrics()")
  assert record["secondGhost"]==record["ghost"]
  page.keyboard.press("Escape");page.mouse.up();page.keyboard.up("Alt")
  page.wait_for_function("()=>gumballGhostMetrics()?.roots===0")
  assert not page.evaluate("m=>packets.slice(m).some(p=>p.op==='execute')",mark)
  expect(page.locator('.rhino-status-bar__selection-total')).to_have_text(re.compile(r"/\s*4096\s*(?:objects|个对象)"))
  assert not errors,errors
  save("PASS genuine 4096 native Gumball all-modal ghost + cancel no write")
 finally:
  save("finished physical large Gumball no-commit audit");browser.close()
