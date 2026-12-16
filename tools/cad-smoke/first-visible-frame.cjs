/* Playwright smoke against a trusted TOMO3D Vite development server.
 * Uses synthetic artifacts, never reads a user's saved model.
 */
"use strict";
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]||"http://127.0.0.1:5173/");
assert(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname)&&!url.username&&!url.password);
const color=[122,162,185];
function fixture(name,n){
  const meshes=[],curves=[],hiddenMeshIds=[],hiddenCurveIds=[];
  for(let j=0;j<=n;j++){
    const x=(j%33-16)*.34,y=(Math.floor(j/33)%25-12)*.30;
    const id=name+(j?"-hidden-":"-shown-")+j;
    meshes.push({id:id+"-mesh",name:id,layer:"Default",color,positions:[[x,y,0],[x+.45,y,0],[x,y+.45,0]],
      normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[]});
    curves.push({id:id+"-curve",name:id,kind:"Line",closed:false,layer:"Default",color,
      points:[{x,y,z:.1},{x:x+.25,y:y+.25,z:.4}]});
    if(j){hiddenMeshIds.push(id+"-mesh");hiddenCurveIds.push(id+"-curve");}
  }
  return {schemaVersion:2,app:"TOMO3D",name,meshes,curves,hiddenMeshIds,hiddenCurveIds,activeLayer:"Default",
    layers:[{name:"Default",color}],displayMode:"shaded",
    blueprint:{version:"1.0",name,description:"",
      nodes:[{id:"begin",kind:"event.on_build",position:[120,160],params:{},label:"Event BeginBuild"}],wires:[]}};
}
// Serialized as JS and injected directly after the renderer assignment, not in the source checkout.
function monitor(renderer){
  window.__firstFrameQA ??= {phase:"idle",frames:[],mounts:0};
  window.__firstFrameQA.mounts++;
  const original=renderer.render.bind(renderer),seen=new WeakSet();
  let draws=null;
  renderer.render=function(root,camera){
    const qa=window.__firstFrameQA;
    if(qa.phase==="idle")return original(root,camera);
    const ids=new Set();
    root.traverseVisible(o=>{
      const id=o.userData.meshId||o.userData.curveId;
      if(typeof id!=="string"||!id.startsWith("Synthetic-")||!o.isMesh&&!o.isLine)return;
      ids.add(id);
      if(seen.has(o))return;
      seen.add(o);const before=o.onBeforeRender;
      o.onBeforeRender=function(...a){draws?.add(id);return before?.apply(this,a);};
    });
    const prev=draws;draws=new Set();
    try{return original(root,camera);}finally{
      qa.frames.push({phase:qa.phase,ids:[...ids],draws:[...draws]});draws=prev;
    }
  };
}
(async()=>{
 const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
   args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
 try{
  const p=await browser.newPage({viewport:{width:1280,height:800},deviceScaleFactor:.5,locale:"en-US",serviceWorkers:"block"});
  p.setDefaultTimeout(45000);
  const external=[],errors=[];
  let discardReplacement=false, cancelled=0;
  p.on("pageerror",e=>errors.push(e.message));
  p.on("dialog",async d=>{
    if(d.type()==="confirm"&&d.message().includes("Replace the current project")){
      if(discardReplacement){discardReplacement=false;await d.dismiss();cancelled++;}
      else await d.accept();
    }
    else {errors.push("unexpected dialog: "+d.type());await d.dismiss();}
  });
  let injected=0;
  await p.route("**/*",async r=>{
    const u=new URL(r.request().url());
    if(u.origin!==url.origin){external.push(u.origin);return r.abort();}
    if(!u.pathname.endsWith("/src/components/Viewport3D.tsx"))return r.continue();
    const resp=await r.fetch({maxRedirects:0}),marker="rendererRef.current = renderer;";
    assert.equal(resp.status(),200,"failed to fetch same-origin viewport module");
    const src=(await resp.text()).replace(/^\/\/# sourceMappingURL=.*$/gm,"");
    assert.equal(src.split(marker).length,2,"Viewport probe marker missing or ambiguous; use Vite dev, not dist");
    injected++;
    return r.fulfill({response:resp,body:src.replace(marker,marker+"\n("+monitor.toString()+")(renderer);")});
  });
  await p.goto(url.href,{waitUntil:"domcontentloaded"});
  await p.waitForFunction(()=>window.__firstFrameQA?.mounts);
  const bar=p.locator(".command-bar__input"),last=p.locator(".command-bar__log-text").last();
  const A=fixture("Synthetic-A",825),B=fixture("Synthetic-B",231);
  const phases=[["cold-A",A],["replace-with-B",B],["replace-with-A",A]];
  const classify=new Map([A,B].flatMap(d=>[...d.meshes,...d.curves].map(m=>[m.id,d.name])));
  // Fit once the new scene is actually renderable, not while the old
  // camera or a lazy viewport mount still owns the view.
  async function waitVisible(phase,name){
    const options={phase,name};
    const isCandidate=({phase,name})=>window.__firstFrameQA.frames.some(f=>f.phase===phase&&
      f.ids.includes(name+"-shown-0-mesh")&&f.ids.includes(name+"-shown-0-curve"));
    const isDrawn=({phase,name})=>window.__firstFrameQA.frames.some(f=>f.phase===phase&&f.draws.includes(name+"-shown-0-mesh"));
    for(let n=0;n<5;n++){
      await bar.fill("ZoomExtents");await bar.press("Enter");
      const candidate=await p.waitForFunction(isCandidate,options,{timeout:2500}).then(()=>true,()=>false);
      if(!candidate)continue;
      await bar.fill("ZoomExtents");await bar.press("Enter");
      const drawn=await p.waitForFunction(isDrawn,options,{timeout:2500}).then(()=>true,()=>false);
      if(drawn)return;
    }
    const counts=await p.evaluate(phase=>window.__firstFrameQA.frames.filter(f=>f.phase===phase).map(f=>[f.ids.length,f.draws.length]),phase);
    throw Error(phase+" did not render the expected fixture; frame [eligible,drawn] counts: "+JSON.stringify(counts.slice(-12)));
  }
  for(const [phase,doc] of phases){
    await p.evaluate(phase=>window.__firstFrameQA.phase=phase,phase);
    await p.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({
      name:phase+".tomo3d.json",mimeType:"application/json",buffer:Buffer.from(JSON.stringify(doc))
    });
    await last.filter({hasText:new RegExp("Opened project.*"+phase)}).waitFor();
    await waitVisible(phase,doc.name);
  }
  // Await the real replacement confirmation; dismissing a synthetic file chooser
  // would not exercise the read→replace transaction at all.
  await p.evaluate(()=>window.__firstFrameQA.phase="cancel-replacement");
  discardReplacement=true;
  await p.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({
    name:"cancel-replacement.tomo3d.json",mimeType:"application/json",buffer:Buffer.from(JSON.stringify(B))
  });
  for(let i=0;i<150&&cancelled===0;i++) await new Promise(resolve=>setTimeout(resolve,100));
  assert.equal(cancelled,1,"expected a replacement confirmation and dismissed it");
  await waitVisible("cancel-replacement",A.name);
  const [saved]=await Promise.all([p.waitForEvent("download"),p.getByRole("button",{name:"Save",exact:true}).first().click()]);
  const chunks=[];for await(const c of await saved.createReadStream())chunks.push(c);
  const disk=JSON.parse(Buffer.concat(chunks).toString("utf8"));
  assert.equal(disk.name,A.name,"cancelled project must not replace the current document");
  assert.deepEqual(disk.hiddenMeshIds,A.hiddenMeshIds,"cancelled project must not change authored mesh visibility");
  assert.deepEqual(disk.hiddenCurveIds,A.hiddenCurveIds,"cancelled project must not change authored curve visibility");
  assert.deepEqual(disk.meshes.map(m=>m.id),A.meshes.map(m=>m.id));
  assert.deepEqual(disk.curves.map(m=>m.id),A.curves.map(m=>m.id));
  const frames=await p.evaluate(()=>{window.__firstFrameQA.phase="idle";return window.__firstFrameQA.frames;});
  assert(injected>=1,"Viewport probe never installed");
  assert.deepEqual(external,[]);assert.deepEqual(errors,[]);
  for(const [phase,doc] of [...phases,["cancel-replacement",A]]){
    const rows=frames.filter(f=>f.phase===phase);
    const target=rows.filter(f=>f.ids.some(i=>classify.get(i)===doc.name));
    const leaks=rows.flatMap(f=>f.draws.filter(i=>i.includes("-hidden-")));
    const submitted=rows.flatMap(f=>f.ids.filter(i=>i.includes("-hidden-")));
    const mixed=rows.filter(f=>new Set(f.ids.map(i=>classify.get(i)).filter(Boolean)).size>1);
    assert(target.length>0,"expected document not rendered: "+doc.name);
    console.log(JSON.stringify({phase,frames:rows.length,targetFrames:target.length,hiddenSubmitted:submitted.length,hiddenDraws:leaks.length,mixedFrames:mixed.length}));
    assert.equal(leaks.length,0,phase+" drew hidden objects");
    assert.equal(submitted.length,0,phase+" attached hidden objects to a visible render pass");
    assert.equal(mixed.length,0,phase+" mixed two documents");
    if(phase==="cancel-replacement")
      assert(rows.every(f=>f.ids.every(i=>classify.get(i)===A.name)),"cancelled geometry entered a visible frame");
  }
  console.log("PASS first-render visibility, Open, replacement, and cancelled replacement.");
 }finally{await browser.close();}
})().catch(e=>{console.error(String(e));process.exitCode=1});
