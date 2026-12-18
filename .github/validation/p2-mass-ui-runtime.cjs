#!/usr/bin/env node
// Validation-only: stock application, truthful surface/solid measurements, no page code injection.
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const http = require("node:http");
const path = require("node:path");
const { createHash } = require("node:crypto");

const args=process.argv.slice(2);
const positional=[], flags=new Map();
for(let i=0;i<args.length;i++){
  if(["--url","--out"].includes(args[i])){
    const flag=args[i], value=args[++i];
    assert.ok(value&&!value.startsWith("--"),"Missing value: "+flag);
    flags.set(flag,value);
  }else{
    assert.ok(!args[i].startsWith("--"),"Unknown option: "+args[i]);
    positional.push(args[i]);
  }
}
assert.ok(positional.length<=2&&(!positional.length||!flags.has("--url")),
  "Usage: p2-mass-ui-runtime.cjs <dist> <out> or --url <loopback> --out <out>");
const dist=positional[0]?path.resolve(positional[0]):undefined;
let url=dist?undefined:new URL(flags.get("--url")??"http://127.0.0.1:4173/");
if(url)assert.ok(url.protocol==="http:"&&["127.0.0.1","localhost","[::1]"].includes(url.hostname),"Stock HTTP loopback only.");
const out=path.resolve(flags.get("--out")??positional[1]??"./mass-browser-stock-3b48f816");
const trace={candidate:"3b48f816e09ab3e609d60b6f8ca2ec454bfa7cc9",
  url:url?.href,fixture:{width:4,depth:3,height:2,areaM2:52,volumeM3:24},
  commands:[],files:[],wasm:[],pageErrors:[]};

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

async function launch() {
  const {chromium}=requireBrowser();
  const executablePath=process.env.CHROMIUM_EXECUTABLE ||
    (process.env.SPARTICUZ_MODULE?await require(process.env.SPARTICUZ_MODULE).executablePath():undefined);
  return chromium.launch({headless:true,executablePath,args:[
    "--no-sandbox","--disable-dev-shm-usage","--use-angle=swiftshader","--enable-unsafe-swiftshader",
  ]});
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

const history=page=>page.locator(".command-bar__history");
const objectCanvas=page=>page.locator("canvas[data-model-viewport=true]").filter({visible:true});
async function command(page, text) {
  trace.commands.push(text);
  const input=page.locator("input.command-bar__input").filter({visible:true});
  await input.waitFor({state:"visible",timeout:10000});
  await input.fill(text);
  await input.press("Enter");
}
async function save(page,name) {
  const wait=page.waitForEvent("download",{timeout:12000});
  await command(page,"Save");
  const download=await wait;
  assert.equal(await download.failure(),null);
  await download.saveAs(file(name));
  const raw=await fs.readFile(file(name));
  trace.files.push({name,sha256:hash(raw),bytes:raw.length});
  const project=JSON.parse(raw);
  assert.equal(project.app,"TOMO3D");
  assert.equal(project.schemaVersion,"tomo3d.project.kernel-session/2");
  assert.deepEqual(project.projectMetadata.meshes,[],"ordinary mesh leak");
  assert.deepEqual(project.projectMetadata.curves,[],"ordinary curve leak");
  assert.equal(project.kernelRevision,1,"measurement created a mutation");
  const checkpoint=project.kernelCheckpoint;
  assert.equal(typeof checkpoint,"string");
  const journal=JSON.parse(checkpoint);
  assert.equal(journal.schema,"tomo.session-replay/1");
  assert.equal(journal.revision,1);
  assert.equal(journal.entries.length,1);
  const [{command:rawCmd,witness:rawWitness}]=journal.entries, edit=JSON.parse(rawCmd);
  assert.equal(edit.type,"box");
  assert.deepEqual([edit.width,edit.depth,edit.height],[4,3,2]);
  const [reply,depths,upserts]=JSON.parse(rawWitness);
  assert.equal(reply.revision,1);
  assert.equal(reply.base_revision,0);
  assert.equal(reply.output.kind,"edited");
  assert.deepEqual(depths,[1,0],"measurement must not add an Undo entry");
  assert.equal(upserts.length,1);
  const [id,entity]=upserts[0];
  assert.equal(entity.kind,"body");
  assert.equal(entity.body.schema,"tomo.brep/2");
  assert.equal(entity.body.id,id);
  assert.equal(entity.body.shells.length,1);
  assert.ok(entity.body.coedges.every(x=>typeof x.twin==="string"),"box is not closed");
  return {checkpoint,id,depths};
}
async function quantity(page,name,power,expected,displayUnit) {
  const expectedPrefix=new RegExp("^Exact "+name+": ");
  await command(page,name);
  const message=history(page).getByText(expectedPrefix).last();
  await message.waitFor({state:"visible",timeout:10000});
  const raw=(await message.textContent()).trim();
  const m=/^Exact (?:Area|Volume): ([+-]?(?:\d+(?:\.\d+)?)(?:e[+-]?\d+)?) (m|cm|mm|ft|in)([²³])\.$/i.exec(raw);
  assert.ok(m,"Missing exact metric log: "+raw);
  assert.equal(m[2],displayUnit,"command did not use shown units");
  assert.equal(m[3],power===2?"²":"³");
  const scale={m:1,mm:1000,cm:100,ft:1/0.3048,in:1/0.0254}[displayUnit];
  assert.ok(scale,"Unsupported display unit: "+displayUnit);
  const si=Number(m[1])/scale**power;
  assert.ok(Number.isFinite(si)&&Math.abs(si-expected)<1e-8,name+" mismatch: "+raw+" → "+si+" SI");
  return {rendered:raw,si};
}
async function witness() {
  const browser=await launch();
  let page;
  try {
    const context=await browser.newContext({viewport:{width:1440,height:1080},deviceScaleFactor:1,locale:"en-US",acceptDownloads:true});
    page=await context.newPage();
    page.on("pageerror",e=>trace.pageErrors.push(e.message));
    page.on("response",r=>{if(/\.wasm(?:$|\?)/i.test(r.url()))trace.wasm.push({url:r.url(),status:r.status()});});
    await page.goto(url.href,{waitUntil:"domcontentloaded",timeout:15000});
    await objectCanvas(page).waitFor({state:"visible",timeout:12000});
    await hud(page,0).waitFor({state:"visible",timeout:12000});
    await command(page,"Box Width=4m Depth=3m Height=2m");
    await history(page).getByText(/^Created exact Box\.$/).waitFor({state:"visible",timeout:12000});
    await hud(page,1).waitFor({state:"visible",timeout:10000});
    const before=await save(page,"01-before.tomo3d.json");
    await command(page,"SelNone");
    await command(page,"Area");
    const refusal=history(page).getByText(/^Area: select one whole exact body, not a face or edge\.$/);
    await refusal.waitFor({state:"visible",timeout:10000});
    assert.equal(await history(page).getByText(/^Exact Area: /).count(),0,"reported a value without whole-body selection");
    trace.refusal=await refusal.textContent();

    // Stock camera projection of a point strictly inside the centered 4×3×2
    // exact Box: a real ray through this pixel must hit its visible shell.
    const box=await objectCanvas(page).boundingBox();
    assert.ok(box&&box.width>320&&box.height>240,"No model canvas");
    const css=project(box,[0,0,0]);
    trace.bodyPick={css,canvas:box,worldInterior:[0,0,0],pointer:"plain left click, no modifier"};
    await page.mouse.click(...css);
    const displayUnit=(await page.locator(".rhino-status-bar__units").textContent({timeout:5000})).trim();
    trace.area=await quantity(page,"Area",2,52,displayUnit);
    trace.volume=await quantity(page,"Volume",3,24,displayUnit);
    await hud(page,1).waitFor({state:"visible",timeout:5000});
    const after=await save(page,"02-after.tomo3d.json");
    assert.equal(after.checkpoint,before.checkpoint,"exact journal bytes changed");
    assert.equal(after.id,before.id);
    assert.ok(trace.wasm.some(x=>x.status===200),"browser did not load stock Rust WASM");
    trace.journal={checkpointSha256:hash(before.checkpoint),identicalBytes:true,bodyId:before.id,revision:1,undoRedoDepths:after.depths};
    await page.screenshot({path:file("03-exact-measurement.png"),timeout:5000});
    trace.result="passed";
  } catch(error) {
    if(page){
      await page.screenshot({path:file("failure.png"),timeout:3000}).catch(()=>{});
      trace.finalHistory=await history(page).textContent({timeout:2000}).catch(()=>null);
    }
    throw error;
  } finally {
    await browser.close().catch(()=>{});
  }
}
async function main() {
  await fs.mkdir(out,{recursive:true});
  let stop;
  try {
    stop=dist?await serveExistingStock(dist):undefined;
    await witness();
  } catch(e) {
    trace.result="failed";trace.error={name:e.name,message:e.message};
    console.error(e);process.exitCode=1;
  } finally {
    await stop?.();
    await fs.writeFile(file("report.json"),JSON.stringify(trace,null,2)+"\n");
    console.log(JSON.stringify({result:trace.result,report:file("report.json")}));
  }
}
main().catch(e=>{console.error(e);process.exitCode=1;});
