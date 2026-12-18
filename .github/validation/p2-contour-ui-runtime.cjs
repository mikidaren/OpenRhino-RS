#!/usr/bin/env node
/* No app-code injection. Default stock pin: 50031c1. */
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const http = require("node:http");
const path = require("node:path");
const { createHash } = require("node:crypto");

const argv = process.argv.slice(2);
const parsed=new Map(), positional=[];
for(let i=0;i<argv.length;i++){
  const token=argv[i];
  if(token==="--holes"){parsed.set(token,true);continue;}
  if(["--url","--out","--candidate","--tree"].includes(token)){
    assert.ok(argv[i+1]&&!argv[i+1].startsWith("--"),"Missing value for "+token);
    parsed.set(token,argv[++i]);continue;
  }
  assert.ok(!token.startsWith("--"),"Unknown option "+token);
  positional.push(token);
}
assert.ok(positional.length<=2,"Usage: p2-contour-ui-runtime.cjs <dist> <out> [--holes], or --url <loopback> --out <out>");
const option=(name,fallback)=>parsed.get(name)??fallback;
const CANDIDATE=option("--candidate","50031c1f5c51475e831fe4032b36214ffbeed6ec");
const TREE=option("--tree","864efb255216b92057707b6d6a666a1a9f8117aa");
assert.match(CANDIDATE,/^[0-9a-f]{40}$/);
assert.match(TREE,/^[0-9a-f]{40}$/);
assert.ok(!positional.length||!parsed.has("--url"),"Choose an existing dist folder or an already-served stock URL");
const dist=positional[0]?path.resolve(positional[0]):undefined;
let url=dist?undefined:new URL(option("--url","http://127.0.0.1:4173/"));
if(url)assert.ok(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname),"The stock browser witness uses plain HTTP loopback only.");
const out=path.resolve(option("--out",positional[1]??"./contour-browser-stock-50031"));
const holes=parsed.has("--holes");
const trace={candidate:CANDIDATE,expectedTree:TREE,fixture:holes?"half-disk, two holes":"half-disk, no holes",
  url:url?.href,stockAssets:[],clicks:[],commands:[],events:[],files:[]};

function requireBrowser() {
  for (const p of [process.env.PLAYWRIGHT_MODULE, "playwright", "playwright-core"]) if (p) {
    try {return require(p);}
    catch(e) {if (e.code!=="MODULE_NOT_FOUND") throw e;}
  }
  throw Error("Set PLAYWRIGHT_MODULE to the installed Playwright module path.");
}
function file(name) { return path.join(out,name); }
function hash(raw) { return createHash("sha256").update(raw).digest("hex"); }
const dot=(a,b)=>a.reduce((s,v,i)=>s+v*b[i],0);
const cross=(a,b)=>[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]];
const unit=a=>{const n=Math.hypot(...a);return a.map(v=>v/n);};

// Read from shipped 67e cameraController/constants, not page variables.
// With a completely fresh context there have been no orbit/pan/zoom inputs.
const hud=(page,n)=>page.locator(".vp-stats").getByText(new RegExp("^\\s*"+n+"\\s+objects\\s*$"));
const eyeDir=unit([1,-1,0.62]);
const z=eyeDir, x=unit(cross([0,0,1],z)), y=cross(z,x);
const target=[0,0,10], eye=target.map((v,i)=>v+95*z[i]);
function project(box,[px,py,pz]) {
  const w=[px-eye[0],py-eye[1],pz-eye[2]], depth=-dot(z,w);
  const localH=Math.tan(45*Math.PI/360)*depth;
  assert.ok(depth>0&&Number.isFinite(localH));
  const sx=0.5+dot(x,w)/(2*localH*(box.width/box.height));
  const sy=0.5-dot(y,w)/(2*localH);
  assert.ok(sx>0.16&&sx<0.84&&sy>0.16&&sy<0.84,"Projected click too close to viewport chrome");
  return [box.x+box.width*sx,box.y+box.height*sy];
}
const contourName=/^Exact contour extrusion$|^精确轮廓拉伸$/i;
const A={line:/^Line$|^线$/,arc:/^Arc CCW$|^圆弧 逆时针$/,arcCW:/^Arc CW$|^圆弧 顺时针$/,
  seal:/^Close ring$|^闭合当前环$/,hole:/^Add hole$|^新增洞口$/,finish:/^Finish extrusion$|^完成拉伸$/,
  height:/^Extrusion height$|^拉伸高度$/i};
const commandBox=page=>page.locator("input.command-bar__input").filter({visible:true});
const canvas=page=>page.locator("canvas[data-model-viewport=true]").filter({visible:true});
const panel=page=>page.getByRole("group",{name:contourName});
const statToggle=(p,title)=>p.locator("button.rhino-aid-toggle").filter({hasText:title});
async function pressSet(toggle,expected,label) {
  await toggle.waitFor({state:"visible",timeout:15000});
  if ((await toggle.getAttribute("aria-pressed"))!==String(expected)) await toggle.click();
  assert.equal(await toggle.getAttribute("aria-pressed"),String(expected),label);
}
async function command(page,text) {
  trace.commands.push(text);
  const input=commandBox(page);
  await input.waitFor({state:"visible",timeout:20000});
  await input.fill(text);
  await input.press("Enter");
}
async function prepare(page) {
  await page.goto(url.href,{waitUntil:"domcontentloaded",timeout:30000});
  await canvas(page).waitFor({state:"visible",timeout:30000});
  await commandBox(page).waitFor({state:"visible",timeout:30000});
  await hud(page,0).waitFor({state:"visible",timeout:30000});
}
async function aidSetup(page) {
  // Real public setup command; use grid rather than hoping repeated screen
  // positions coincide to the kernel's 1e-9 m closure tolerance.
  await command(page,"SnapSize Size=0.5");
  await pressSet(statToggle(page,/Grid Snap|网格捕捉/i),true,"Grid Snap");
  await pressSet(statToggle(page,/^Ortho$|^正交$/i),false,"Ortho");
  await pressSet(statToggle(page,/^Osnap$|^对象捕捉$/i),false,"Osnap");
  await pressSet(statToggle(page,/^SmartTrack$|^智能追踪$|^智能跟踪$/i),false,"SmartTrack");
  await pressSet(statToggle(page,/^Planar$|^平面$/i),false,"Planar");
  const grid=(await statToggle(page,/Grid Snap|网格捕捉/i).getAttribute("title"))||"";
  trace.gridControlTitle=grid;
  assert.match(grid,/(0\.5(?:0)?\s*m\b|50(?:\.0)?\s*cm\b|500(?:\.0)?\s*mm\b)/i,"Browser grid must explicitly report a 0.5 m step");
}
async function waitCursor(page,u,v) {
  const top=page.locator(".rhino-status-bar__coords");
  const title=(await top.getAttribute("title",{timeout:5000}))??"";
  const unitName=/\(([^)]+)\)\s*$/.exec(title)?.[1];
  const scale={m:1,cm:100,mm:1000,km:0.001,in:39.37007874015748,ft:3.280839895013123,yd:1.0936132983377078}[unitName];
  assert.ok(scale,`Unrecognized live cursor units: ${title}`);
  const values=top.locator(".rhino-coord-box__value");
  const end=Date.now()+3000;
  let measured=[];
  while(Date.now()<end){
    measured=(await values.allTextContents()).map(x=>Number(x.trim().replace(/,/g,""))/scale);
    if(measured.length===3&&measured.every(Number.isFinite)&&Math.abs(measured[0]-u)<0.012
      &&Math.abs(measured[1]-v)<0.012&&Math.abs(measured[2])<0.012)return measured;
    await new Promise(resolve=>setTimeout(resolve,40));
  }
  throw Error(`Public cursor readout did not corroborate CPlane point (${u},${v},0); saw ${JSON.stringify(measured)} m`);
}
async function clickUV(page,u,v) {
  const box=await canvas(page).boundingBox();
  assert.ok(box&&box.width>320&&box.height>240,"No model viewport");
  const xy=project(box,[u,v,0]);
  await page.mouse.move(...xy);
  const event={world:[u,v,0],css:xy,viewport:box};
  trace.clicks.push(event);
  event.publicCursorMetres=await waitCursor(page,u,v);
  await page.mouse.click(...xy);
}
async function begin(page) {
  await command(page,"ExtrudeContour");
  await panel(page).waitFor({state:"visible",timeout:30000});
}
const button=(page,name)=>panel(page).getByRole("button",{name});
async function capture(page,name) {
  const pending=page.waitForEvent("download",{timeout:30000});
  await command(page,"Save");
  const downloaded=await pending;
  assert.equal(await downloaded.failure(),null);
  await downloaded.saveAs(file(name));
  const raw=await fs.readFile(file(name));
  trace.files.push({name,sha256:hash(raw),size:raw.length});
  const archive=JSON.parse(raw);
  assert.equal(archive.app,"TOMO3D");
  assert.equal(archive.schemaVersion,"tomo3d.project.kernel-session/2");
  assert.equal(typeof archive.kernelCheckpoint,"string");
  assert.deepEqual(archive.projectMetadata.meshes,[],"Legacy mesh leak");
  assert.deepEqual(archive.projectMetadata.curves,[],"Legacy curve or draft leak");
  const kernel=JSON.parse(archive.kernelCheckpoint);
  assert.equal(kernel.schema,"tomo.session-replay/1");
  assert.equal(archive.kernelRevision,kernel.revision);
  assert.equal(kernel.entries.length,kernel.revision);
  return {archive,kernel,raw};
}
function receipt(kernel,index) {
  const row=kernel.entries[index];
  const command=JSON.parse(row.command);
  const [reply,depths,upserts]=JSON.parse(row.witness);
  assert.equal(reply.revision,index+1);
  assert.equal(reply.base_revision,index);
  assert.equal(reply.output.kind,"edited");
  return {command,reply,depths,upserts};
}
function analyticPositive(saved) {
  assert.equal(saved.kernel.revision,1,"Only Finish may commit");
  const valid=receipt(saved.kernel,0);
  assert.equal(valid.command.type,"import_brep","A certified body must be the journal's only command");
  assert.deepEqual(valid.depths,[1,0]);
  assert.equal(valid.upserts.length,1);
  const [id,owner]=valid.upserts[0];
  assert.equal(owner.kind,"body");
  const body=JSON.parse(valid.command.archive);
  assert.deepEqual(owner.body,body);
  assert.equal(body.schema,"tomo.brep/2");
  assert.equal(body.id,id);
  assert.deepEqual(valid.reply.output.change.upserted,[id]);
  assert.equal(body.shells.length,1);
  assert.equal(body.shells[0].kind,"outer");
  assert.ok(body.coedges.every(e=>typeof e.twin==="string"),"Profile did not close into a solid");
  const arcs=body.edges.filter(e=>e.curve.kind==="arc");
  assert.equal(arcs.length,holes?10:2);
  assert.equal(arcs.filter(e=>Math.abs(e.curve.radius-5)<1e-8).length,2,"Third click changed the authored radius or stock camera mapping drifted");
  assert.equal(arcs.filter(e=>Math.abs(e.curve.radius-0.5)<1e-8).length,holes?8:0);
  const z=body.vertices.map(v=>v.position.z);
  assert.ok(Math.abs(Math.max(...z)-Math.min(...z)-2)<1e-8,"Unexpected exact z span");
  if (holes) assert.equal(body.faces.filter(f=>f.inner_loops.length===2).length,2,"Both holes must be on both caps");
  return {body,id,arcEdges:arcs.length,analyticFixtureVolumeM3:(holes?24:25)*Math.PI};
}
async function draw(page) {
  await begin(page);
  await button(page,A.arc).click();
  for (const p of [[0,0],[5,0],[-8,0]]) await clickUV(page,...p);
  await button(page,A.line).click();
  // 67e chains from the authored arc endpoint, so this is a single real click.
  await clickUV(page,5,0);
  await button(page,A.seal).click();
  if (holes) for (const x of [-1,1]) {
    await button(page,A.hole).click();
    await button(page,A.arcCW).click();
    for (const p of [[x,1.5],[x+0.5,1.5],[x-0.5,1.5],[x,1.5],[x+0.5,1.5]]) await clickUV(page,...p);
    await button(page,A.seal).click();
  }
  await hud(page,0).waitFor({state:"visible",timeout:10000});
  await page.screenshot({path:file("1-live-draft.png")});
  await panel(page).getByRole("textbox",{name:A.height}).fill("2m");
  await button(page,A.finish).click();
  await panel(page).waitFor({state:"hidden",timeout:20000});
  await hud(page,1).waitFor({state:"visible",timeout:15000});
  await page.screenshot({path:file("2-exact-contour.png")});
}
async function loadProject(page,name) {
  const open=page.waitForEvent("filechooser",{timeout:25000});
  await command(page,"Open");
  await (await open).setFiles(file(name));
  // Three-D project load emits a public shell success log. Do not continue
  // from a blind fixed delay or treat an empty original context as reopened.
  const history=page.locator(".command-bar__history");
  await history.getByText(/Opened project|已打开.*工程/i).last().waitFor({state:"attached",timeout:25000});
  await hud(page,1).waitFor({state:"visible",timeout:15000});
}
async function launch() {
  const {chromium}=requireBrowser();
  const executablePath=process.env.CHROMIUM_EXECUTABLE ||
    (process.env.SPARTICUZ_MODULE?await require(process.env.SPARTICUZ_MODULE).executablePath():undefined);
  return chromium.launch({headless:true,executablePath,args:[
    "--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader",
  ]});
}

async function witness() {
  await fs.mkdir(out,{recursive:true});
  const browser=await launch();
  const contexts=[];
  const browserContext=async()=>{
    const c=await browser.newContext({viewport:{width:1440,height:1080},deviceScaleFactor:1,locale:"en-US",acceptDownloads:true});
    contexts.push(c);
    const page=await c.newPage();
    page.on("pageerror",e=>trace.events.push({type:"pageerror",message:e.message}));
    page.on("requestfailed",r=>{if(trace.events.length<150) trace.events.push({type:"requestfailed",url:r.url(),reason:r.failure()?.errorText});});
    page.on("console",m=>{if(trace.events.length<150&&["warning","error"].includes(m.type())) trace.events.push({type:m.type(),message:m.text()});});
    page.on("response",r=>{
      if(/\.(wasm|js)(?:$|\?)/i.test(r.url())&&trace.stockAssets.length<150) {
        const request=r.request();
        trace.stockAssets.push({url:r.url(),status:r.status(),resourceType:request.resourceType()});
      }
    });
    return page;
  };
  let page;
  try {
    page=await browserContext();
    await prepare(page);await aidSetup(page);await draw(page);
    const positive=await capture(page,"3-contour.tomo3d.json");
    trace.positive=analyticPositive(positive);
    delete trace.positive.body;

    // Real negative: one incomplete arc + Finish, then public Escape.
    // There is no UI arc object or checkpoint mutation on a refused draft.
    await begin(page);
    await button(page,A.arc).click();await clickUV(page,0,0);
    await button(page,A.finish).click();
    assert.equal(await panel(page).isVisible(),true,"Unsealed ring should not finish");
    await canvas(page).focus();await page.keyboard.press("Escape");
    await panel(page).waitFor({state:"hidden",timeout:8000});
    const afterNeg=await capture(page,"4-after-escape.tomo3d.json");
    assert.equal(afterNeg.archive.kernelCheckpoint,positive.archive.kernelCheckpoint);
    trace.negatives={unfinishedFinishRejected:true,escapeDiscardedDraft:true,unchangedCheckpoint:true,
      offPlaneObjectSnap:"not exercised by this harness"};

    // A genuinely fresh browser context has no prior scene or JS kernel.
    page=await browserContext();await prepare(page);await loadProject(page,"3-contour.tomo3d.json");
    const reloaded=await capture(page,"5-cold.tomo3d.json");
    assert.equal(reloaded.archive.kernelCheckpoint,positive.archive.kernelCheckpoint);
    const identity=analyticPositive(reloaded);
    assert.equal(identity.id,trace.positive.id);
    await page.screenshot({path:file("5-cold.png")});
    await command(page,"Undo");
    await hud(page,0).waitFor({state:"visible",timeout:10000});
    const undone=await capture(page,"6-undo.tomo3d.json");
    assert.equal(undone.kernel.revision,2);
    const u=receipt(undone.kernel,1);
    assert.equal(u.command.type,"undo");
    assert.deepEqual(u.depths,[0,1]);
    assert.deepEqual(u.reply.output.change.removed,[identity.id]);
    assert.deepEqual(u.upserts,[]);
    await command(page,"Redo");
    await hud(page,1).waitFor({state:"visible",timeout:10000});
    const redone=await capture(page,"7-redo.tomo3d.json");
    assert.equal(redone.kernel.revision,3);
    const r=receipt(redone.kernel,2);
    assert.equal(r.command.type,"redo");
    assert.deepEqual(r.depths,[1,0]);
    assert.deepEqual(r.upserts,[[identity.id,{kind:"body",body:identity.body}]]);
    trace.cold={sameCheckpoint:true,stableBodyId:identity.id,undoRevision:2,redoRevision:3};
    trace.result="passed";
  } catch(e) {
    trace.result="failed";
    trace.error={name:e.name,message:e.message,stack:e.stack};
    if(page) {
      await page.screenshot({path:file("failure.png"),timeout:5000}).catch(()=>{});
      trace.finalHistory=await page.locator(".command-bar__history").textContent({timeout:2500}).catch(()=>null);
    }
    throw e;
  } finally {
    await fs.writeFile(file("report.json"),JSON.stringify(trace,null,2)+"\n");
    for(const c of contexts) await c.close().catch(()=>{});
    await browser.close().catch(()=>{});
  }
}

async function serveExistingStock(folder) {
  const root=await fs.realpath(folder);
  const index=await fs.readFile(path.join(root,"index.html"));
  trace.stockInput={indexSha256:hash(index),sourcePin:"supplied by exact CI build"};
  const mime={
    ".html":"text/html; charset=utf-8",".js":"text/javascript; charset=utf-8",".mjs":"text/javascript; charset=utf-8",
    ".wasm":"application/wasm",".css":"text/css; charset=utf-8",".json":"application/json",
    ".svg":"image/svg+xml",".png":"image/png",".jpg":"image/jpeg",".gif":"image/gif",".woff2":"font/woff2",
  };
  const server=http.createServer(async(req,res)=>{
    try{
      if(req.method!=="GET"&&req.method!=="HEAD"){res.writeHead(405).end();return;}
      const pathname=decodeURIComponent(new URL(req.url,"http://127.0.0.1").pathname);
      const candidate=path.resolve(root,pathname==="/"? "index.html" : "."+pathname);
      const real=await fs.realpath(candidate);
      if(!real.startsWith(root+path.sep)){res.writeHead(403).end();return;}
      const bytes=await fs.readFile(real);
      res.writeHead(200,{"Content-Type":mime[path.extname(real)]??"application/octet-stream",
        "Content-Length":bytes.length,"Cache-Control":"no-store"});
      res.end(req.method==="HEAD"?undefined:bytes);
    }catch {res.writeHead(404).end();}
  });
  await new Promise((resolve,reject)=>{server.once("error",reject);server.listen(0,"127.0.0.1",resolve);});
  url=new URL("http://127.0.0.1:"+server.address().port+"/");
  trace.url=url.href;
  return ()=>new Promise((resolve,reject)=>{server.close(err=>err?reject(err):resolve());server.closeAllConnections?.();});
}
async function run() {
  const stop=dist?await serveExistingStock(dist):undefined;
  try{return await witness();}
  finally{await stop?.();}
}

run().then(()=>console.log(JSON.stringify({result:trace.result,report:file("report.json")}))).catch(async error=>{
  if(!trace.result){
    trace.result="failed";trace.error={name:error.name,message:error.message,stack:error.stack};
    await fs.mkdir(out,{recursive:true});await fs.writeFile(file("report.json"),JSON.stringify(trace,null,2)+"\n");
  }
  console.error(error);process.exitCode=1;
});
