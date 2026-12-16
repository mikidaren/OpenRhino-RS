// NODE_PATH=/path/to/playwright/node_modules CAD_CHROMIUM=/path/to/chromium node tools/cad-smoke/open-visibility-hint.cjs http://127.0.0.1:5173/
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]);
assert(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname)&&!url.username&&!url.password);

const layer={name:"Default",color:[190,195,205]};
const curve=(i)=>({id:"curve-"+i,layer:"Default",kind:"Line",closed:false,points:[{x:i,y:0,z:0},{x:i,y:1,z:0}]});
const mesh=(i)=>({id:"mesh-"+i,name:"Fixture "+i,layer:"Default",color:[180,190,200],
 positions:[[i,0,0],[i+1,0,0],[i,1,0]],normals:[[0,0,1],[0,0,1],[0,0,1]],indices:[0,1,2],edges:[]});
function fixture(name,withMask,states){
 const hiddenMeshIds=withMask?["mesh-0","mesh-0","stale","curve-0"]:[];
 const hiddenCurveIds=withMask?["curve-0","curve-1","curve-2","curve-3","curve-4","curve-4","stale","mesh-0"]:[];
 return {schemaVersion:2,app:"TOMO3D",name,meshes:[mesh(0),mesh(1)],curves:Array.from({length:6},(_,i)=>curve(i)),
  layers:[layer],activeLayer:layer.name,blueprint:{version:"1.0",name:"Blank",description:"",nodes:[],wires:[]},
  hiddenMeshIds,hiddenCurveIds,lockedMeshIds:["mesh-1"],
  layerStates:Array.from({length:states},(_,i)=>({name:"Saved view "+(i+1),createdAt:1000+i,
    layers:[{name:layer.name,visible:i===0,locked:false,color:"#bec3cd"}]}))};
}
async function verify(){
 const browser=await chromium.launch({headless:true,executablePath:process.env.CAD_CHROMIUM||undefined,
   args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
 try{
  const ctx=await browser.newContext({locale:"en-US",viewport:{width:1440,height:850},serviceWorkers:"block"});
  const external=[],errors=[],unexpected=[];
  await ctx.route("**/*",r=>{
   if(new URL(r.request().url()).origin===url.origin)return r.continue();
   external.push(r.request().url());return r.abort();
  });
  const page=await ctx.newPage();page.setDefaultTimeout(24000);
  page.on("pageerror",e=>errors.push(e.message));
  page.on("dialog",d=>{
    if(d.type()==="confirm"&&/Replace the current project/.test(d.message()))void d.accept();
    else {unexpected.push(d.message());void d.dismiss();}
  });
  await page.goto(url.href,{waitUntil:"domcontentloaded"});
  const rows=page.locator(".command-bar__log-text");
  for (const [name,mask,states,expected] of [
   ["Masked sample",true,0,"8 total, 2 not hidden, 6 hidden"],
   ["Quiet sample",false,0,null],
   ["Preset sample",false,2,"8 total, 8 not hidden, 0 hidden"],
  ]){
    const doc=fixture(name,mask,states);
    await page.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({
      name:name+".tomo3d.json",mimeType:"application/json",buffer:Buffer.from(JSON.stringify(doc)),
    });
    const line=rows.filter({hasText:new RegExp("Opened project.*"+name)}).last();
    await line.waitFor();
    const text=await line.innerText();
    if(expected){assert(text.includes(expected));assert(text.includes("Layers → Layer States"));}
    else assert(!text.includes("Document visibility"),"ordinary opens stay quiet");
    const [dl]=await Promise.all([page.waitForEvent("download"),page.getByRole("button",{name:"Save",exact:true}).first().click()]);
    const chunks=[];for await (const c of await dl.createReadStream())chunks.push(c);
    const saved=JSON.parse(Buffer.concat(chunks));
    assert.equal(saved.curves.length,6);
    assert.equal(saved.meshes.length,2);
    assert.deepEqual(saved.hiddenMeshIds,mask?["mesh-0"]:[]);
    assert.deepEqual(saved.hiddenCurveIds,mask?["curve-0","curve-1","curve-2","curve-3","curve-4"]:[]);
    assert.deepEqual(saved.lockedMeshIds,["mesh-1"]);
    assert.equal(saved.layerStates.length,states);
  }
  assert.deepEqual(external,[]);assert.deepEqual(errors,[]);assert.deepEqual(unexpected,[]);
  console.log("PASS Open: actual object visibility counts, quiet ordinary document, saved-state guidance, roundtripped masks/locks, no extra dialog");
 }finally{await browser.close();}
}
verify().catch(e=>{console.error(e);process.exitCode=1;});
