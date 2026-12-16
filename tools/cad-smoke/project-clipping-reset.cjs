// Synthetic Chromium regression; run against a loopback Vite dev build.
const assert=require("node:assert/strict");
const { chromium }=require("playwright-core");
const base=new URL(process.argv[2]??"http://127.0.0.1:1420/");
assert(base.protocol==="http:" && ["127.0.0.1","localhost"].includes(base.hostname));
(async()=>{
  const browser=await chromium.launch({executablePath:process.env.CAD_CHROMIUM||undefined,headless:true,
    args:["--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
  try {
    const page=await browser.newPage({locale:"en-US",viewport:{width:1024,height:680},serviceWorkers:"block"});
    page.setDefaultTimeout(45000);
    const external=[],errors=[];
    let permit=true,confirmations=0;
    page.on("pageerror",e=>errors.push(e.message));
    page.on("dialog",d=>{
      if(d.type()==="confirm"&&/Replace the current project/.test(d.message())){
        confirmations++;void (permit?d.accept():d.dismiss());
      }else {errors.push("unexpected "+d.type());void d.dismiss();}
    });
    await page.route("**/*",async r=>{
      const url=new URL(r.request().url());
      if(url.origin!==base.origin){external.push(url.origin);return r.abort();}
      if(!url.pathname.endsWith("/src/components/Viewport3D.tsx"))return r.continue();
      const upstream=await r.fetch();
      const source=await upstream.text(), anchor="rendererRef.current = renderer;";
      assert(source.includes(anchor));
      return r.fulfill({response:upstream,body:source.replace(anchor,anchor+`
window.__projectClippingProbe = [];
const renderOriginal = renderer.render.bind(renderer);
renderer.render = (scene,camera) => {
  const entry={a:0,b:0,aClipped:false,bClipped:false,section:!!scene.getObjectByName("RhinoClippingSections")};
  scene.traverse(object=>{
    const id=object.userData.meshId;
    if(!object.isMesh || (id!=="clip-probe-a" && id!=="clip-probe-b"))return;
    const key=id.endsWith("-a")?"a":"b";
    entry[key]++;
    for(const material of [].concat(object.material))if(material.clippingPlanes?.length)entry[key+"Clipped"]=true;
  });
  if(entry.a||entry.b){
    const events=window.__projectClippingProbe;
    if(events.length<2000)events.push(entry);
  }
  return renderOriginal(scene,camera);
};`)});
    });
    await page.goto(base.href,{waitUntil:"domcontentloaded"});
    const input=page.locator(".command-bar__input"), log=page.locator(".command-bar__log-text");
    const hud=page.getByLabel("Clipping Plane controls",{exact:true});
    const cmd=async text=>{await input.fill(text);await input.press("Enter");};
    const last=async phrase=>log.last().filter({hasText:phrase}).waitFor();
    const save=async()=>{
      const [download]=await Promise.all([page.waitForEvent("download"),
        page.getByRole("button",{name:"Save",exact:true}).first().click()]);
      const parts=[];for await(const part of await download.createReadStream())parts.push(part);
      const {savedAt,...project}=JSON.parse(Buffer.concat(parts).toString("utf8"));return project;
    };
    const state=await page.evaluate(async()=>{
      const {makeBox}=await import("/src/core/geometry/meshBuilders.ts");
      const {serializeTomo3DProjectStrict}=await import("/src/core/projectIO.ts");
      return ["a","b"].map((key,i)=>serializeTomo3DProjectStrict({
        name:"Inspection "+key,meshes:[{...makeBox(6,5,4,{x:i*2,y:0,z:2}),
          id:"clip-probe-"+key,name:"Probe "+key,layer:"Default"}],
      }));
    });
    const open=(name,body)=>page.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({
      name:name+".tomo3d.json",mimeType:"application/json",buffer:Buffer.from(body)});
    await open("seed",state[0]);
    await last(/Opened project.*seed/);
    const before=await save();
    assert.equal(before.meshes[0].id,"clip-probe-a");
    await cmd('ClippingSections Name="Seed clip" Axis=Z Position=1');
    await hud.waitFor();
    await page.waitForFunction(()=>window.__projectClippingProbe?.some(e=>e.aClipped&&e.section));
    const withClip=await save();
    assert.deepEqual(withClip,before,"transient cut must not serialize or change the model");
    permit=false;
    await open("cancel",state[1]);
    await page.waitForFunction(()=>!!window.__projectClippingProbe);
    await expectPoll(()=>confirmations,1);
    assert.equal(await hud.count(),1);
    assert.deepEqual(await save(),before,"rejected replacement changed the model");
    await open("broken",'{"schemaVersion":');
    await last(/Open:/);
    assert.equal(confirmations,1,"invalid input prompted before validation");
    assert.equal(await hud.count(),1);
    assert.deepEqual(await save(),before,"invalid file changed the model");
    permit=true;
    await open("new",state[1]);
    await last(/Opened project.*new/);
    await page.waitForFunction(()=>window.__projectClippingProbe?.some(e=>e.b));
    const observed=await page.evaluate(()=>window.__projectClippingProbe.filter(e=>e.b));
    assert(observed.every(e=>!e.bClipped&&!e.section),"rendered new document using old clipping state");
    assert.equal(await hud.count(),0);
    const after=await save();
    assert.deepEqual(after.meshes,JSON.parse(state[1]).meshes);
    assert(!("clippingPlane" in after)&&!("clippingSections" in after));
    await cmd("ClippingPlane Axis=Z Position=2");
    await hud.waitFor();
    await page.waitForFunction(()=>window.__projectClippingProbe.some(e=>e.bClipped));
    assert.deepEqual(external,[]);assert.deepEqual(errors,[]);
    console.log(JSON.stringify({validOpenClearedClip:true,cancelUnchanged:true,invalidUnchanged:true,
      ghostFrames:0,newDocumentFrames:observed.length,reusableClip:true,external:0}));
  }finally{await browser.close();}
})();
async function expectPoll(read,want){
  for(let i=0;i<60;i++){
    if(read()===want)return;
    await new Promise(resolve=>setTimeout(resolve,100));
  }
  assert.equal(read(),want);
}
