/* Synthetic group availability smoke against a trusted loopback TOMO3D dev server.
 * Require Playwright + Chromium (CAD_CHROMIUM if not installed via Playwright).
 */
"use strict";
const assert=require("node:assert/strict");
const {chromium}=require("playwright-core");
const url=new URL(process.argv[2]||"http://127.0.0.1:5173/");
assert(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname)&&!url.username&&!url.password);
const color=[122,162,185],meshes=[],curves=[];
for(const [j,kind] of ["visible","hidden","locked","hidden-layer","locked-layer","visible-partial"].entries()){
 const id=kind+"-mesh",layer=kind==="visible-partial"?"hidden-layer":j<3?"Default":kind,x=j*2;
 meshes.push({id,name:id,layer,color,positions:[[x,0,0],[x+1,0,0],[x,1,0]],indices:[0,1,2],normals:[[0,0,1],[0,0,1],[0,0,1]],edges:[]});
 curves.push({id:kind+"-curve",name:kind+"-curve",layer,color,kind:"Line",closed:false,points:[{x,y:0,z:1},{x:x+.5,y:.5,z:1}]});
}
const ids=[...meshes,...curves].map(x=>x.id);
const project={schemaVersion:2,app:"TOMO3D",name:"Group Availability",meshes,curves,activeLayer:"Default",
 layers:[{name:"Default",color},{name:"hidden-layer",color,layerHidden:{meshIds:["hidden-layer-mesh"],curveIds:["hidden-layer-curve"]}},{name:"locked-layer",color,layerLocked:{meshIds:["locked-layer-mesh"],curveIds:["locked-layer-curve"]}}],
 groups:[{name:"Mixed",ids,memberIds:ids},{name:"Quiet",ids:ids.filter(x=>!x.startsWith("visible")),memberIds:ids.filter(x=>!x.startsWith("visible"))}],
 hiddenMeshIds:["hidden-mesh","hidden-layer-mesh"],hiddenCurveIds:["hidden-curve","hidden-layer-curve"],lockedMeshIds:["locked-mesh","locked-layer-mesh"],lockedCurveIds:["locked-curve","locked-layer-curve"],displayMode:"shaded",
 blueprint:{version:"1.0",name:"Selection",description:"",nodes:[{id:"begin",kind:"event.on_build",position:[120,160],params:{},label:"Event BeginBuild"}],wires:[]}};
(async()=>{
 const b=await chromium.launch({executablePath:process.env.CAD_CHROMIUM||undefined,
   args:["--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader"]});
 try{
 const ctx=await b.newContext({viewport:{width:1280,height:800},locale:"en-US",serviceWorkers:"block"});
 const external=[],errors=[];
 await ctx.route("**/*",r=>new URL(r.request().url()).origin===url.origin?r.continue():(external.push(r.request().url()),r.abort()));
 const p=await ctx.newPage();p.setDefaultTimeout(30000);p.on("pageerror",e=>errors.push(e.message));
 await p.goto(url.href,{waitUntil:"domcontentloaded"});
 const bar=p.locator(".command-bar__input"), last=p.locator(".command-bar__log-text").last();
 async function run(cmd,rx){await bar.fill(cmd);await bar.press("Enter");await last.filter({hasText:rx}).waitFor();const text=await last.innerText();console.log(text);return text;}
 async function save(){const[d]=await Promise.all([p.waitForEvent("download"),p.getByRole("button",{name:"Save",exact:true}).first().click()]);const{savedAt,...doc}=JSON.parse(await require("node:fs").promises.readFile(await d.path()));return doc;}
 await p.getByLabel("Open TOMO3D project",{exact:true}).setInputFiles({name:"group-availability.tomo3d.json",mimeType:"application/json",buffer:Buffer.from(JSON.stringify(project))});
 await last.filter({hasText:/Opened project.*group-availability/}).waitFor({timeout:8000}).catch(async e=>{ console.error("Opening failed:",await p.locator(".command-bar__log-text").allTextContents(),errors);throw e;});
 const baseline=await save();
 assert(baseline.layers.find(l=>l.name==="hidden-layer").layerHidden?.meshIds.includes("hidden-layer-mesh"));
 assert(baseline.layers.find(l=>l.name==="locked-layer").layerLocked?.curveIds.includes("locked-layer-curve"));
 const mixed=await run("SelGroup Name=Mixed",/SelGroup Mixed.*selected/);
 assert.match(mixed,/\b4 object\(s\) selected\./);
 const moved=await run("Move Delta=0,3,0",/Move.*transformed/);
 assert.match(moved,/4 object\(s\) transformed\.$/);
 const edited=await save();
 for(const [k,getY] of [["meshes",q=>q.positions[0][1]],["curves",q=>q.points[0].y]]){
  for(const [i,q] of baseline[k].entries())assert.equal(getY(edited[k][i])-getY(q),q.id.startsWith("visible")?3:0,q.id);
 }
 await run("Undo",/Undo.*reverted/);assert.deepEqual(await save(),baseline);
 await run("SelNone",/SelNone/);
 assert.match(await run("SelGroup Name=Quiet",/SelGroup.*Quiet/),/no visible, unlocked group members/i);
 await run("Move Delta=0,3,0",/Move.*no objects selected/);assert.deepEqual(await save(),baseline);
 assert.deepEqual(external,[]);assert.deepEqual(errors,[]);
 console.log("PASS: layer + object availability; broken group refusal; both visible pairs and exact Undo.");
 }finally{await b.close()}
})().catch(e=>{console.error(e);process.exitCode=1});
